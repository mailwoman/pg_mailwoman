<p align="center">
  <a href="./README.md"><img src="https://img.shields.io/badge/lang-English-334155?style=flat-square" alt="English"></a>
  <a href="./README.de.md"><img src="https://img.shields.io/badge/lang-Deutsch-334155?style=flat-square" alt="Deutsch"></a>
  <a href="./README.es.md"><img src="https://img.shields.io/badge/lang-Espa%C3%B1ol-334155?style=flat-square" alt="Español"></a>
  <a href="./README.fr.md"><img src="https://img.shields.io/badge/lang-Fran%C3%A7ais-334155?style=flat-square" alt="Français"></a>
  <a href="./README.it.md"><img src="https://img.shields.io/badge/lang-Italiano-334155?style=flat-square" alt="Italiano"></a>
  <a href="./README.pt-BR.md"><img src="https://img.shields.io/badge/lang-Portugu%C3%AAs%20(BR)-334155?style=flat-square" alt="Português (Brasil)"></a>
  <a href="./README.ar.md"><img src="https://img.shields.io/badge/lang-%D8%A7%D9%84%D8%B9%D8%B1%D8%A8%D9%8A%D8%A9-1d40bc?style=flat-square" alt="العربية"></a>
  <a href="./README.zh-Hans.md"><img src="https://img.shields.io/badge/lang-%E7%AE%80%E4%BD%93%E4%B8%AD%E6%96%87-334155?style=flat-square" alt="简体中文"></a>
  <a href="./README.zh-Hant.md"><img src="https://img.shields.io/badge/lang-%E7%B9%81%E9%AB%94%E4%B8%AD%E6%96%87-334155?style=flat-square" alt="繁體中文"></a>
  <a href="./README.ja.md"><img src="https://img.shields.io/badge/lang-%E6%97%A5%E6%9C%AC%E8%AA%9E-334155?style=flat-square" alt="日本語"></a>
  <a href="./README.ko.md"><img src="https://img.shields.io/badge/lang-%ED%95%9C%EA%B5%AD%EC%96%B4-334155?style=flat-square" alt="한국어"></a>
</p>

<div dir="rtl">

# pg_mailwoman

