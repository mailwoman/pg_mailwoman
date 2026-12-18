<p align="center">
  <a href="./README.md"><img src="https://img.shields.io/badge/lang-English-334155?style=flat-square" alt="English"></a>
  <a href="./README.de.md"><img src="https://img.shields.io/badge/lang-Deutsch-334155?style=flat-square" alt="Deutsch"></a>
  <a href="./README.es.md"><img src="https://img.shields.io/badge/lang-Espa%C3%B1ol-334155?style=flat-square" alt="Español"></a>
  <a href="./README.fr.md"><img src="https://img.shields.io/badge/lang-Fran%C3%A7ais-334155?style=flat-square" alt="Français"></a>
  <a href="./README.it.md"><img src="https://img.shields.io/badge/lang-Italiano-334155?style=flat-square" alt="Italiano"></a>
  <a href="./README.pt-BR.md"><img src="https://img.shields.io/badge/lang-Portugu%C3%AAs%20(BR)-334155?style=flat-square" alt="Português (Brasil)"></a>
  <a href="./README.ar.md"><img src="https://img.shields.io/badge/lang-%D8%A7%D9%84%D8%B9%D8%B1%D8%A8%D9%8A%D8%A9-334155?style=flat-square" alt="العربية"></a>
  <a href="./README.zh-Hans.md"><img src="https://img.shields.io/badge/lang-%E7%AE%80%E4%BD%93%E4%B8%AD%E6%96%87-1d40bc?style=flat-square" alt="简体中文"></a>
  <a href="./README.zh-Hant.md"><img src="https://img.shields.io/badge/lang-%E7%B9%81%E9%AB%94%E4%B8%AD%E6%96%87-334155?style=flat-square" alt="繁體中文"></a>
  <a href="./README.ja.md"><img src="https://img.shields.io/badge/lang-%E6%97%A5%E6%9C%AC%E8%AA%9E-334155?style=flat-square" alt="日本語"></a>
  <a href="./README.ko.md"><img src="https://img.shields.io/badge/lang-%ED%95%9C%EA%B5%AD%EC%96%B4-334155?style=flat-square" alt="한국어"></a>
</p>

# pg_mailwoman

