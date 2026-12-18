<p align="center">
  <a href="./README.md"><img src="https://img.shields.io/badge/lang-English-334155?style=flat-square" alt="English"></a>
  <a href="./README.de.md"><img src="https://img.shields.io/badge/lang-Deutsch-334155?style=flat-square" alt="Deutsch"></a>
  <a href="./README.es.md"><img src="https://img.shields.io/badge/lang-Espa%C3%B1ol-334155?style=flat-square" alt="Español"></a>
  <a href="./README.fr.md"><img src="https://img.shields.io/badge/lang-Fran%C3%A7ais-1d40bc?style=flat-square" alt="Français"></a>
  <a href="./README.it.md"><img src="https://img.shields.io/badge/lang-Italiano-334155?style=flat-square" alt="Italiano"></a>
  <a href="./README.pt-BR.md"><img src="https://img.shields.io/badge/lang-Portugu%C3%AAs%20(BR)-334155?style=flat-square" alt="Português (Brasil)"></a>
  <a href="./README.ar.md"><img src="https://img.shields.io/badge/lang-%D8%A7%D9%84%D8%B9%D8%B1%D8%A8%D9%8A%D8%A9-334155?style=flat-square" alt="العربية"></a>
  <a href="./README.zh-Hans.md"><img src="https://img.shields.io/badge/lang-%E7%AE%80%E4%BD%93%E4%B8%AD%E6%96%87-334155?style=flat-square" alt="简体中文"></a>
  <a href="./README.zh-Hant.md"><img src="https://img.shields.io/badge/lang-%E7%B9%81%E9%AB%94%E4%B8%AD%E6%96%87-334155?style=flat-square" alt="繁體中文"></a>
  <a href="./README.ja.md"><img src="https://img.shields.io/badge/lang-%E6%97%A5%E6%9C%AC%E8%AA%9E-334155?style=flat-square" alt="日本語"></a>
  <a href="./README.ko.md"><img src="https://img.shields.io/badge/lang-%ED%95%9C%EA%B5%AD%EC%96%B4-334155?style=flat-square" alt="한국어"></a>
</p>

# pg_mailwoman

