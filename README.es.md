<p align="center">
  <a href="./README.md"><img src="https://img.shields.io/badge/lang-English-334155?style=flat-square" alt="English"></a>
  <a href="./README.de.md"><img src="https://img.shields.io/badge/lang-Deutsch-334155?style=flat-square" alt="Deutsch"></a>
  <a href="./README.es.md"><img src="https://img.shields.io/badge/lang-Espa%C3%B1ol-1d40bc?style=flat-square" alt="Español"></a>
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

Extensión de PostgreSQL y PostGIS construida con [`pgrx`](https://github.com/pgcentralfoundation/pgrx) que integra el analizador neuronal de direcciones postales en Rust puro de Mailwoman (`mailwoman-parse`) directamente dentro de PostgreSQL, junto con un complemento asíncrono de geocodificación PostGIS para el enriquecimiento global de coordenadas.

## Características

- **Análisis neuronal dentro de la base de datos (`mw_parse_address`)**: ejecuta el transformador de tallo de bytes int8 empaquetado `MWN1` de Mailwoman, los canales de evidencia de alimentación suave y el decodificador CRF Viterbi dentro de PostgreSQL sin dependencia de tiempo de ejecución de Node.js.
- **Caché de analizador a nivel de proceso**: almacena en caché cada `Arc<mailwoman_parse::Parser>` cargado por directorio de modelo resuelto dentro de un `OnceLock<RwLock<HashMap<PathBuf, Arc<Parser>>>>`, de modo que las consultas fila por fila reutilizan los pesos cargados sin volver a leerlos del disco.
- **Volatilidad de función segura por defecto**: `mw_parse_address` se declara como `STABLE PARALLEL SAFE` (no `IMMUTABLE`) para que las actualizaciones de los pesos del modelo nunca corrompan silenciosamente los índices de expresión ni las columnas generadas.
- **Normalización determinista de mayúsculas y minúsculas (`mw_normalize_address`)**: declarada `IMMUTABLE PARALLEL SAFE STRICT`, envolviendo `mailwoman_parse::normalize_input_case`.
- **Complemento de enriquecimiento PostGIS (`companion/`)**: tabla `mailwoman_geocode_queue`, disparadores, función auxiliar `mw_enqueue_geocode()` y un trabajador en Node.js 24+ sin dependencias (`companion/worker.mjs`) con `FOR UPDATE SKIP LOCKED` que llama a `mailwoman serve` (`POST /geocode`) y escribe puntos WGS84 permanentes `geometry(Point, 4326)` como complemento global a `postgis_tiger_geocoder`.

## Versiones de PostgreSQL compatibles

PostgreSQL 14, 15, 16, 17 y 18 (probado en CI con `pgrx 0.19.5` de `pg14` a `pg18`, más una prueba de integración con PostGIS).

## Configuración

`pg_mailwoman` resuelve el directorio que contiene `model.mwn1` y `model-card.json` en este orden:

1. Parámetro GUC de PostgreSQL `mailwoman.model_dir` (`GucContext::Userset` — configurable por sesión con `SET`, por base de datos o rol con `ALTER DATABASE` / `ALTER ROLE`, o a nivel de clúster en `postgresql.conf`).
2. Variable de entorno `MAILWOMAN_MODEL_DIR`.
3. Variables de entorno `MAILWOMAN_WEIGHTS_OVERLAY_ROOT` o `MAILWOMAN_DATA_ROOT` (`$MAILWOMAN_DATA_ROOT/weights/en-us`).

Los pesos del modelo se cargan desde el sistema de archivos y nunca se incrustan en el binario de la biblioteca compartida.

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

## Referencia SQL

| Función | Volatilidad / Paralelismo | Descripción |
| --- | --- | --- |
| `mw_parse_address(raw text, locale text DEFAULT 'en-US') RETURNS jsonb` | `STABLE PARALLEL SAFE` | Analiza `raw` en JSONB estructurado (`components`, `spans`, `tokens`, `locale_country`, `outcome_distribution`). Pasar `NULL` en `locale` desactiva la pista de configuración regional; pasar `NULL` en `raw` devuelve `NULL`. |
| `mw_normalize_address(raw text) RETURNS text` | `IMMUTABLE PARALLEL SAFE STRICT` | Aplica el normalizador determinista de mayúsculas y minúsculas de Mailwoman (`normalize_input_case`). |
| `mw_model_version() RETURNS text` | `STABLE PARALLEL SAFE` | Devuelve la cadena `version` de `model-card.json` para el directorio de modelo configurado, o `NULL` cuando no hay ningún directorio de modelo configurado. |

## Índices de expresión opcionales (envoltorio `IMMUTABLE` fijado por versión)

`mw_parse_address` es `STABLE` en lugar de `IMMUTABLE` porque actualizar `model.mwn1` puede cambiar los fragmentos y componentes analizados. Los índices de expresión de PostgreSQL y las columnas generadas `STORED` requieren funciones `IMMUTABLE`; marcar `mw_parse_address` como `IMMUTABLE` permitiría que las entradas de índice almacenadas diverjan silenciosamente de los resultados de las consultas en vivo tras una actualización del modelo.

Si necesita un índice de expresión sobre los componentes analizados, defina un envoltorio `IMMUTABLE` explícito y fijado a una versión (consulte [sql/immutable-wrapper-example.sql](./sql/immutable-wrapper-example.sql)) y ejecute `REINDEX INDEX CONCURRENTLY` cada vez que actualice los pesos:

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

## Complemento de enriquecimiento PostGIS

PostGIS incluye `postgis_tiger_geocoder` para los datos TIGER/Line de Estados Unidos, mientras que la geocodificación global requiere grandes bases de datos espaciales de solo lectura que no deben residir en la memoria del proceso backend de PostgreSQL. El directorio `companion/` ofrece un complemento global respaldado por cola:

1. Aplique el esquema del complemento (crea `mailwoman_geocode_queue`, índices, disparadores y `mw_enqueue_geocode()`):

   ```sh
   psql "$DATABASE_URL" -f companion/schema.sql
   ```

2. Encole direcciones en SQL (pase `true` como tercer argumento para preanalizar `parsed_components` de forma síncrona con `mw_parse_address`):

   ```sql
   SELECT mw_enqueue_geocode('350 5th Ave, New York, NY 10118', 'en-US', true);
   SELECT mw_enqueue_geocode('10 Rue de la Paix, 75002 Paris', 'fr-FR');
   ```

3. Ejecute el trabajador de Node.js 24+ sin dependencias contra una instancia en ejecución de `mailwoman serve`:

   ```sh
   node companion/worker.mjs \
     --database-url "$DATABASE_URL" \
     --mailwoman-url http://127.0.0.1:9895
   ```

   Pase `--once` para vaciar la cola y salir (adecuado para cron o CI). El trabajador reclama filas pendientes con `FOR UPDATE SKIP LOCKED`, llama a `POST /geocode` y escribe geometrías permanentes `ST_SetSRID(ST_MakePoint(lon, lat), 4326)` (`geometry(Point, 4326)`) junto con `parsed_components` y `resolution_tier`.

## Compilación, pruebas y empaquetado

### Compilar desde el código fuente con `cargo-pgrx`

Requisitos previos: cadena de herramientas Rust (edición 2024), `clang` / `libclang-dev`, encabezados de desarrollo del servidor PostgreSQL (`postgresql-server-dev-<major>`) y `cargo-pgrx` coincidente con `Cargo.toml` (`0.19.5`):

```sh
cargo install --locked cargo-pgrx --version 0.19.5
cargo pgrx init --pg17=/usr/lib/postgresql/17/bin/pg_config

# Run in-process PostgreSQL tests against PG 17
cargo pgrx test pg17

# Install into local PostgreSQL 17
cargo pgrx install --release --pg-config /usr/lib/postgresql/17/bin/pg_config
```

### Docker (`postgis/postgis` + `pg_mailwoman`)

Construya una imagen de PostGIS con `pg_mailwoman` preinstalado:

```sh
docker build --build-arg PG_MAJOR=17 --build-arg POSTGIS_VERSION=3.5 -t pg-mailwoman:17 .
```

Monte su directorio de pesos de Mailwoman (por ejemplo `-v /path/to/weights:/var/lib/mailwoman/weights:ro`) y defina `MAILWOMAN_MODEL_DIR=/var/lib/mailwoman/weights/en-us` o configure `mailwoman.model_dir` en PostgreSQL.

### PGXN

`META.json` cumple con PGXN Meta Spec v1.0.0 para la distribución de archivos fuente a través de PGXN.

### Empaquetado para Debian / Ubuntu (Apt) y RHEL / Fedora (RPM)

Use `cargo pgrx package` para preparar la biblioteca compartida de la extensión, el archivo de control y los scripts SQL generados bajo la estructura de directorios de PostgreSQL de destino, y luego empaquete el árbol preparado con `fpm`, `debhelper` o `rpmbuild`:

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

## Licencia

Con licencia dual bajo `AGPL-3.0-only OR LicenseRef-Commercial`. Consulte [LICENSE](./LICENSE).
