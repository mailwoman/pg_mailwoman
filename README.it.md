<p align="center">
  <a href="./README.md"><img src="https://mailwoman.post/img/badges/lang-en-inactive.svg" alt="English"></a>
  <a href="./README.de.md"><img src="https://mailwoman.post/img/badges/lang-de-inactive.svg" alt="Deutsch"></a>
  <a href="./README.es.md"><img src="https://mailwoman.post/img/badges/lang-es-inactive.svg" alt="Español"></a>
  <a href="./README.fr.md"><img src="https://mailwoman.post/img/badges/lang-fr-inactive.svg" alt="Français"></a>
  <a href="./README.it.md"><img src="https://mailwoman.post/img/badges/lang-it-active.svg" alt="Italiano"></a>
  <a href="./README.pt-BR.md"><img src="https://mailwoman.post/img/badges/lang-pt-BR-inactive.svg" alt="Português (Brasil)"></a>
  <a href="./README.ar.md"><img src="https://mailwoman.post/img/badges/lang-ar-inactive.svg" alt="العربية"></a>
  <a href="./README.zh-Hans.md"><img src="https://mailwoman.post/img/badges/lang-zh-Hans-inactive.svg" alt="简体中文"></a>
  <a href="./README.zh-Hant.md"><img src="https://mailwoman.post/img/badges/lang-zh-Hant-inactive.svg" alt="繁體中文"></a>
  <a href="./README.ja.md"><img src="https://mailwoman.post/img/badges/lang-ja-inactive.svg" alt="日本語"></a>
  <a href="./README.ko.md"><img src="https://mailwoman.post/img/badges/lang-ko-inactive.svg" alt="한국어"></a>
</p>

# pg_mailwoman