Extension PostgreSQL et PostGIS construite avec [`pgrx`](https://github.com/pgcentralfoundation/pgrx) qui intègre l'analyseur neuronal d'adresses postales en Rust pur de Mailwoman (`mailwoman-parse`) directement dans PostgreSQL, accompagnée d'un compagnon asynchrone de géocodage PostGIS pour l'enrichissement mondial en coordonnées.

## Fonctionnalités

- **Analyse neuronale en base de données (`mw_parse_address`)** : exécute le transformeur compact int8 `MWN1` à base d'octets de Mailwoman, les canaux d'indices soft-feed et le décodeur CRF Viterbi directement dans PostgreSQL, sans aucune dépendance d'exécution Node.js.
- **Cache d'analyseur à l'échelle du processus** : met en cache chaque `Arc<mailwoman_parse::Parser>` chargé par répertoire de modèle résolu dans un `OnceLock<RwLock<HashMap<PathBuf, Arc<Parser>>>>` afin que les requêtes ligne par ligne réutilisent les poids chargés sans relecture disque.
- **Volatilité de fonction sûre par défaut** : `mw_parse_address` est déclarée `STABLE PARALLEL SAFE` (et non `IMMUTABLE`) afin que les mises à jour des poids du modèle ne corrompent jamais silencieusement les index d'expression ou les colonnes générées.
- **Normalisation déterministe de la casse (`mw_normalize_address`)** : déclarée `IMMUTABLE PARALLEL SAFE STRICT`, encapsulant `mailwoman_parse::normalize_input_case`.
- **Compagnon d'enrichissement PostGIS (`companion/`)** : table `mailwoman_geocode_queue`, déclencheurs, fonction utilitaire `mw_enqueue_geocode()` et worker Node.js 24+ sans dépendance (`companion/worker.mjs`) utilisant `FOR UPDATE SKIP LOCKED` qui appelle `mailwoman serve` (`POST /geocode`) et écrit des points WGS84 permanents `geometry(Point, 4326)` en complément mondial de `postgis_tiger_geocoder`.

## Versions de PostgreSQL prises en charge

PostgreSQL 14, 15, 16, 17 et 18 (testé en CI avec `pgrx 0.19.5` de `pg14` à `pg18`, plus un test d'intégration PostGIS).

## Configuration

`pg_mailwoman` résout le répertoire contenant `model.mwn1` et `model-card.json` dans cet ordre :

1. Paramètre GUC PostgreSQL `mailwoman.model_dir` (`GucContext::Userset` — configurable par session avec `SET`, par base de données/rôle avec `ALTER DATABASE` / `ALTER ROLE`, ou à l'échelle du cluster dans `postgresql.conf`).
2. Variable d'environnement `MAILWOMAN_MODEL_DIR`.
3. Variables d'environnement `MAILWOMAN_WEIGHTS_OVERLAY_ROOT` ou `MAILWOMAN_DATA_ROOT` (`$MAILWOMAN_DATA_ROOT/weights/en-us`).

Les poids du modèle sont chargés depuis le système de fichiers et ne sont jamais intégrés dans le binaire de la bibliothèque partagée.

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

## Référence SQL

| Fonction | Volatilité / Parallélisme | Description |
| --- | --- | --- |
| `mw_parse_address(raw text, locale text DEFAULT 'en-US') RETURNS jsonb` | `STABLE PARALLEL SAFE` | Analyse `raw` en JSONB structuré (`components`, `spans`, `tokens`, `locale_country`, `outcome_distribution`). Passer `NULL` pour `locale` désactive l'indice de locale ; passer `NULL` pour `raw` renvoie `NULL`. |
| `mw_normalize_address(raw text) RETURNS text` | `IMMUTABLE PARALLEL SAFE STRICT` | Applique le normalisateur déterministe de casse de Mailwoman (`normalize_input_case`). |
| `mw_model_version() RETURNS text` | `STABLE PARALLEL SAFE` | Renvoie la chaîne `version` issue de `model-card.json` pour le répertoire de modèle configuré, ou `NULL` lorsqu'aucun répertoire de modèle n'est configuré. |

## Index d'expression optionnels (enveloppe `IMMUTABLE` figée par version)

`mw_parse_address` est `STABLE` plutôt qu'`IMMUTABLE` car la mise à niveau de `model.mwn1` peut modifier les segments et composants analysés. Les index d'expression PostgreSQL et les colonnes générées `STORED` exigent des fonctions `IMMUTABLE` ; marquer `mw_parse_address` comme `IMMUTABLE` laisserait les entrées d'index stockées diverger silencieusement des résultats des requêtes en direct après une mise à niveau du modèle.

Si vous avez besoin d'un index d'expression sur les composants analysés, définissez une enveloppe `IMMUTABLE` explicite et figée par version (voir [sql/immutable-wrapper-example.sql](./sql/immutable-wrapper-example.sql)) et exécutez `REINDEX INDEX CONCURRENTLY` à chaque mise à jour des poids :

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

## Compagnon d'enrichissement PostGIS

PostGIS fournit `postgis_tiger_geocoder` pour les données américaines TIGER/Line, tandis que le géocodage mondial nécessite de volumineuses bases de données spatiales en lecture seule qui n'ont pas leur place dans la mémoire d'un processus backend PostgreSQL. Le répertoire `companion/` fournit un complément mondial basé sur une file d'attente :

1. Appliquez le schéma du compagnon (crée `mailwoman_geocode_queue`, les index, les déclencheurs et `mw_enqueue_geocode()`) :

   ```sh
   psql "$DATABASE_URL" -f companion/schema.sql
   ```

2. Ajoutez des adresses à la file en SQL (passez `true` comme troisième argument pour pré-analyser `parsed_components` de manière synchrone avec `mw_parse_address`) :

   ```sql
   SELECT mw_enqueue_geocode('350 5th Ave, New York, NY 10118', 'en-US', true);
   SELECT mw_enqueue_geocode('10 Rue de la Paix, 75002 Paris', 'fr-FR');
   ```

3. Lancez le worker Node.js 24+ sans dépendance contre une instance active de `mailwoman serve` :

   ```sh
   node companion/worker.mjs \
     --database-url "$DATABASE_URL" \
     --mailwoman-url http://127.0.0.1:9895
   ```

   Passez `--once` pour vider la file et quitter (adapté à cron ou à la CI). Le worker réserve les lignes en attente avec `FOR UPDATE SKIP LOCKED`, appelle `POST /geocode` et écrit des géométries permanentes `ST_SetSRID(ST_MakePoint(lon, lat), 4326)` (`geometry(Point, 4326)`) aux côtés de `parsed_components` et `resolution_tier`.

## Compilation, tests et empaquetage

### Compiler depuis les sources avec `cargo-pgrx`

Prérequis : chaîne d'outils Rust (édition 2024), `clang` / `libclang-dev`, en-têtes de développement du serveur PostgreSQL (`postgresql-server-dev-<major>`) et `cargo-pgrx` correspondant à `Cargo.toml` (`0.19.5`) :

```sh
cargo install --locked cargo-pgrx --version 0.19.5
cargo pgrx init --pg17=/usr/lib/postgresql/17/bin/pg_config

# Run in-process PostgreSQL tests against PG 17
cargo pgrx test pg17

# Install into local PostgreSQL 17
cargo pgrx install --release --pg-config /usr/lib/postgresql/17/bin/pg_config
```

### Docker (`postgis/postgis` + `pg_mailwoman`)

Construisez une image PostGIS avec `pg_mailwoman` préinstallé :

```sh
docker build --build-arg PG_MAJOR=17 --build-arg POSTGIS_VERSION=3.5 -t pg-mailwoman:17 .
```

Montez votre répertoire de poids Mailwoman (par exemple `-v /path/to/weights:/var/lib/mailwoman/weights:ro`) et définissez `MAILWOMAN_MODEL_DIR=/var/lib/mailwoman/weights/en-us` ou configurez `mailwoman.model_dir` dans PostgreSQL.

### PGXN

`META.json` est conforme à la spécification PGXN Meta Spec v1.0.0 pour la distribution d'archives sources via PGXN.

### Empaquetage Debian / Ubuntu (Apt) et RHEL / Fedora (RPM)

Utilisez `cargo pgrx package` pour préparer la bibliothèque partagée de l'extension, le fichier de contrôle et les scripts SQL générés dans l'arborescence cible de PostgreSQL, puis empaquetez le répertoire obtenu avec `fpm`, `debhelper` ou `rpmbuild` :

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

## Licence

Double licence `AGPL-3.0-only OR LicenseRef-Commercial`. Voir [LICENSE](./LICENSE).