امتداد لـ PostgreSQL وPostGIS مبني باستخدام [`pgrx`](https://github.com/pgcentralfoundation/pgrx) يدمج محلل العناوين البريدية العصبي المكتوب بلغة Rust الخالصة من Mailwoman (`mailwoman-parse`) مباشرة داخل PostgreSQL، بالإضافة إلى مرافق ترميز جغرافي غير متزامن لـ PostGIS لإثراء الإحداثيات عالميًا.

## المزايا

- **تحليل عصبي داخل قاعدة البيانات (`mw_parse_address`)**: يشغّل محوّل جذع البايت المضغوط int8 بتنسيق `MWN1` من Mailwoman، وقنوات الأدلة soft-feed، ومفكّك CRF Viterbi داخل PostgreSQL دون أي اعتماد على بيئة تشغيل Node.js.
- **ذاكرة تخزين مؤقت للمحلل على مستوى العملية**: يخزّن كل `Arc<mailwoman_parse::Parser>` محمّل لكل مجلد نموذج مُحلّل داخل `OnceLock<RwLock<HashMap<PathBuf, Arc<Parser>>>>` بحيث تعيد الاستعلامات الصفية استخدام الأوزان المحمّلة دون إعادة قراءتها من القرص.
- **تقلّب دوال آمن افتراضيًا**: تُصرّح `mw_parse_address` بأنها `STABLE PARALLEL SAFE` (وليست `IMMUTABLE`) حتى لا تؤدي ترقيات أوزان النموذج أبدًا إلى إتلاف فهارس التعبيرات أو الأعمدة المُولَّدة بصمت.
- **تطبيع حتمي لحالة الأحرف (`mw_normalize_address`)**: مُصرّح بها كـ `IMMUTABLE PARALLEL SAFE STRICT`، وتغلّف `mailwoman_parse::normalize_input_case`.
- **مرافق إثراء PostGIS (`companion/`)**: جدول `mailwoman_geocode_queue`، ومشغّلات (triggers)، ودالة مساعدة `mw_enqueue_geocode()`، وعامل Node.js 24+ خالٍ من التبعيات (`companion/worker.mjs`) يستخدم `FOR UPDATE SKIP LOCKED` ويستدعي `mailwoman serve` (`POST /geocode`) لكتابة نقاط WGS84 دائمة من نوع `geometry(Point, 4326)` كمكمّل عالمي لـ `postgis_tiger_geocoder`.

## إصدارات PostgreSQL المدعومة

PostgreSQL 14 و15 و16 و17 و18 (تم اختباره في CI باستخدام `pgrx 0.19.5` عبر `pg14` حتى `pg18`، بالإضافة إلى اختبار تكامل مع PostGIS).

## الإعداد

يحدد `pg_mailwoman` المجلد الذي يحتوي على `model.mwn1` و`model-card.json` بهذا الترتيب:

1. معلمة GUC في PostgreSQL وهي `mailwoman.model_dir` (`GucContext::Userset` — قابلة للضبط لكل جلسة عبر `SET`، أو لكل قاعدة بيانات/دور عبر `ALTER DATABASE` / `ALTER ROLE`، أو على مستوى العنقود في `postgresql.conf`).
2. متغير البيئة `MAILWOMAN_MODEL_DIR`.
3. متغيرا البيئة `MAILWOMAN_WEIGHTS_OVERLAY_ROOT` أو `MAILWOMAN_DATA_ROOT` (`$MAILWOMAN_DATA_ROOT/weights/en-us`).

تُحمَّل أوزان النموذج من نظام الملفات ولا تُضمَّن أبدًا داخل ملف المكتبة المشتركة الثنائي.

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

## مرجع SQL

| الدالة | التقلّب / التوازي | الوصف |
| --- | --- | --- |
| `mw_parse_address(raw text, locale text DEFAULT 'en-US') RETURNS jsonb` | `STABLE PARALLEL SAFE` | يحلّل `raw` إلى JSONB منظم (`components`، `spans`، `tokens`، `locale_country`، `outcome_distribution`). تمرير `NULL` للمعامل `locale` يعطّل تلميح اللغة/المنطقة؛ وتمرير `NULL` للمعامل `raw` يُرجع `NULL`. |
| `mw_normalize_address(raw text) RETURNS text` | `IMMUTABLE PARALLEL SAFE STRICT` | يطبّق مُطبّع حالة الأحرف الحتمي من Mailwoman (`normalize_input_case`). |
| `mw_model_version() RETURNS text` | `STABLE PARALLEL SAFE` | يُرجع سلسلة `version` من `model-card.json` لمجلد النموذج المُعدّ، أو `NULL` عند عدم إعداد أي مجلد نموذج. |

## فهارس التعبيرات الاختيارية (غلاف `IMMUTABLE` مُثبَّت بالإصدار)

الدالة `mw_parse_address` هي `STABLE` وليست `IMMUTABLE` لأن ترقية `model.mwn1` قد تغيّر النطاقات والمكونات المُحلَّلة. تتطلب فهارس التعبيرات في PostgreSQL والأعمدة المُولَّدة `STORED` دوال `IMMUTABLE`؛ فوسم `mw_parse_address` كـ `IMMUTABLE` قد يسمح بانحراف إدخالات الفهرس المخزّنة بصمت عن نتائج الاستعلامات الحية بعد ترقية النموذج.

إذا كنت بحاجة إلى فهرس تعبير على المكونات المُحلَّلة، فعرّف غلاف `IMMUTABLE` صريحًا ومُثبَّتًا بالإصدار (انظر [sql/immutable-wrapper-example.sql](./sql/immutable-wrapper-example.sql)) وشغّل `REINDEX INDEX CONCURRENTLY` عند كل ترقية للأوزان:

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

## مرافق إثراء PostGIS

يوفّر PostGIS أداة `postgis_tiger_geocoder` لبيانات TIGER/Line الأمريكية، بينما يتطلب الترميز الجغرافي العالمي قواعد بيانات مكانية ضخمة للقراءة فقط لا ينبغي وضعها داخل ذاكرة العملية الخلفية لـ PostgreSQL. يوفّر المجلد `companion/` مكمّلًا عالميًا يعتمد على قائمة انتظار:

1. طبّق مخطط المرافق (ينشئ `mailwoman_geocode_queue` والفهارس والمشغّلات و`mw_enqueue_geocode()`):

   ```sh
   psql "$DATABASE_URL" -f companion/schema.sql
   ```

2. أدرج العناوين في قائمة الانتظار عبر SQL (مرّر `true` كمعامل ثالث لإجراء تحليل مسبق متزامن لحقل `parsed_components` باستخدام `mw_parse_address`):

   ```sql
   SELECT mw_enqueue_geocode('350 5th Ave, New York, NY 10118', 'en-US', true);
   SELECT mw_enqueue_geocode('10 Rue de la Paix, 75002 Paris', 'fr-FR');
   ```

3. شغّل عامل Node.js 24+ الخالي من التبعيات مقابل مثيل قيد التشغيل من `mailwoman serve`:

   ```sh
   node companion/worker.mjs \
     --database-url "$DATABASE_URL" \
     --mailwoman-url http://127.0.0.1:9895
   ```

   مرّر `--once` لتفريغ قائمة الانتظار ثم الإنهاء (مناسب لـ cron أو CI). يحجز العامل الصفوف المعلّقة باستخدام `FOR UPDATE SKIP LOCKED`، ويستدعي `POST /geocode`، ويكتب أشكالًا هندسية دائمة `ST_SetSRID(ST_MakePoint(lon, lat), 4326)` (`geometry(Point, 4326)`) إلى جانب `parsed_components` و`resolution_tier`.

## البناء والاختبار والتحزيم

### البناء من المصدر باستخدام `cargo-pgrx`

المتطلبات المسبقة: سلسلة أدوات Rust (إصدار 2024)، و`clang` / `libclang-dev`، وترويسات تطوير خادم PostgreSQL (`postgresql-server-dev-<major>`)، و`cargo-pgrx` المطابق لـ `Cargo.toml` (`0.19.5`):

```sh
cargo install --locked cargo-pgrx --version 0.19.5
cargo pgrx init --pg17=/usr/lib/postgresql/17/bin/pg_config

# Run in-process PostgreSQL tests against PG 17
cargo pgrx test pg17

# Install into local PostgreSQL 17
cargo pgrx install --release --pg-config /usr/lib/postgresql/17/bin/pg_config
```

### Docker (`postgis/postgis` + `pg_mailwoman`)

ابنِ صورة PostGIS مع تثبيت `pg_mailwoman` مسبقًا:

```sh
docker build --build-arg PG_MAJOR=17 --build-arg POSTGIS_VERSION=3.5 -t pg-mailwoman:17 .
```

اربط مجلد أوزان Mailwoman الخاص بك (على سبيل المثال `-v /path/to/weights:/var/lib/mailwoman/weights:ro`) واضبط `MAILWOMAN_MODEL_DIR=/var/lib/mailwoman/weights/en-us` أو اضبط `mailwoman.model_dir` داخل PostgreSQL.

### PGXN

يتوافق `META.json` مع مواصفة PGXN Meta Spec v1.0.0 لتوزيع أرشيفات المصدر عبر PGXN.

### تحزيم Debian / Ubuntu (Apt) وRHEL / Fedora (RPM)

استخدم `cargo pgrx package` لتجهيز المكتبة المشتركة للامتداد وملف التحكم وسكربتات SQL المُولَّدة ضمن هيكل مجلدات PostgreSQL المستهدف، ثم حزّم الشجرة المُجهَّزة باستخدام `fpm` أو `debhelper` أو `rpmbuild`:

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

## الترخيص

مرخّص ترخيصًا مزدوجًا بموجب `AGPL-3.0-only OR LicenseRef-Commercial`. راجع [LICENSE](./LICENSE).

</div>