基于 [`pgrx`](https://github.com/pgcentralfoundation/pgrx) 构建的 PostgreSQL 与 PostGIS 扩展，将 Mailwoman 的纯 Rust 神经邮政地址解析器（`mailwoman-parse`）直接嵌入 PostgreSQL 内部，并提供用于全球坐标补全的异步 PostGIS 地理编码配套组件。

## 功能特性

- **数据库内神经解析（`mw_parse_address`）**：在 PostgreSQL 内部直接运行 Mailwoman 打包的 int8 `MWN1` 字节主干 Transformer、软输入证据通道和 CRF Viterbi 解码器，无需 Node.js 运行时依赖。
- **进程级解析器缓存**：在 `OnceLock<RwLock<HashMap<PathBuf, Arc<Parser>>>>` 中按解析后的模型目录缓存每个已加载的 `Arc<mailwoman_parse::Parser>`，使逐行查询复用已加载权重而无需反复从磁盘读取。
- **默认安全的函数易变性**：`mw_parse_address` 声明为 `STABLE PARALLEL SAFE`（而非 `IMMUTABLE`），确保模型权重升级不会静默破坏表达式索引或生成列。
- **确定性大小写归一化（`mw_normalize_address`）**：声明为 `IMMUTABLE PARALLEL SAFE STRICT`，封装 `mailwoman_parse::normalize_input_case`。
- **PostGIS 坐标补全配套组件（`companion/`）**：包含 `mailwoman_geocode_queue` 表、触发器、`mw_enqueue_geocode()` 辅助函数，以及零依赖的 Node.js 24+ `FOR UPDATE SKIP LOCKED` 工作进程（`companion/worker.mjs`），调用 `mailwoman serve`（`POST /geocode`）并写入永久 WGS84 `geometry(Point, 4326)` 点要素，作为 `postgis_tiger_geocoder` 的全球补充。

## 支持的 PostgreSQL 版本

PostgreSQL 14、15、16、17 和 18（在 CI 中使用 `pgrx 0.19.5` 覆盖 `pg14` 至 `pg18` 测试，并包含 PostGIS 集成测试）。

## 配置

`pg_mailwoman` 按以下顺序解析包含 `model.mwn1` 和 `model-card.json` 的目录：

1. PostgreSQL GUC 参数 `mailwoman.model_dir`（`GucContext::Userset` — 可通过 `SET` 按会话配置、通过 `ALTER DATABASE` / `ALTER ROLE` 按数据库或角色配置，或在 `postgresql.conf` 中按集群配置）。
2. 环境变量 `MAILWOMAN_MODEL_DIR`。
3. 环境变量 `MAILWOMAN_WEIGHTS_OVERLAY_ROOT` 或 `MAILWOMAN_DATA_ROOT`（`$MAILWOMAN_DATA_ROOT/weights/en-us`）。

模型权重从文件系统加载，绝不会嵌入共享库二进制文件中。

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

## SQL 参考

| 函数 | 易变性 / 并行性 | 说明 |
| --- | --- | --- |
| `mw_parse_address(raw text, locale text DEFAULT 'en-US') RETURNS jsonb` | `STABLE PARALLEL SAFE` | 将 `raw` 解析为结构化 JSONB（`components`、`spans`、`tokens`、`locale_country`、`outcome_distribution`）。`locale` 传 `NULL` 将禁用区域提示；`raw` 传 `NULL` 将返回 `NULL`。 |
| `mw_normalize_address(raw text) RETURNS text` | `IMMUTABLE PARALLEL SAFE STRICT` | 应用 Mailwoman 的确定性大小写归一化器（`normalize_input_case`）。 |
| `mw_model_version() RETURNS text` | `STABLE PARALLEL SAFE` | 返回已配置模型目录中 `model-card.json` 的 `version` 字符串；未配置模型目录时返回 `NULL`。 |

## 可选表达式索引（版本锁定的 `IMMUTABLE` 包装函数）

`mw_parse_address` 声明为 `STABLE` 而非 `IMMUTABLE`，因为升级 `model.mwn1` 可能会改变解析出的片段与组件。PostgreSQL 表达式索引和 `STORED` 生成列要求函数为 `IMMUTABLE`；将 `mw_parse_address` 标记为 `IMMUTABLE` 会导致模型升级后已存储的索引条目与实时查询结果静默偏离。

如需对解析出的组件创建表达式索引，请定义显式锁定版本的 `IMMUTABLE` 包装函数（参见 [sql/immutable-wrapper-example.sql](./sql/immutable-wrapper-example.sql)），并在每次升级权重后运行 `REINDEX INDEX CONCURRENTLY`：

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

## PostGIS 坐标补全配套组件

PostGIS 自带的 `postgis_tiger_geocoder` 仅面向美国 TIGER/Line 数据，而全球地理编码需要大型只读空间数据库，不适合驻留在 PostgreSQL 后端进程内存中。`companion/` 目录提供了基于队列的全球补充方案：

1. 应用配套模式（创建 `mailwoman_geocode_queue`、索引、触发器及 `mw_enqueue_geocode()`）：

   ```sh
   psql "$DATABASE_URL" -f companion/schema.sql
   ```

2. 通过 SQL 将地址入队（将第三个参数设为 `true` 可使用 `mw_parse_address` 同步预解析 `parsed_components`）：

   ```sql
   SELECT mw_enqueue_geocode('350 5th Ave, New York, NY 10118', 'en-US', true);
   SELECT mw_enqueue_geocode('10 Rue de la Paix, 75002 Paris', 'fr-FR');
   ```

3. 连接正在运行的 `mailwoman serve` 实例，启动零依赖的 Node.js 24+ 工作进程：

   ```sh
   node companion/worker.mjs \
     --database-url "$DATABASE_URL" \
     --mailwoman-url http://127.0.0.1:9895
   ```

   传入 `--once` 可在处理完队列后退出（适合 cron 或 CI）。该工作进程通过 `FOR UPDATE SKIP LOCKED` 认领待处理行，调用 `POST /geocode`，并写入永久的 `ST_SetSRID(ST_MakePoint(lon, lat), 4326)` 几何对象（`geometry(Point, 4326)`）以及 `parsed_components` 和 `resolution_tier`。

## 构建、测试与打包

### 使用 `cargo-pgrx` 从源码构建

前置条件：Rust 工具链（2024 edition）、`clang` / `libclang-dev`、PostgreSQL 服务端开发头文件（`postgresql-server-dev-<major>`），以及与 `Cargo.toml` 匹配的 `cargo-pgrx`（`0.19.5`）：

```sh
cargo install --locked cargo-pgrx --version 0.19.5
cargo pgrx init --pg17=/usr/lib/postgresql/17/bin/pg_config

# Run in-process PostgreSQL tests against PG 17
cargo pgrx test pg17

# Install into local PostgreSQL 17
cargo pgrx install --release --pg-config /usr/lib/postgresql/17/bin/pg_config
```

### Docker（`postgis/postgis` + `pg_mailwoman`）

构建预装 `pg_mailwoman` 的 PostGIS 镜像：

```sh
docker build --build-arg PG_MAJOR=17 --build-arg POSTGIS_VERSION=3.5 -t pg-mailwoman:17 .
```

挂载您的 Mailwoman 权重目录（例如 `-v /path/to/weights:/var/lib/mailwoman/weights:ro`），并设置 `MAILWOMAN_MODEL_DIR=/var/lib/mailwoman/weights/en-us` 或在 PostgreSQL 中配置 `mailwoman.model_dir`。

### PGXN

`META.json` 符合 PGXN Meta Spec v1.0.0，可用于通过 PGXN 分发源码归档包。

### Debian / Ubuntu（Apt）与 RHEL / Fedora（RPM）打包

使用 `cargo pgrx package` 将扩展共享库、控制文件和生成的 SQL 脚本暂存到目标 PostgreSQL 目录结构下，再使用 `fpm`、`debhelper` 或 `rpmbuild` 打包该暂存目录：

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

## 许可证

采用 `AGPL-3.0-only OR LicenseRef-Commercial` 双重许可。详见 [LICENSE](./LICENSE)。
