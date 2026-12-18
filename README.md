<p align="center">
  <a href="./README.md"><img src="https://img.shields.io/badge/lang-English-1d40bc?style=flat-square" alt="English"></a>
  <a href="./README.de.md"><img src="https://img.shields.io/badge/lang-Deutsch-334155?style=flat-square" alt="Deutsch"></a>
  <a href="./README.es.md"><img src="https://img.shields.io/badge/lang-Espa%C3%B1ol-334155?style=flat-square" alt="Español"></a>
  <a href="./README.fr.md"><img src="https://img.shields.io/badge/lang-Fran%C3%A7ais-334155?style=flat-square" alt="Français"></a>
  <a href="./README.it.md"><img src="https://img.shields.io/badge/lang-Italiano-334155?style=flat-square" alt="Italiano"></a>
  <a href="./README.pt-BR.md"><img src="https://img.shields.io/badge/lang-Portugu%C3%AAs%20(BR)-334155?style=flat-square" alt="Português (Brasil)"></a>
  <a href="./README.ar.md"><img src="https://img.shields.io/badge/lang-%D8%A7%D9%84%D8%B9%D8%B1%D8%A8%D9%8A%D8%A9-334155?style=flat-square" alt="العربية"></a>
  <a href="./README.zh-Hans.md"><img src="https://img.shields.io/badge/lang-%E7%AE%80%E4%BD%93%E4%B8%AD%E6%96%87-334155?style=flat-square" alt="简体中文"></a>
  <a href="./README.zh-Hant.md"><img src="https://img.shields.io/badge/lang-%E7%B9%81%E9%AB%94%E4%B8%AD%E6%96%87-334155?style=flat-square" alt="繁體中文"></a>
  <a href="./README.ja.md"><img src="https://img.shields.io/badge/lang-%E6%97%A5%E6%9C%AC%E8%AA%9E-334155?style=flat-square" alt="日本語"></a>
  <a href="./README.ko.md"><img src="https://img.shields.io/badge/lang-%ED%95%9C%EA%B5%AD%EC%96%B4-334155?style=flat-square" alt="한국어"></a>
</p>

# pg_mailwoman

