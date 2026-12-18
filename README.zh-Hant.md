<p align="center">
  <a href="./README.md"><img src="https://img.shields.io/badge/lang-English-334155?style=flat-square" alt="English"></a>
  <a href="./README.de.md"><img src="https://img.shields.io/badge/lang-Deutsch-334155?style=flat-square" alt="Deutsch"></a>
  <a href="./README.es.md"><img src="https://img.shields.io/badge/lang-Espa%C3%B1ol-334155?style=flat-square" alt="Español"></a>
  <a href="./README.fr.md"><img src="https://img.shields.io/badge/lang-Fran%C3%A7ais-334155?style=flat-square" alt="Français"></a>
  <a href="./README.it.md"><img src="https://img.shields.io/badge/lang-Italiano-334155?style=flat-square" alt="Italiano"></a>
  <a href="./README.pt-BR.md"><img src="https://img.shields.io/badge/lang-Portugu%C3%AAs%20(BR)-334155?style=flat-square" alt="Português (Brasil)"></a>
  <a href="./README.ar.md"><img src="https://img.shields.io/badge/lang-%D8%A7%D9%84%D8%B9%D8%B1%D8%A8%D9%8A%D8%A9-334155?style=flat-square" alt="العربية"></a>
  <a href="./README.zh-Hans.md"><img src="https://img.shields.io/badge/lang-%E7%AE%80%E4%BD%93%E4%B8%AD%E6%96%87-334155?style=flat-square" alt="简体中文"></a>
  <a href="./README.zh-Hant.md"><img src="https://img.shields.io/badge/lang-%E7%B9%81%E9%AB%94%E4%B8%AD%E6%96%87-1d40bc?style=flat-square" alt="繁體中文"></a>
  <a href="./README.ja.md"><img src="https://img.shields.io/badge/lang-%E6%97%A5%E6%9C%AC%E8%AA%9E-334155?style=flat-square" alt="日本語"></a>
  <a href="./README.ko.md"><img src="https://img.shields.io/badge/lang-%ED%95%9C%EA%B5%AD%EC%96%B4-334155?style=flat-square" alt="한국어"></a>
</p>

# pg_mailwoman

