<p align="center">
  <a href="./README.md"><img src="https://img.shields.io/badge/lang-English-334155?style=flat-square" alt="English"></a>
  <a href="./README.de.md"><img src="https://img.shields.io/badge/lang-Deutsch-1d40bc?style=flat-square" alt="Deutsch"></a>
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

PostgreSQL- und PostGIS-Erweiterung auf Basis von [`pgrx`](https://github.com/pgcentralfoundation/pgrx), die Mailwomans rein in Rust implementierten neuronalen Postadress-Parser (`mailwoman-parse`) direkt in PostgreSQL einbettet, ergänzt um einen asynchronen PostGIS-Geokodierungs-Begleiter für weltweite Koordinatenanreicherung.

## Funktionen

- **Neuronales Parsing direkt in der Datenbank (`mw_parse_address`)**: führt Mailwomans gepackten int8-Byte-Stem-Transformer im Format `MWN1`, Soft-Feed-Evidenzkanäle und den CRF-Viterbi-Decoder direkt in PostgreSQL ohne Node.js-Laufzeitabhängigkeit aus.
- **Prozessweiter Parser-Cache**: speichert jede geladene `Arc<mailwoman_parse::Parser>`-Instanz pro aufgelöstem Modellverzeichnis in einem `OnceLock<RwLock<HashMap<PathBuf, Arc<Parser>>>>`, sodass zeilenweise Abfragen geladene Gewichte wiederverwenden, ohne sie erneut von der Festplatte zu laden.
- **Sichere Funktionsvolatilität als Standard**: `mw_parse_address` ist als `STABLE PARALLEL SAFE` (nicht `IMMUTABLE`) deklariert, sodass Aktualisierungen der Modellgewichte niemals stillschweigend Ausdrucksindizes oder generierte Spalten beschädigen.
- **Deterministische Groß-/Kleinschreibungs-Normalisierung (`mw_normalize_address`)**: als `IMMUTABLE PARALLEL SAFE STRICT` deklariert und kapselt `mailwoman_parse::normalize_input_case`.
- **PostGIS-Anreicherungsbegleiter (`companion/`)**: Tabelle `mailwoman_geocode_queue`, Trigger, Hilfsfunktion `mw_enqueue_geocode()` sowie ein abhängigkeitsfreier Node.js-24+-Worker (`companion/worker.mjs`) mit `FOR UPDATE SKIP LOCKED`, der `mailwoman serve` (`POST /geocode`) aufruft und dauerhafte WGS84-Punkte vom Typ `geometry(Point, 4326)` als globale Ergänzung zu `postgis_tiger_geocoder` schreibt.

## Unterstützte PostgreSQL-Versionen

PostgreSQL 14, 15, 16, 17 und 18 (getestet in der CI mit `pgrx 0.19.5` von `pg14` bis `pg18` sowie einem PostGIS-Integrationstest).

## Konfiguration

`pg_mailwoman` löst das Verzeichnis mit `model.mwn1` und `model-card.json` in dieser Reihenfolge auf:

1. PostgreSQL-GUC `mailwoman.model_dir` (`GucContext::Userset` — pro Sitzung über `SET`, pro Datenbank/Rolle über `ALTER DATABASE` / `ALTER ROLE` oder clusterweit in `postgresql.conf` konfigurierbar).
2. Umgebungsvariable `MAILWOMAN_MODEL_DIR`.
3. Umgebungsvariablen `MAILWOMAN_WEIGHTS_OVERLAY_ROOT` oder `MAILWOMAN_DATA_ROOT` (`$MAILWOMAN_DATA_ROOT/weights/en-us`).

Modellgewichte werden aus dem Dateisystem geladen und niemals in die Shared-Library-Binärdatei eingebettet.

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

## SQL-Referenz

| Funktion | Volatilität / Parallelität | Beschreibung |
| --- | --- | --- |
| `mw_parse_address(raw text, locale text DEFAULT 'en-US') RETURNS jsonb` | `STABLE PARALLEL SAFE` | Zerlegt `raw` in strukturiertes JSONB (`components`, `spans`, `tokens`, `locale_country`, `outcome_distribution`). Ein `NULL` für `locale` deaktiviert den Locale-Hinweis; ein `NULL` für `raw` gibt `NULL` zurück. |
| `mw_normalize_address(raw text) RETURNS text` | `IMMUTABLE PARALLEL SAFE STRICT` | Wendet Mailwomans deterministischen Groß-/Kleinschreibungs-Normalisierer (`normalize_input_case`) an. |
| `mw_model_version() RETURNS text` | `STABLE PARALLEL SAFE` | Gibt die Zeichenkette `version` aus `model-card.json` für das konfigurierte Modellverzeichnis zurück, oder `NULL`, wenn kein Modellverzeichnis konfiguriert ist. |

## Optionale Ausdrucksindizes (versionsfixierter `IMMUTABLE`-Wrapper)

`mw_parse_address` ist `STABLE` statt `IMMUTABLE`, weil ein Upgrade von `model.mwn1` die geparsten Spannen und Komponenten ändern kann. PostgreSQL-Ausdrucksindizes und `STORED`-generierte Spalten erfordern `IMMUTABLE`-Funktionen; würde man `mw_parse_address` als `IMMUTABLE` markieren, könnten gespeicherte Indexeinträge nach einem Modell-Upgrade stillschweigend von Live-Abfrageergebnissen abweichen.

Wenn Sie einen Ausdrucksindex auf geparsten Komponenten benötigen, definieren Sie einen expliziten, versionsfixierten `IMMUTABLE`-Wrapper (siehe [sql/immutable-wrapper-example.sql](./sql/immutable-wrapper-example.sql)) und führen Sie nach jedem Upgrade der Gewichte `REINDEX INDEX CONCURRENTLY` aus:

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

## PostGIS-Anreicherungsbegleiter

PostGIS liefert `postgis_tiger_geocoder` für US-TIGER/Line-Daten mit, während weltweite Geokodierung große schreibgeschützte Geodatenbanken erfordert, die nicht in den Speicher eines PostgreSQL-Backends gehören. Das Verzeichnis `companion/` stellt eine warteschlangenbasierte globale Ergänzung bereit:

1. Begleiter-Schema anwenden (erstellt `mailwoman_geocode_queue`, Indizes, Trigger und `mw_enqueue_geocode()`):

   ```sh
   psql "$DATABASE_URL" -f companion/schema.sql
   ```

2. Adressen per SQL in die Warteschlange einstellen (übergeben Sie `true` als drittes Argument, um `parsed_components` synchron mit `mw_parse_address` vorab zu parsen):

   ```sql
   SELECT mw_enqueue_geocode('350 5th Ave, New York, NY 10118', 'en-US', true);
   SELECT mw_enqueue_geocode('10 Rue de la Paix, 75002 Paris', 'fr-FR');
   ```

3. Den abhängigkeitsfreien Node.js-24+-Worker gegen eine laufende `mailwoman serve`-Instanz starten:

   ```sh
   node companion/worker.mjs \
     --database-url "$DATABASE_URL" \
     --mailwoman-url http://127.0.0.1:9895
   ```

   Übergeben Sie `--once`, um die Warteschlange vollständig abzuarbeiten und anschließend zu beenden (geeignet für Cron oder CI). Der Worker beansprucht ausstehende Zeilen mit `FOR UPDATE SKIP LOCKED`, ruft `POST /geocode` auf und schreibt dauerhafte `ST_SetSRID(ST_MakePoint(lon, lat), 4326)`-Geometrien (`geometry(Point, 4326)`) zusammen mit `parsed_components` und `resolution_tier`.

## Bauen, Testen und Paketieren

### Aus dem Quellcode mit `cargo-pgrx` bauen

Voraussetzungen: Rust-Toolchain (Edition 2024), `clang` / `libclang-dev`, PostgreSQL-Server-Entwicklungsheader (`postgresql-server-dev-<major>`) und `cargo-pgrx` passend zu `Cargo.toml` (`0.19.5`):

```sh
cargo install --locked cargo-pgrx --version 0.19.5
cargo pgrx init --pg17=/usr/lib/postgresql/17/bin/pg_config

# Run in-process PostgreSQL tests against PG 17
cargo pgrx test pg17

# Install into local PostgreSQL 17
cargo pgrx install --release --pg-config /usr/lib/postgresql/17/bin/pg_config
```

### Docker (`postgis/postgis` + `pg_mailwoman`)

Ein PostGIS-Image mit vorinstalliertem `pg_mailwoman` bauen:

```sh
docker build --build-arg PG_MAJOR=17 --build-arg POSTGIS_VERSION=3.5 -t pg-mailwoman:17 .
```

Binden Sie Ihr Mailwoman-Gewichtsverzeichnis ein (zum Beispiel `-v /path/to/weights:/var/lib/mailwoman/weights:ro`) und setzen Sie `MAILWOMAN_MODEL_DIR=/var/lib/mailwoman/weights/en-us` oder konfigurieren Sie `mailwoman.model_dir` in PostgreSQL.

### PGXN

`META.json` entspricht der PGXN Meta Spec v1.0.0 für die Quellarchiv-Distribution über PGXN.

### Paketierung für Debian / Ubuntu (Apt) und RHEL / Fedora (RPM)

Verwenden Sie `cargo pgrx package`, um die Shared Library der Erweiterung, die Control-Datei und die generierten SQL-Skripte in der Ziel-Verzeichnisstruktur von PostgreSQL bereitzustellen, und verpacken Sie den erzeugten Verzeichnisbaum anschließend mit `fpm`, `debhelper` oder `rpmbuild`:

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

## Lizenz

Doppellizenziert unter `AGPL-3.0-only OR LicenseRef-Commercial`. Siehe [LICENSE](./LICENSE).