PostgreSQL and PostGIS extension built with [`pgrx`](https://github.com/pgcentralfoundation/pgrx) that embeds Mailwoman's pure-Rust neural postal-address parser (`mailwoman-parse`) directly inside PostgreSQL, plus an asynchronous PostGIS geocoding companion for global coordinate enrichment.

## Features

- **In-database neural parsing (`mw_parse_address`)**: runs Mailwoman's packed int8 `MWN1` byte-stem transformer, soft-feed evidence channels, and CRF Viterbi decoder inside PostgreSQL with zero Node.js runtime dependency.
- **Process-wide parser cache**: caches each loaded `Arc<mailwoman_parse::Parser>` per resolved model directory inside a `OnceLock<RwLock<HashMap<PathBuf, Arc<Parser>>>>` so per-row queries reuse loaded weights without reloading from disk.
- **Safe function volatility by default**: `mw_parse_address` is declared `STABLE PARALLEL SAFE` (not `IMMUTABLE`) so model weight upgrades never silently corrupt expression indexes or generated columns.
- **Deterministic case normalization (`mw_normalize_address`)**: declared `IMMUTABLE PARALLEL SAFE STRICT`, wrapping `mailwoman_parse::normalize_input_case`.
- **PostGIS enrichment companion (`companion/`)**: `mailwoman_geocode_queue` table, triggers, `mw_enqueue_geocode()` helper, and a zero-dependency Node.js 24+ `FOR UPDATE SKIP LOCKED` worker (`companion/worker.mjs`) that calls `mailwoman serve` (`POST /geocode`) and writes permanent WGS84 `geometry(Point, 4326)` points as a global complement to `postgis_tiger_geocoder`.

## Supported PostgreSQL Versions

PostgreSQL 14, 15, 16, 17, and 18 (tested in CI with `pgrx 0.19.5` across `pg14` through `pg18`, plus a PostGIS integration test).

## Configuration

`pg_mailwoman` resolves the directory containing `model.mwn1` and `model-card.json` in this order:

1. PostgreSQL GUC `mailwoman.model_dir` (`GucContext::Userset` — configurable per session with `SET`, per database/role with `ALTER DATABASE` / `ALTER ROLE`, or cluster-wide in `postgresql.conf`).
2. Environment variable `MAILWOMAN_MODEL_DIR`.
3. Environment variables `MAILWOMAN_WEIGHTS_OVERLAY_ROOT` or `MAILWOMAN_DATA_ROOT` (`$MAILWOMAN_DATA_ROOT/weights/en-us`).

Model weights are loaded from the filesystem and are never embedded in the shared library binary.

```sql
CREATE EXTENSION pg_mailwoman;

SET mailwoman.model_dir = '/var/lib/mailwoman/weights/en-us';

SELECT mw_model_version();
-- e.g. '12.6.0'

SELECT mw_parse_address('350 5th Ave, New York, NY 10118');
-- returns jsonb with raw, normalized_text, components, spans, tokens, locale_country, outcome_distribution

SELECT mw_parse_address('10 Rue de la Paix, 75002 Paris', 'fr-FR');
SELECT mw_parse_address('10 Rue de la Paix, 75002 Paris', NULL);

SELECT mw_normalize_address('350 5TH AVE, NEW YORK, NY 10118');
```

## SQL Reference

| Function | Volatility / Parallelism | Description |
| --- | --- | --- |
| `mw_parse_address(raw text, locale text DEFAULT 'en-US') RETURNS jsonb` | `STABLE PARALLEL SAFE` | Parses `raw` into structured JSONB (`components`, `spans`, `tokens`, `locale_country`, `outcome_distribution`). Passing `NULL` for `locale` disables the locale hint; passing `NULL` for `raw` returns `NULL`. |
| `mw_normalize_address(raw text) RETURNS text` | `IMMUTABLE PARALLEL SAFE STRICT` | Applies Mailwoman's deterministic case normalizer (`normalize_input_case`). |
| `mw_model_version() RETURNS text` | `STABLE PARALLEL SAFE` | Returns the `version` string from `model-card.json` for the configured model directory, or `NULL` when no model directory is configured. |

## Optional Expression Indexes (Version-Pinned `IMMUTABLE` Wrapper)

`mw_parse_address` is `STABLE` rather than `IMMUTABLE` because upgrading `model.mwn1` can change parsed spans and components. PostgreSQL expression indexes and `STORED` generated columns require `IMMUTABLE` functions; marking `mw_parse_address` `IMMUTABLE` would let stored index entries drift silently from live query results after a model upgrade.

If you need an expression index on parsed components, define an explicit version-pinned `IMMUTABLE` wrapper (see [sql/immutable-wrapper-example.sql](./sql/immutable-wrapper-example.sql)) and run `REINDEX INDEX CONCURRENTLY` whenever you upgrade weights:

```sql
CREATE OR REPLACE FUNCTION mw_parse_address_v12_6_0(
    raw text,
    locale text DEFAULT 'en-US'
)
RETURNS jsonb
LANGUAGE sql
IMMUTABLE
PARALLEL SAFE
AS $$
    SELECT mw_parse_address(raw, locale);
$$;

CREATE INDEX customer_addresses_postcode_idx
    ON customer_addresses (
        (mw_parse_address_v12_6_0(raw_address)->'components'->>'postcode')
    );

-- Mandatory after upgrading weights:
-- REINDEX INDEX CONCURRENTLY customer_addresses_postcode_idx;
```

## PostGIS Enrichment Companion

PostGIS ships `postgis_tiger_geocoder` for US TIGER/Line data, while global geocoding requires large read-only spatial databases that do not belong inside PostgreSQL backend memory. The `companion/` directory provides a queue-backed global complement:

1. Apply the companion schema (creates `mailwoman_geocode_queue`, indexes, triggers, and `mw_enqueue_geocode()`):

   ```sh
   psql "$DATABASE_URL" -f companion/schema.sql
   ```

2. Enqueue addresses in SQL (pass `true` as the third argument to pre-parse `parsed_components` synchronously with `mw_parse_address`):

   ```sql
   SELECT mw_enqueue_geocode('350 5th Ave, New York, NY 10118', 'en-US', true);
   SELECT mw_enqueue_geocode('10 Rue de la Paix, 75002 Paris', 'fr-FR');
   ```

3. Run the zero-dependency Node.js 24+ worker against a running `mailwoman serve` instance:

   ```sh
   node companion/worker.mjs \
     --database-url "$DATABASE_URL" \
     --mailwoman-url http://127.0.0.1:9895
   ```

   Pass `--once` to drain the queue and exit (suitable for cron or CI). The worker claims pending rows with `FOR UPDATE SKIP LOCKED`, calls `POST /geocode`, and writes permanent `ST_SetSRID(ST_MakePoint(lon, lat), 4326)` geometries (`geometry(Point, 4326)`) alongside `parsed_components` and `resolution_tier`.

## Building, Testing, and Packaging

### Build from source with `cargo-pgrx`

Prerequisites: Rust toolchain (edition 2024), `clang` / `libclang-dev`, PostgreSQL server development headers (`postgresql-server-dev-<major>`), and `cargo-pgrx` matching `Cargo.toml` (`0.19.5`):

```sh
cargo install --locked cargo-pgrx --version 0.19.5
cargo pgrx init --pg17=/usr/lib/postgresql/17/bin/pg_config

# Run in-process PostgreSQL tests against PG 17
cargo pgrx test pg17

# Install into local PostgreSQL 17
cargo pgrx install --release --pg-config /usr/lib/postgresql/17/bin/pg_config
```

### Docker (`postgis/postgis` + `pg_mailwoman`)

Build a PostGIS image with `pg_mailwoman` preinstalled:

```sh
docker build --build-arg PG_MAJOR=17 --build-arg POSTGIS_VERSION=3.5 -t pg-mailwoman:17 .
```

Mount your Mailwoman weights directory (for example `-v /path/to/weights:/var/lib/mailwoman/weights:ro`) and set `MAILWOMAN_MODEL_DIR=/var/lib/mailwoman/weights/en-us` or configure `mailwoman.model_dir` in PostgreSQL.

### PGXN

`META.json` conforms to the PGXN Meta Spec v1.0.0 for source archive distribution via PGXN.

### Debian / Ubuntu (Apt) and RHEL / Fedora (RPM) Packaging

Use `cargo pgrx package` to stage the extension shared library, control file, and generated SQL scripts under the target PostgreSQL directory layout, then wrap the staged tree with `fpm`, `debhelper`, or `rpmbuild`:

```sh
# Stage files for PostgreSQL 17 under target/release/pg_mailwoman-pg17/
cargo pgrx package --pg-config /usr/lib/postgresql/17/bin/pg_config

# Example Debian package with fpm
fpm -s dir -t deb \
  -n postgresql-17-pg-mailwoman \
  -v 0.1.0 \
  --depends postgresql-17 \
  -C target/release/pg_mailwoman-pg17 \
  usr

# Example RPM package with fpm
fpm -s dir -t rpm \
  -n pg_mailwoman_17 \
  -v 0.1.0 \
  --depends postgresql17-server \
  -C target/release/pg_mailwoman-pg17 \
  usr
```

## License

Dual-licensed under `AGPL-3.0-only OR LicenseRef-Commercial`. See [LICENSE](./LICENSE).