以 [`pgrx`](https://github.com/pgcentralfoundation/pgrx) 建構的 PostgreSQL 與 PostGIS 擴充套件，將 Mailwoman 的純 Rust 神經郵政地址解析器（`mailwoman-parse`）直接內嵌至 PostgreSQL，並提供用於全球座標充實的非同步 PostGIS 地理編碼配套元件。

## 功能特色

- **資料庫內神經解析（`mw_parse_address`）**：直接在 PostgreSQL 內部執行 Mailwoman 封裝的 int8 `MWN1` 位元組主幹 Transformer、軟輸入證據通道與 CRF Viterbi 解碼器，完全無需 Node.js 執行時期相依套件。
- **程序層級解析器快取**：在 `OnceLock<RwLock<HashMap<PathBuf, Arc<Parser>>>>` 中依解析後的模型目錄快取每一個已載入的 `Arc<mailwoman_parse::Parser>`，讓逐列查詢重複使用已載入權重而無須重讀磁碟。
- **預設安全的函式易變性**：`mw_parse_address` 宣告為 `STABLE PARALLEL SAFE`（而非 `IMMUTABLE`），避免模型權重升級靜默破壞運算式索引或產生資料行。
- **決定性大小寫正規化（`mw_normalize_address`）**：宣告為 `IMMUTABLE PARALLEL SAFE STRICT`，封裝 `mailwoman_parse::normalize_input_case`。
- **PostGIS 座標充實配套元件（`companion/`）**：包含 `mailwoman_geocode_queue` 資料表、觸發器、`mw_enqueue_geocode()` 輔助函式，以及零相依的 Node.js 24+ `FOR UPDATE SKIP LOCKED` 背景工作程式（`companion/worker.mjs`），呼叫 `mailwoman serve`（`POST /geocode`）並寫入永久 WGS84 `geometry(Point, 4326)` 點幾何，作為 `postgis_tiger_geocoder` 的全球補充。

## 支援的 PostgreSQL 版本

PostgreSQL 14、15、16、17 與 18（於 CI 中以 `pgrx 0.19.5` 測試 `pg14` 至 `pg18`，並包含 PostGIS 整合測試）。

## 組態設定

`pg_mailwoman` 會依下列順序解析包含 `model.mwn1` 與 `model-card.json` 的目錄：

1. PostgreSQL GUC 參數 `mailwoman.model_dir`（`GucContext::Userset` — 可透過 `SET` 依連線階段設定、透過 `ALTER DATABASE` / `ALTER ROLE` 依資料庫或角色設定，或於 `postgresql.conf` 進行叢集層級設定）。
2. 環境變數 `MAILWOMAN_MODEL_DIR`。
3. 環境變數 `MAILWOMAN_WEIGHTS_OVERLAY_ROOT` 或 `MAILWOMAN_DATA_ROOT`（`$MAILWOMAN_DATA_ROOT/weights/en-us`）。

模型權重會從檔案系統載入，絕不會內嵌於共用函式庫二進位檔中。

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

## SQL 參考

| 函式 | 易變性 / 平行性 | 說明 |
| --- | --- | --- |
| `mw_parse_address(raw text, locale text DEFAULT 'en-US') RETURNS jsonb` | `STABLE PARALLEL SAFE` | 將 `raw` 解析為結構化 JSONB（`components`、`spans`、`tokens`、`locale_country`、`outcome_distribution`）。`locale` 傳入 `NULL` 會停用地區提示；`raw` 傳入 `NULL` 會傳回 `NULL`。 |
| `mw_normalize_address(raw text) RETURNS text` | `IMMUTABLE PARALLEL SAFE STRICT` | 套用 Mailwoman 的決定性大小寫正規化器（`normalize_input_case`）。 |
| `mw_model_version() RETURNS text` | `STABLE PARALLEL SAFE` | 傳回所設定模型目錄中 `model-card.json` 的 `version` 字串；未設定模型目錄時傳回 `NULL`。 |

## 選用運算式索引（鎖定版本的 `IMMUTABLE` 包裝函式）

`mw_parse_address` 為 `STABLE` 而非 `IMMUTABLE`，因為升級 `model.mwn1` 可能會改變解析出的區段與元件。PostgreSQL 運算式索引與 `STORED` 產生資料行要求函式必須為 `IMMUTABLE`；若將 `mw_parse_address` 標記為 `IMMUTABLE`，在模型升級後已儲存的索引項目將可能靜默偏離即時查詢結果。

若需要針對解析元件建立運算式索引，請定義明確鎖定版本的 `IMMUTABLE` 包裝函式（參閱 [sql/immutable-wrapper-example.sql](./sql/immutable-wrapper-example.sql)），並在每次升級權重時執行 `REINDEX INDEX CONCURRENTLY`：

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

## PostGIS 座標充實配套元件

PostGIS 內附 `postgis_tiger_geocoder` 供美國 TIGER/Line 資料使用，而全球地理編碼需要大型唯讀空間資料庫，並不適合放在 PostgreSQL 後端記憶體內。`companion/` 目錄提供以佇列為基礎的全球補充方案：

1. 套用配套結構（建立 `mailwoman_geocode_queue`、索引、觸發器與 `mw_enqueue_geocode()`）：

   ```sh
   psql "$DATABASE_URL" -f companion/schema.sql
   ```

2. 以 SQL 將地址加入佇列（第三個引數傳入 `true` 可使用 `mw_parse_address` 同步預先解析 `parsed_components`）：

   ```sql
   SELECT mw_enqueue_geocode('350 5th Ave, New York, NY 10118', 'en-US', true);
   SELECT mw_enqueue_geocode('10 Rue de la Paix, 75002 Paris', 'fr-FR');
   ```

3. 針對執行中的 `mailwoman serve` 執行個體啟動零相依的 Node.js 24+ 工作程式：

   ```sh
   node companion/worker.mjs \
     --database-url "$DATABASE_URL" \
     --mailwoman-url http://127.0.0.1:9895
   ```

   傳入 `--once` 會在清空佇列後結束（適用於 cron 或 CI）。該工作程式以 `FOR UPDATE SKIP LOCKED` 領取待處理資料列，呼叫 `POST /geocode`，並寫入永久的 `ST_SetSRID(ST_MakePoint(lon, lat), 4326)` 幾何物件（`geometry(Point, 4326)`）以及 `parsed_components` 與 `resolution_tier`。

## 建置、測試與封裝

### 使用 `cargo-pgrx` 從原始碼建置

先決條件：Rust 工具鏈（edition 2024）、`clang` / `libclang-dev`、PostgreSQL 伺服器開發標頭檔（`postgresql-server-dev-<major>`），以及符合 `Cargo.toml` 版本的 `cargo-pgrx`（`0.19.5`）：

```sh
cargo install --locked cargo-pgrx --version 0.19.5
cargo pgrx init --pg17=/usr/lib/postgresql/17/bin/pg_config

# Run in-process PostgreSQL tests against PG 17
cargo pgrx test pg17

# Install into local PostgreSQL 17
cargo pgrx install --release --pg-config /usr/lib/postgresql/17/bin/pg_config
```

### Docker（`postgis/postgis` + `pg_mailwoman`）

建置預先安裝 `pg_mailwoman` 的 PostGIS 映像檔：

```sh
docker build --build-arg PG_MAJOR=17 --build-arg POSTGIS_VERSION=3.5 -t pg-mailwoman:17 .
```

掛載您的 Mailwoman 權重目錄（例如 `-v /path/to/weights:/var/lib/mailwoman/weights:ro`），並設定 `MAILWOMAN_MODEL_DIR=/var/lib/mailwoman/weights/en-us` 或於 PostgreSQL 中組態 `mailwoman.model_dir`。

### PGXN

`META.json` 符合 PGXN Meta Spec v1.0.0，支援透過 PGXN 散佈原始碼封存檔。

### Debian / Ubuntu（Apt）與 RHEL / Fedora（RPM）封裝

使用 `cargo pgrx package` 將擴充套件共用函式庫、控制檔與產生的 SQL 指令碼暫存至目標 PostgreSQL 目錄結構，接著以 `fpm`、`debhelper` 或 `rpmbuild` 封裝暫存目錄樹：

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

## 授權

採 `AGPL-3.0-only OR LicenseRef-Commercial` 雙重授權。詳見 [LICENSE](./LICENSE)。