Estensione PostgreSQL e PostGIS realizzata con [`pgrx`](https://github.com/pgcentralfoundation/pgrx) che integra il parser neurale di indirizzi postali in Rust puro di Mailwoman (`mailwoman-parse`) direttamente all'interno di PostgreSQL, insieme a un componente asincrono di geocodifica PostGIS per l'arricchimento globale delle coordinate.

## Funzionalità

- **Parsing neurale in-database (`mw_parse_address`)**: esegue il trasformatore compatto int8 `MWN1` con byte-stem di Mailwoman, i canali di evidenza soft-feed e il decodificatore CRF Viterbi all'interno di PostgreSQL senza alcuna dipendenza di runtime Node.js.
- **Cache del parser a livello di processo**: memorizza nella cache ogni `Arc<mailwoman_parse::Parser>` caricato per directory di modello risolta all'interno di un `OnceLock<RwLock<HashMap<PathBuf, Arc<Parser>>>>`, così che le query riga per riga riutilizzino i pesi caricati senza rileggerli dal disco.
- **Volatilità sicura per impostazione predefinita**: `mw_parse_address` è dichiarata `STABLE PARALLEL SAFE` (non `IMMUTABLE`), evitando che gli aggiornamenti dei pesi del modello corrompano silenziosamente gli indici su espressioni o le colonne generate.
- **Normalizzazione deterministica di maiuscole e minuscole (`mw_normalize_address`)**: dichiarata `IMMUTABLE PARALLEL SAFE STRICT`, che incapsula `mailwoman_parse::normalize_input_case`.
- **Componente di arricchimento PostGIS (`companion/`)**: tabella `mailwoman_geocode_queue`, trigger, funzione helper `mw_enqueue_geocode()` e un worker Node.js 24+ senza dipendenze (`companion/worker.mjs`) basato su `FOR UPDATE SKIP LOCKED` che chiama `mailwoman serve` (`POST /geocode`) e scrive punti WGS84 permanenti `geometry(Point, 4326)` come complemento globale a `postgis_tiger_geocoder`.

## Versioni di PostgreSQL supportate

PostgreSQL 14, 15, 16, 17 e 18 (testato in CI con `pgrx 0.19.5` da `pg14` a `pg18`, oltre a un test di integrazione PostGIS).

## Configurazione

`pg_mailwoman` risolve la directory contenente `model.mwn1` e `model-card.json` in questo ordine:

1. Parametro GUC di PostgreSQL `mailwoman.model_dir` (`GucContext::Userset` — configurabile per sessione con `SET`, per database/ruolo con `ALTER DATABASE` / `ALTER ROLE` o a livello di cluster in `postgresql.conf`).
2. Variabile d'ambiente `MAILWOMAN_MODEL_DIR`.
3. Variabili d'ambiente `MAILWOMAN_WEIGHTS_OVERLAY_ROOT` o `MAILWOMAN_DATA_ROOT` (`$MAILWOMAN_DATA_ROOT/weights/en-us`).

I pesi del modello vengono caricati dal filesystem e non sono mai incorporati nel binario della libreria condivisa.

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

## Riferimento SQL

| Funzione | Volatilità / Parallelismo | Descrizione |
| --- | --- | --- |
| `mw_parse_address(raw text, locale text DEFAULT 'en-US') RETURNS jsonb` | `STABLE PARALLEL SAFE` | Analizza `raw` in JSONB strutturato (`components`, `spans`, `tokens`, `locale_country`, `outcome_distribution`). Passare `NULL` per `locale` disabilita il suggerimento di locale; passare `NULL` per `raw` restituisce `NULL`. |
| `mw_normalize_address(raw text) RETURNS text` | `IMMUTABLE PARALLEL SAFE STRICT` | Applica il normalizzatore deterministico di maiuscole e minuscole di Mailwoman (`normalize_input_case`). |
| `mw_model_version() RETURNS text` | `STABLE PARALLEL SAFE` | Restituisce la stringa `version` da `model-card.json` per la directory del modello configurata, oppure `NULL` quando nessuna directory del modello è configurata. |

## Indici su espressioni opzionali (wrapper `IMMUTABLE` vincolato alla versione)

`mw_parse_address` è `STABLE` anziché `IMMUTABLE` perché l'aggiornamento di `model.mwn1` può modificare gli intervalli e i componenti analizzati. Gli indici su espressioni di PostgreSQL e le colonne generate `STORED` richiedono funzioni `IMMUTABLE`; contrassegnare `mw_parse_address` come `IMMUTABLE` consentirebbe alle voci di indice memorizzate di discostarsi silenziosamente dai risultati delle query live dopo un aggiornamento del modello.

Se è necessario un indice su espressioni sui componenti analizzati, definire un wrapper `IMMUTABLE` esplicito e vincolato alla versione (vedere [sql/immutable-wrapper-example.sql](./sql/immutable-wrapper-example.sql)) ed eseguire `REINDEX INDEX CONCURRENTLY` ogni volta che si aggiornano i pesi:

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

## Componente di arricchimento PostGIS

PostGIS fornisce `postgis_tiger_geocoder` per i dati statunitensi TIGER/Line, mentre la geocodifica globale richiede grandi database spaziali di sola lettura che non appartengono alla memoria del backend PostgreSQL. La directory `companion/` fornisce un complemento globale basato su coda:

1. Applicare lo schema del componente (crea `mailwoman_geocode_queue`, indici, trigger e `mw_enqueue_geocode()`):

   ```sh
   psql "$DATABASE_URL" -f companion/schema.sql
   ```

2. Accodare indirizzi in SQL (passare `true` come terzo argomento per pre-analizzare `parsed_components` in modo sincrono con `mw_parse_address`):

   ```sql
   SELECT mw_enqueue_geocode('350 5th Ave, New York, NY 10118', 'en-US', true);
   SELECT mw_enqueue_geocode('10 Rue de la Paix, 75002 Paris', 'fr-FR');
   ```

3. Eseguire il worker Node.js 24+ senza dipendenze contro un'istanza attiva di `mailwoman serve`:

   ```sh
   node companion/worker.mjs \
     --database-url "$DATABASE_URL" \
     --mailwoman-url http://127.0.0.1:9895
   ```

   Passare `--once` per svuotare la coda e terminare (adatto per cron o CI). Il worker acquisisce le righe in attesa con `FOR UPDATE SKIP LOCKED`, chiama `POST /geocode` e scrive geometrie permanenti `ST_SetSRID(ST_MakePoint(lon, lat), 4326)` (`geometry(Point, 4326)`) insieme a `parsed_components` e `resolution_tier`.

## Compilazione, test e pacchettizzazione

### Compilare dai sorgenti con `cargo-pgrx`

Prerequisiti: toolchain Rust (edition 2024), `clang` / `libclang-dev`, header di sviluppo del server PostgreSQL (`postgresql-server-dev-<major>`) e `cargo-pgrx` corrispondente a `Cargo.toml` (`0.19.5`):

```sh
cargo install --locked cargo-pgrx --version 0.19.5
cargo pgrx init --pg17=/usr/lib/postgresql/17/bin/pg_config

# Run in-process PostgreSQL tests against PG 17
cargo pgrx test pg17

# Install into local PostgreSQL 17
cargo pgrx install --release --pg-config /usr/lib/postgresql/17/bin/pg_config
```

### Docker (`postgis/postgis` + `pg_mailwoman`)

Compilare un'immagine PostGIS con `pg_mailwoman` preinstallato:

```sh
docker build --build-arg PG_MAJOR=17 --build-arg POSTGIS_VERSION=3.5 -t pg-mailwoman:17 .
```

Montare la directory dei pesi Mailwoman (ad esempio `-v /path/to/weights:/var/lib/mailwoman/weights:ro`) e impostare `MAILWOMAN_MODEL_DIR=/var/lib/mailwoman/weights/en-us` oppure configurare `mailwoman.model_dir` in PostgreSQL.

### PGXN

`META.json` è conforme alla specifica PGXN Meta Spec v1.0.0 per la distribuzione di archivi sorgenti tramite PGXN.

### Pacchettizzazione Debian / Ubuntu (Apt) e RHEL / Fedora (RPM)

Utilizzare `cargo pgrx package` per predisporre la libreria condivisa dell'estensione, il file di controllo e gli script SQL generati secondo la struttura di directory PostgreSQL di destinazione, quindi impacchettare l'albero generato con `fpm`, `debhelper` o `rpmbuild`:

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

## Licenza

Doppia licenza `AGPL-3.0-only OR LicenseRef-Commercial`. Vedere [LICENSE](./LICENSE).
