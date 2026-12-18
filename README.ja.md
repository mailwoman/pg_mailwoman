<p align="center">
  <a href="./README.md"><img src="https://img.shields.io/badge/lang-English-334155?style=flat-square" alt="English"></a>
  <a href="./README.de.md"><img src="https://img.shields.io/badge/lang-Deutsch-334155?style=flat-square" alt="Deutsch"></a>
  <a href="./README.es.md"><img src="https://img.shields.io/badge/lang-Espa%C3%B1ol-334155?style=flat-square" alt="Español"></a>
  <a href="./README.fr.md"><img src="https://img.shields.io/badge/lang-Fran%C3%A7ais-334155?style=flat-square" alt="Français"></a>
  <a href="./README.it.md"><img src="https://img.shields.io/badge/lang-Italiano-334155?style=flat-square" alt="Italiano"></a>
  <a href="./README.pt-BR.md"><img src="https://img.shields.io/badge/lang-Portugu%C3%AAs%20(BR)-334155?style=flat-square" alt="Português (Brasil)"></a>
  <a href="./README.ar.md"><img src="https://img.shields.io/badge/lang-%D8%A7%D9%84%D8%B9%D8%B1%D8%A8%D9%8A%D8%A9-334155?style=flat-square" alt="العربية"></a>
  <a href="./README.zh-Hans.md"><img src="https://img.shields.io/badge/lang-%E7%AE%80%E4%BD%93%E4%B8%AD%E6%96%87-334155?style=flat-square" alt="简体中文"></a>
  <a href="./README.zh-Hant.md"><img src="https://img.shields.io/badge/lang-%E7%B9%81%E9%AB%94%E4%B8%AD%E6%96%87-334155?style=flat-square" alt="繁體中文"></a>
  <a href="./README.ja.md"><img src="https://img.shields.io/badge/lang-%E6%97%A5%E6%9C%AC%E8%AA%9E-1d40bc?style=flat-square" alt="日本語"></a>
  <a href="./README.ko.md"><img src="https://img.shields.io/badge/lang-%ED%95%9C%EA%B5%AD%EC%96%B4-334155?style=flat-square" alt="한국어"></a>
</p>

# pg_mailwoman

