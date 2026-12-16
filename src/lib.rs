// SPDX-FileCopyrightText: Teffen Ellis and Mailwoman contributors
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Commercial

//! PostgreSQL extension (`pg_mailwoman`) wrapping Mailwoman's pure-Rust neural address parser
//! (`mailwoman-parse`).
//!
//! Exposes:
//! - `mw_parse_address(raw text, locale text DEFAULT 'en-US') RETURNS jsonb` (`STABLE PARALLEL SAFE`)
//! - `mw_normalize_address(raw text) RETURNS text` (`IMMUTABLE PARALLEL SAFE STRICT`)
//! - `mw_model_version() RETURNS text` (`STABLE PARALLEL SAFE`)
//!
//! Configure the weights directory with `SET mailwoman.model_dir = '/path/to/weights';` or via
//! `MAILWOMAN_MODEL_DIR` / `MAILWOMAN_DATA_ROOT`.

pub mod cache;

#[cfg(any(test, feature = "pg_test"))]
pub mod synthetic;

use std::ffi::CString;
use std::sync::Arc;

use mailwoman_parse::Parser;
use pgrx::guc::{GucContext, GucFlags, GucRegistry, GucSetting};
use pgrx::prelude::*;

::pgrx::pg_module_magic!(name, version);

static MODEL_DIR_GUC: GucSetting<Option<CString>> = GucSetting::<Option<CString>>::new(None);

#[pg_guard]
pub extern "C-unwind" fn _PG_init() {
    GucRegistry::define_string_guc(
        c"mailwoman.model_dir",
        c"Directory containing Mailwoman model.mwn1 weights and model-card.json.",
        c"Overrides MAILWOMAN_MODEL_DIR and MAILWOMAN_DATA_ROOT when set.",
        &MODEL_DIR_GUC,
        GucContext::Userset,
        GucFlags::default(),
    );
}

