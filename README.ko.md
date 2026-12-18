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
  <a href="./README.ja.md"><img src="https://img.shields.io/badge/lang-%E6%97%A5%E6%9C%AC%E8%AA%9E-334155?style=flat-square" alt="日本語"></a>
  <a href="./README.ko.md"><img src="https://img.shields.io/badge/lang-%ED%95%9C%EA%B5%AD%EC%96%B4-1d40bc?style=flat-square" alt="한국어"></a>
</p>

# pg_mailwoman

[`pgrx`](https://github.com/pgcentralfoundation/pgrx)로 빌드된 PostgreSQL 및 PostGIS 확장 기능으로, Mailwoman의 순수 Rust 신경망 우편 주소 파서(`mailwoman-parse`)를 PostgreSQL 내부에 직접 내장하고 글로벌 좌표 보강을 위한 비동기 PostGIS 지오코딩 컴패니언을 제공합니다.

## 주요 기능

- **데이터베이스 내 신경망 파싱(`mw_parse_address`)**: Node.js 런타임 의존성 없이 PostgreSQL 내부에서 Mailwoman의 패킹된 int8 `MWN1` 바이트 스템 트랜스포머, 소프트 피드 근거 채널, CRF Viterbi 디코더를 실행합니다.
- **프로세스 전역 파서 캐시**: 확인된 모델 디렉터리별로 로드된 `Arc<mailwoman_parse::Parser>`를 `OnceLock<RwLock<HashMap<PathBuf, Arc<Parser>>>>`에 캐싱하여, 행 단위 쿼리가 디스크에서 다시 읽지 않고 로드된 가중치를 재사용할 수 있습니다.
- **기본으로 안전한 함수 변동성**: `mw_parse_address`는 `IMMUTABLE`이 아닌 `STABLE PARALLEL SAFE`로 선언되어 모델 가중치 업그레이드 시 표현식 인덱스나 생성 열이 조용히 손상되는 일을 방지합니다.
- **결정론적 대소문자 정규화(`mw_normalize_address`)**: `IMMUTABLE PARALLEL SAFE STRICT`로 선언되어 `mailwoman_parse::normalize_input_case`를 래핑합니다.
- **PostGIS 보강 컴패니언(`companion/`)**: `mailwoman_geocode_queue` 테이블, 트리거, `mw_enqueue_geocode()` 헬퍼, 그리고 `mailwoman serve`(`POST /geocode`)를 호출하여 `postgis_tiger_geocoder`의 글로벌 보완 수단으로 영구적인 WGS84 `geometry(Point, 4326)` 포인트를 기록하는 무의존성 Node.js 24+ `FOR UPDATE SKIP LOCKED` 워커(`companion/worker.mjs`)를 포함합니다.

## 지원되는 PostgreSQL 버전

PostgreSQL 14, 15, 16, 17 및 18(CI에서 `pgrx 0.19.5`로 `pg14`부터 `pg18`까지 테스트되었으며 PostGIS 통합 테스트 포함).

## 설정

`pg_mailwoman`은 `model.mwn1`과 `model-card.json`이 포함된 디렉터리를 다음 순서로 탐색합니다:

1. PostgreSQL GUC `mailwoman.model_dir`(`GucContext::Userset` — 세션별 `SET`, 데이터베이스/역할별 `ALTER DATABASE` / `ALTER ROLE`, 또는 클러스터 전체 `postgresql.conf`에서 설정 가능).
2. 환경 변수 `MAILWOMAN_MODEL_DIR`.
3. 환경 변수 `MAILWOMAN_WEIGHTS_OVERLAY_ROOT` 또는 `MAILWOMAN_DATA_ROOT`(`$MAILWOMAN_DATA_ROOT/weights/en-us`).

모델 가중치는 파일 시스템에서 로드되며 공유 라이브러리 바이너리에 절대 내장되지 않습니다.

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

## SQL 레퍼런스

| 함수 | 변동성 / 병렬성 | 설명 |
| --- | --- | --- |
| `mw_parse_address(raw text, locale text DEFAULT 'en-US') RETURNS jsonb` | `STABLE PARALLEL SAFE` | `raw`를 구조화된 JSONB(`components`, `spans`, `tokens`, `locale_country`, `outcome_distribution`)로 파싱합니다. `locale`에 `NULL`을 전달하면 로캘 힌트가 비활성화되며, `raw`에 `NULL`을 전달하면 `NULL`을 반환합니다. |
| `mw_normalize_address(raw text) RETURNS text` | `IMMUTABLE PARALLEL SAFE STRICT` | Mailwoman의 결정론적 대소문자 정규화기(`normalize_input_case`)를 적용합니다. |
| `mw_model_version() RETURNS text` | `STABLE PARALLEL SAFE` | 구성된 모델 디렉터리의 `model-card.json`에서 `version` 문자열을 반환하며, 모델 디렉터리가 구성되지 않은 경우 `NULL`을 반환합니다. |

## 선택적 표현식 인덱스(버전 고정 `IMMUTABLE` 래퍼)

`model.mwn1`을 업그레이드하면 파싱된 스팬과 구성 요소가 달라질 수 있으므로 `mw_parse_address`는 `IMMUTABLE`이 아닌 `STABLE`입니다. PostgreSQL 표현식 인덱스와 `STORED` 생성 열은 `IMMUTABLE` 함수를 요구하며, `mw_parse_address`를 `IMMUTABLE`로 표시하면 모델 업그레이드 이후 저장된 인덱스 항목이 실시간 쿼리 결과와 조용히 어긋날 수 있습니다.

파싱된 구성 요소에 표현식 인덱스가 필요한 경우 명시적으로 버전을 고정한 `IMMUTABLE` 래퍼를 정의하고([sql/immutable-wrapper-example.sql](./sql/immutable-wrapper-example.sql) 참고), 가중치를 업그레이드할 때마다 `REINDEX INDEX CONCURRENTLY`를 실행하세요:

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

## PostGIS 보강 컴패니언

PostGIS에는 미국 TIGER/Line 데이터용 `postgis_tiger_geocoder`가 포함되어 있지만, 글로벌 지오코딩에는 PostgreSQL 백엔드 메모리에 둘 수 없는 대규모 읽기 전용 공간 데이터베이스가 필요합니다. `companion/` 디렉터리는 큐 기반 글로벌 보완 솔루션을 제공합니다:

1. 컴패니언 스키마 적용(`mailwoman_geocode_queue`, 인덱스, 트리거 및 `mw_enqueue_geocode()` 생성):

   ```sh
   psql "$DATABASE_URL" -f companion/schema.sql
   ```

2. SQL에서 주소를 큐에 등록(세 번째 인수로 `true`를 전달하면 `mw_parse_address`로 `parsed_components`를 동기적으로 사전 파싱):

   ```sql
   SELECT mw_enqueue_geocode('350 5th Ave, New York, NY 10118', 'en-US', true);
   SELECT mw_enqueue_geocode('10 Rue de la Paix, 75002 Paris', 'fr-FR');
   ```

3. 실행 중인 `mailwoman serve` 인스턴스를 대상으로 무의존성 Node.js 24+ 워커 실행:

   ```sh
   node companion/worker.mjs \
     --database-url "$DATABASE_URL" \
     --mailwoman-url http://127.0.0.1:9895
   ```

   `--once`를 전달하면 큐를 모두 비운 뒤 종료합니다(cron 또는 CI에 적합). 워커는 `FOR UPDATE SKIP LOCKED`로 대기 행을 선점하고 `POST /geocode`를 호출한 뒤, 영구적인 `ST_SetSRID(ST_MakePoint(lon, lat), 4326)` 지오메트리(`geometry(Point, 4326)`)를 `parsed_components` 및 `resolution_tier`와 함께 기록합니다.

## 빌드, 테스트 및 패키징

### `cargo-pgrx`로 소스에서 빌드

사전 요구 사항: Rust 툴체인(edition 2024), `clang` / `libclang-dev`, PostgreSQL 서버 개발 헤더(`postgresql-server-dev-<major>`), 그리고 `Cargo.toml`과 일치하는 `cargo-pgrx`(`0.19.5`):

```sh
cargo install --locked cargo-pgrx --version 0.19.5
cargo pgrx init --pg17=/usr/lib/postgresql/17/bin/pg_config

# Run in-process PostgreSQL tests against PG 17
cargo pgrx test pg17

# Install into local PostgreSQL 17
cargo pgrx install --release --pg-config /usr/lib/postgresql/17/bin/pg_config
```

### Docker(`postgis/postgis` + `pg_mailwoman`)

`pg_mailwoman`이 사전 설치된 PostGIS 이미지를 빌드합니다:

```sh
docker build --build-arg PG_MAJOR=17 --build-arg POSTGIS_VERSION=3.5 -t pg-mailwoman:17 .
```

Mailwoman 가중치 디렉터리를 마운트하고(예: `-v /path/to/weights:/var/lib/mailwoman/weights:ro`) `MAILWOMAN_MODEL_DIR=/var/lib/mailwoman/weights/en-us`를 설정하거나 PostgreSQL에서 `mailwoman.model_dir`을 구성하세요.

### PGXN

`META.json`은 PGXN을 통한 소스 아카이브 배포를 위해 PGXN Meta Spec v1.0.0을 준수합니다.

### Debian / Ubuntu(Apt) 및 RHEL / Fedora(RPM) 패키징

`cargo pgrx package`를 사용하여 확장 공유 라이브러리, 제어 파일 및 생성된 SQL 스크립트를 대상 PostgreSQL 디렉터리 구조에 스테이징한 다음 `fpm`, `debhelper` 또는 `rpmbuild`로 스테이징된 트리를 패키징하세요:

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

## 라이선스

`AGPL-3.0-only OR LicenseRef-Commercial` 이중 라이선스가 적용됩니다. [LICENSE](./LICENSE)를 참조하세요.