[`pgrx`](https://github.com/pgcentralfoundation/pgrx) で構築された PostgreSQL および PostGIS 向け拡張機能です。Mailwoman の純 Rust 製ニューラル郵便住所パーサー（`mailwoman-parse`）を PostgreSQL 内に直接組み込むとともに、グローバルな座標エンリッチメントのための非同期 PostGIS ジオコーディング・コンパニオンを提供します。

## 主な機能

- **データベース内ニューラル解析（`mw_parse_address`）**: Mailwoman のパック済み int8 `MWN1` バイトステム Transformer、ソフトフィード証拠チャネル、CRF Viterbi デコーダーを、Node.js ランタイム依存なしで PostgreSQL 内部から実行します。
- **プロセス全体で共有されるパーサーキャッシュ**: 解決されたモデルディレクトリごとに読み込んだ `Arc<mailwoman_parse::Parser>` を `OnceLock<RwLock<HashMap<PathBuf, Arc<Parser>>>>` にキャッシュし、行単位のクエリがディスクから再読み込みせずに重みを再利用できるようにします。
- **デフォルトで安全な関数の揮発性指定**: `mw_parse_address` は `IMMUTABLE` ではなく `STABLE PARALLEL SAFE` として宣言されており、モデル重みのアップグレード時に式インデックスや生成列がサイレントに破損するのを防ぎます。
- **決定論的な大文字・小文字正規化（`mw_normalize_address`）**: `IMMUTABLE PARALLEL SAFE STRICT` として宣言され、`mailwoman_parse::normalize_input_case` をラップします。
- **PostGIS エンリッチメント・コンパニオン（`companion/`）**: `mailwoman_geocode_queue` テーブル、トリガー、`mw_enqueue_geocode()` ヘルパー、および依存関係ゼロの Node.js 24+ `FOR UPDATE SKIP LOCKED` ワーカー（`companion/worker.mjs`）を提供します。ワーカーは `mailwoman serve`（`POST /geocode`）を呼び出し、`postgis_tiger_geocoder` のグローバルな補完として永続的な WGS84 `geometry(Point, 4326)` ポイントを書き込みます。

## サポートされている PostgreSQL バージョン

PostgreSQL 14、15、16、17、18（CI で `pgrx 0.19.5` により `pg14` から `pg18` までをテスト済み。PostGIS 統合テストも実施）。

## 設定

`pg_mailwoman` は `model.mwn1` と `model-card.json` を含むディレクトリを次の順序で解決します。

1. PostgreSQL GUC `mailwoman.model_dir`（`GucContext::Userset` — セッション単位の `SET`、データベース／ロール単位の `ALTER DATABASE` / `ALTER ROLE`、またはクラスター全体の `postgresql.conf` で設定可能）。
2. 環境変数 `MAILWOMAN_MODEL_DIR`。
3. 環境変数 `MAILWOMAN_WEIGHTS_OVERLAY_ROOT` または `MAILWOMAN_DATA_ROOT`（`$MAILWOMAN_DATA_ROOT/weights/en-us`）。

モデルの重みはファイルシステムから読み込まれ、共有ライブラリバイナリに埋め込まれることはありません。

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

## SQL リファレンス

| 関数 | 揮発性 / 並列性 | 説明 |
| --- | --- | --- |
| `mw_parse_address(raw text, locale text DEFAULT 'en-US') RETURNS jsonb` | `STABLE PARALLEL SAFE` | `raw` を構造化された JSONB（`components`、`spans`、`tokens`、`locale_country`、`outcome_distribution`）に解析します。`locale` に `NULL` を渡すとロケールヒントが無効になり、`raw` に `NULL` を渡すと `NULL` を返します。 |
| `mw_normalize_address(raw text) RETURNS text` | `IMMUTABLE PARALLEL SAFE STRICT` | Mailwoman の決定論的な大文字・小文字正規化処理（`normalize_input_case`）を適用します。 |
| `mw_model_version() RETURNS text` | `STABLE PARALLEL SAFE` | 設定されたモデルディレクトリの `model-card.json` から `version` 文字列を返します。モデルディレクトリが設定されていない場合は `NULL` を返します。 |

## オプションの式インデックス（バージョン固定の `IMMUTABLE` ラッパー）

`model.mwn1` をアップグレードすると解析されるスパンやコンポーネントが変化する可能性があるため、`mw_parse_address` は `IMMUTABLE` ではなく `STABLE` です。PostgreSQL の式インデックスおよび `STORED` 生成列は `IMMUTABLE` 関数を必要としますが、`mw_parse_address` を `IMMUTABLE` にするとモデル更新後に保存済みインデックスエントリと実際のクエリ結果がサイレントに乖離してしまいます。

解析済みコンポーネントに対する式インデックスが必要な場合は、バージョンを明示的に固定した `IMMUTABLE` ラッパーを定義し（[sql/immutable-wrapper-example.sql](./sql/immutable-wrapper-example.sql) を参照）、重みをアップグレードするたびに `REINDEX INDEX CONCURRENTLY` を実行してください。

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

## PostGIS エンリッチメント・コンパニオン

PostGIS には米国の TIGER/Line データ向け `postgis_tiger_geocoder` が同梱されていますが、グローバルなジオコーディングには PostgreSQL バックエンドのメモリに載せるべきではない大規模な読み取り専用空間データベースが必要です。`companion/` ディレクトリでは、キュー駆動のグローバル補完機能を提供しています。

1. コンパニオンのスキーマを適用します（`mailwoman_geocode_queue`、インデックス、トリガー、`mw_enqueue_geocode()` を作成します）。

   ```sh
   psql "$DATABASE_URL" -f companion/schema.sql
   ```

2. SQL から住所をキューに登録します（第 3 引数に `true` を渡すと、`mw_parse_address` で `parsed_components` を同期的に事前解析します）。

   ```sql
   SELECT mw_enqueue_geocode('350 5th Ave, New York, NY 10118', 'en-US', true);
   SELECT mw_enqueue_geocode('10 Rue de la Paix, 75002 Paris', 'fr-FR');
   ```

3. 稼働中の `mailwoman serve` インスタンスに対して、依存関係ゼロの Node.js 24+ ワーカーを実行します。

   ```sh
   node companion/worker.mjs \
     --database-url "$DATABASE_URL" \
     --mailwoman-url http://127.0.0.1:9895
   ```

   `--once` を渡すと、キューをすべて処理した後に終了します（cron や CI に適しています）。ワーカーは `FOR UPDATE SKIP LOCKED` で未処理行を取得し、`POST /geocode` を呼び出して、`parsed_components` および `resolution_tier` とともに永続的な `ST_SetSRID(ST_MakePoint(lon, lat), 4326)` ジオメトリ（`geometry(Point, 4326)`）を書き込みます。

## ビルド・テスト・パッケージング

### `cargo-pgrx` を使ったソースからのビルド

前提条件: Rust ツールチェーン（edition 2024）、`clang` / `libclang-dev`、PostgreSQL サーバー開発用ヘッダー（`postgresql-server-dev-<major>`）、および `Cargo.toml` に一致する `cargo-pgrx`（`0.19.5`）。

```sh
cargo install --locked cargo-pgrx --version 0.19.5
cargo pgrx init --pg17=/usr/lib/postgresql/17/bin/pg_config

# Run in-process PostgreSQL tests against PG 17
cargo pgrx test pg17

# Install into local PostgreSQL 17
cargo pgrx install --release --pg-config /usr/lib/postgresql/17/bin/pg_config
```

### Docker（`postgis/postgis` + `pg_mailwoman`）

`pg_mailwoman` をプリインストールした PostGIS イメージをビルドします。

```sh
docker build --build-arg PG_MAJOR=17 --build-arg POSTGIS_VERSION=3.5 -t pg-mailwoman:17 .
```

Mailwoman の重みディレクトリをマウントし（例: `-v /path/to/weights:/var/lib/mailwoman/weights:ro`）、`MAILWOMAN_MODEL_DIR=/var/lib/mailwoman/weights/en-us` を設定するか、PostgreSQL 側で `mailwoman.model_dir` を設定してください。

### PGXN

`META.json` は PGXN 経由のソースアーカイブ配布向け PGXN Meta Spec v1.0.0 に準拠しています。

### Debian / Ubuntu（Apt）および RHEL / Fedora（RPM）向けパッケージング

`cargo pgrx package` を使用して拡張機能の共有ライブラリ、制御ファイル、生成された SQL スクリプトを対象 PostgreSQL のディレクトリ構成にステージングし、`fpm`、`debhelper`、または `rpmbuild` でパッケージ化します。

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

## ライセンス

`AGPL-3.0-only OR LicenseRef-Commercial` のデュアルライセンスです。[LICENSE](./LICENSE) を参照してください。