fn current_model_dir_guc() -> Option<String> {
    MODEL_DIR_GUC
        .get()
        .and_then(|cstr| cstr.into_string().ok())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

fn load_configured_parser() -> Result<Arc<Parser>, String> {
    let source = cache::resolve_model_source(current_model_dir_guc()).ok_or_else(|| {
        "no Mailwoman model directory configured; set mailwoman.model_dir, MAILWOMAN_MODEL_DIR, or MAILWOMAN_DATA_ROOT".to_owned()
    })?;
    cache::get_or_load_parser(&source).map_err(|err| {
        format!(
            "failed to load Mailwoman model from {}: {err}",
            source.cache_key().display()
        )
    })
}

/// Parses a postal address string into structured components, spans, and token tags (`jsonb`).
///
/// Marked `STABLE PARALLEL SAFE` rather than `IMMUTABLE` because model upgrades change output;
/// see `sql/immutable-wrapper-example.sql` if you need an explicit version-pinned expression index.
#[pg_extern(stable, parallel_safe)]
fn mw_parse_address(
    raw: Option<&str>,
    locale: default!(Option<&str>, "'en-US'"),
) -> Option<pgrx::JsonB> {
    let raw = raw?;
    let parser = load_configured_parser().unwrap_or_else(|msg| pgrx::error!("{msg}"));
    let locale_hint = locale.map(str::trim).filter(|s| !s.is_empty());
    let parsed = parser
        .parse(raw, locale_hint)
        .unwrap_or_else(|err| pgrx::error!("mailwoman parse failed: {err}"));
    let value = serde_json::to_value(&parsed)
        .unwrap_or_else(|err| pgrx::error!("failed to serialize Mailwoman parse output: {err}"));
    Some(pgrx::JsonB(value))
}

/// Normalizes all-uppercase or all-lowercase Latin address strings to title case using
/// Mailwoman's deterministic case normalizer.
#[pg_extern(immutable, parallel_safe, strict)]
fn mw_normalize_address(raw: &str) -> String {
    mailwoman_parse::normalize_input_case(raw)
}

/// Returns the `version` string from the loaded model's `model-card.json`, or `NULL` when no
/// model directory is configured.
#[pg_extern(stable, parallel_safe)]
fn mw_model_version() -> Option<String> {
    let source = cache::resolve_model_source(current_model_dir_guc())?;
    let parser = cache::get_or_load_parser(&source).unwrap_or_else(|err| {
        pgrx::error!(
            "failed to load Mailwoman model from {}: {err}",
            source.cache_key().display()
        )
    });
    parser.model_version().map(str::to_owned)
}

#[cfg(any(test, feature = "pg_test"))]
#[pg_schema]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    use pgrx::prelude::*;

    use crate::synthetic::{SYNTHETIC_MODEL_VERSION, write_synthetic_model_dir};

    static TEST_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn create_temp_model_dir(label: &str) -> PathBuf {
        let id = TEST_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "pg-mailwoman-test-{label}-{}-{id}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        write_synthetic_model_dir(&dir).expect("write synthetic model fixture");
        dir
    }

    fn set_model_dir_sql(dir: &std::path::Path) {
        let escaped = dir.to_string_lossy().replace('\'', "''");
        Spi::run(&format!("SET mailwoman.model_dir = '{escaped}'"))
            .expect("SET mailwoman.model_dir");
    }

    #[pg_test]
    fn test_mw_parse_address_and_model_version() {
        let dir = create_temp_model_dir("parse");
        set_model_dir_sql(&dir);

        let version: Option<String> =
            Spi::get_one("SELECT mw_model_version()").expect("SELECT mw_model_version()");
        assert_eq!(version.as_deref(), Some(SYNTHETIC_MODEL_VERSION));

        let result: pgrx::JsonB =
            Spi::get_one("SELECT mw_parse_address('350 5th Ave, New York, NY 10118')")
                .expect("SELECT mw_parse_address(...)")
                .expect("non-null jsonb parse result");

        let obj = result
            .0
            .as_object()
            .expect("mw_parse_address must return a JSON object");
        assert_eq!(
            obj.get("raw").and_then(|v| v.as_str()),
            Some("350 5th Ave, New York, NY 10118")
        );
        assert!(
            obj.get("components")
                .and_then(|v| v.get("street"))
                .and_then(|v| v.as_str())
                .is_some(),
            "synthetic model should emit a street component: {}",
            result.0
        );
        assert!(
            obj.get("spans")
                .and_then(|v| v.as_array())
                .is_some_and(|a| !a.is_empty()),
            "spans must be non-empty"
        );
        assert_eq!(
            obj.get("locale_country")
                .and_then(|v| v.get("country"))
                .and_then(|v| v.as_str()),
            Some("US")
        );

        // Passing NULL for locale disables the locale hint without returning NULL.
        let unhinted: pgrx::JsonB =
            Spi::get_one("SELECT mw_parse_address('350 5th Ave, New York, NY 10118', NULL)")
                .expect("SELECT mw_parse_address with NULL locale")
                .expect("non-null jsonb parse result");
        assert_eq!(
            unhinted.0.get("raw").and_then(|v| v.as_str()),
            Some("350 5th Ave, New York, NY 10118")
        );

        // Passing NULL for raw returns NULL.
        let null_result: Option<pgrx::JsonB> =
            Spi::get_one("SELECT mw_parse_address(NULL)").expect("SELECT mw_parse_address(NULL)");
        assert!(null_result.is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[pg_test]
    fn test_mw_model_version_returns_null_when_unconfigured() {
        Spi::run("RESET mailwoman.model_dir").expect("RESET mailwoman.model_dir");
        if std::env::var_os("MAILWOMAN_MODEL_DIR").is_none()
            && std::env::var_os("MAILWOMAN_DATA_ROOT").is_none()
            && std::env::var_os("MAILWOMAN_WEIGHTS_OVERLAY_ROOT").is_none()
        {
            let version: Option<String> =
                Spi::get_one("SELECT mw_model_version()").expect("SELECT mw_model_version()");
            assert_eq!(version, None);
        }
    }

    #[pg_test]
    fn test_mw_normalize_address() {
        let normalized: String =
            Spi::get_one("SELECT mw_normalize_address('350 5TH AVE, NEW YORK, NY 10118')")
                .expect("SELECT mw_normalize_address(...)")
                .expect("non-null normalized text");
        assert_eq!(
            normalized,
            mailwoman_parse::normalize_input_case("350 5TH AVE, NEW YORK, NY 10118")
        );

        let null_out: Option<String> = Spi::get_one("SELECT mw_normalize_address(NULL)")
            .expect("SELECT mw_normalize_address(NULL)");
        assert!(null_out.is_none());
    }

    #[pg_test]
    fn test_pg_proc_volatility_and_parallel_safety() {
        let parse_row: (Option<String>, Option<String>) = Spi::get_two(
            "SELECT provolatile::text, proparallel::text \
             FROM pg_proc \
             WHERE proname = 'mw_parse_address' \
             ORDER BY oid DESC LIMIT 1",
        )
        .expect("query pg_proc for mw_parse_address");
        assert_eq!(
            parse_row.0.as_deref(),
            Some("s"),
            "mw_parse_address must be STABLE (provolatile = 's')"
        );
        assert_eq!(
            parse_row.1.as_deref(),
            Some("s"),
            "mw_parse_address must be PARALLEL SAFE (proparallel = 's')"
        );

        let norm_row: (Option<String>, Option<String>, Option<bool>) = Spi::get_three(
            "SELECT provolatile::text, proparallel::text, proisstrict \
             FROM pg_proc \
             WHERE proname = 'mw_normalize_address' \
             ORDER BY oid DESC LIMIT 1",
        )
        .expect("query pg_proc for mw_normalize_address");
        assert_eq!(
            norm_row.0.as_deref(),
            Some("i"),
            "mw_normalize_address must be IMMUTABLE (provolatile = 'i')"
        );
        assert_eq!(
            norm_row.1.as_deref(),
            Some("s"),
            "mw_normalize_address must be PARALLEL SAFE (proparallel = 's')"
        );
        assert_eq!(
            norm_row.2,
            Some(true),
            "mw_normalize_address must be STRICT (proisstrict = true)"
        );

        let ver_row: (Option<String>, Option<String>) = Spi::get_two(
            "SELECT provolatile::text, proparallel::text \
             FROM pg_proc \
             WHERE proname = 'mw_model_version' \
             ORDER BY oid DESC LIMIT 1",
        )
        .expect("query pg_proc for mw_model_version");
        assert_eq!(
            ver_row.0.as_deref(),
            Some("s"),
            "mw_model_version must be STABLE (provolatile = 's')"
        );
        assert_eq!(
            ver_row.1.as_deref(),
            Some("s"),
            "mw_model_version must be PARALLEL SAFE (proparallel = 's')"
        );
    }
}

/// Required by `pgrx-tests` for `cargo pgrx test`.
#[cfg(test)]
pub mod pg_test {
    pub fn setup(_options: Vec<&str>) {}

    #[must_use]
    pub fn postgresql_conf_options() -> Vec<&'static str> {
        vec![]
    }
}
