// SPDX-FileCopyrightText: Teffen Ellis and Mailwoman contributors
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Commercial

//! Model-directory resolution and process-wide `Arc<Parser>` cache.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, RwLock};

use mailwoman_parse::{
    DEFAULT_WEIGHTS_LOCALE, ENV_DATA_ROOT, ENV_WEIGHTS_OVERLAY_ROOT, Error, Parser,
};

/// Environment variable providing a direct model directory fallback when `mailwoman.model_dir`
/// is unset.
pub const ENV_MODEL_DIR: &str = "MAILWOMAN_MODEL_DIR";

/// Resolved configuration source for loading a Mailwoman neural parser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelSource {
    /// Explicit model directory containing `model.mwn1` and `model-card.json`.
    ExplicitDir(PathBuf),
    /// Data-root resolution via `MAILWOMAN_WEIGHTS_OVERLAY_ROOT` or `MAILWOMAN_DATA_ROOT`.
    DataRoot { cache_key: PathBuf },
}

impl ModelSource {
    /// Returns the cache key used to deduplicate loaded `Parser` instances.
    pub fn cache_key(&self) -> &Path {
        match self {
            Self::ExplicitDir(dir) => dir.as_path(),
            Self::DataRoot { cache_key } => cache_key.as_path(),
        }
    }
}

fn trim_non_empty(value: Option<String>) -> Option<String> {
    value.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

fn canonical_or_raw(path: PathBuf) -> PathBuf {
    std::fs::canonicalize(&path).unwrap_or(path)
}

/// Resolves the active model source using:
/// 1. `mailwoman.model_dir` GUC (when set and non-empty),
/// 2. `MAILWOMAN_MODEL_DIR` environment variable,
/// 3. `MAILWOMAN_WEIGHTS_OVERLAY_ROOT` or `MAILWOMAN_DATA_ROOT`.
pub fn resolve_model_source(guc_value: Option<String>) -> Option<ModelSource> {
    resolve_model_source_with_env(guc_value, |key| std::env::var(key).ok())
}

/// Testable helper that resolves [`ModelSource`] with an injected environment lookup.
pub fn resolve_model_source_with_env<F>(
    guc_value: Option<String>,
    mut get_env: F,
) -> Option<ModelSource>
where
    F: FnMut(&str) -> Option<String>,
{
    if let Some(dir) = trim_non_empty(guc_value) {
        return Some(ModelSource::ExplicitDir(canonical_or_raw(PathBuf::from(
            dir,
        ))));
    }

    if let Some(dir) = trim_non_empty(get_env(ENV_MODEL_DIR)) {
        return Some(ModelSource::ExplicitDir(canonical_or_raw(PathBuf::from(
            dir,
        ))));
    }

    if let Some(overlay) = trim_non_empty(get_env(ENV_WEIGHTS_OVERLAY_ROOT)) {
        let dir = PathBuf::from(overlay).join(DEFAULT_WEIGHTS_LOCALE);
        return Some(ModelSource::DataRoot {
            cache_key: canonical_or_raw(dir),
        });
    }

    if let Some(root) = trim_non_empty(get_env(ENV_DATA_ROOT)) {
        let dir = PathBuf::from(root)
            .join("weights")
            .join(DEFAULT_WEIGHTS_LOCALE);
        return Some(ModelSource::DataRoot {
            cache_key: canonical_or_raw(dir),
        });
    }

    None
}

static PARSER_CACHE: OnceLock<RwLock<HashMap<PathBuf, Arc<Parser>>>> = OnceLock::new();

fn parser_cache() -> &'static RwLock<HashMap<PathBuf, Arc<Parser>>> {
    PARSER_CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

/// Returns a cached [`Arc<Parser>`] for `source`, loading from disk on the first request for
/// each resolved path.
pub fn get_or_load_parser(source: &ModelSource) -> Result<Arc<Parser>, Error> {
    let key = source.cache_key().to_path_buf();
    let cache = parser_cache();

    {
        let guard = cache
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(parser) = guard.get(&key) {
            return Ok(Arc::clone(parser));
        }
    }

    let loaded = match source {
        ModelSource::ExplicitDir(dir) => Parser::from_dir(dir)?,
        ModelSource::DataRoot { .. } => Parser::from_data_root(None)?,
    };
    let loaded = Arc::new(loaded);

    let mut guard = cache
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let entry = guard.entry(key).or_insert_with(|| Arc::clone(&loaded));
    Ok(Arc::clone(entry))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_guc_before_env() {
        let src = resolve_model_source_with_env(Some(" /models/custom ".into()), |k| match k {
            ENV_MODEL_DIR => Some("/models/env".into()),
            ENV_DATA_ROOT => Some("/data".into()),
            _ => None,
        });
        assert_eq!(
            src,
            Some(ModelSource::ExplicitDir(PathBuf::from("/models/custom")))
        );
    }

    #[test]
    fn falls_back_to_model_dir_env() {
        let src = resolve_model_source_with_env(Some("   ".into()), |k| match k {
            ENV_MODEL_DIR => Some("/models/env".into()),
            ENV_DATA_ROOT => Some("/data".into()),
            _ => None,
        });
        assert_eq!(
            src,
            Some(ModelSource::ExplicitDir(PathBuf::from("/models/env")))
        );
    }

    #[test]
    fn falls_back_to_data_root_env() {
        let src = resolve_model_source_with_env(None, |k| match k {
            ENV_DATA_ROOT => Some("/var/lib/mailwoman".into()),
            _ => None,
        });
        assert_eq!(
            src,
            Some(ModelSource::DataRoot {
                cache_key: PathBuf::from("/var/lib/mailwoman/weights/en-us"),
            })
        );
    }

    #[test]
    fn returns_none_when_unconfigured() {
        let src = resolve_model_source_with_env(None, |_| None);
        assert_eq!(src, None);
    }

    #[test]
    fn caches_loaded_parser_arc_per_resolved_path() {
        let dir =
            std::env::temp_dir().join(format!("pg-mailwoman-cache-unit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        crate::synthetic::write_synthetic_model_dir(&dir).expect("write synthetic model");

        let source =
            resolve_model_source_with_env(Some(dir.to_string_lossy().into_owned()), |_| None)
                .expect("resolved source");

        let first = get_or_load_parser(&source).expect("first load");
        let second = get_or_load_parser(&source).expect("second load");
        assert!(
            Arc::ptr_eq(&first, &second),
            "repeated calls for the same resolved path must reuse cached Arc<Parser>"
        );
        assert_eq!(
            first.model_version(),
            Some(crate::synthetic::SYNTHETIC_MODEL_VERSION)
        );
        let parsed = first
            .parse("350 5th Ave, New York, NY 10118", Some("en-US"))
            .expect("parse address");
        assert_eq!(parsed.raw, "350 5th Ave, New York, NY 10118");
        assert!(!parsed.spans.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
