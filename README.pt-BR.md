<p align="center">
  <a href="./README.md"><img src="https://img.shields.io/badge/lang-English-334155?style=flat-square" alt="English"></a>
  <a href="./README.de.md"><img src="https://img.shields.io/badge/lang-Deutsch-334155?style=flat-square" alt="Deutsch"></a>
  <a href="./README.es.md"><img src="https://img.shields.io/badge/lang-Espa%C3%B1ol-334155?style=flat-square" alt="Español"></a>
  <a href="./README.fr.md"><img src="https://img.shields.io/badge/lang-Fran%C3%A7ais-334155?style=flat-square" alt="Français"></a>
  <a href="./README.it.md"><img src="https://img.shields.io/badge/lang-Italiano-334155?style=flat-square" alt="Italiano"></a>
  <a href="./README.pt-BR.md"><img src="https://img.shields.io/badge/lang-Portugu%C3%AAs%20(BR)-1d40bc?style=flat-square" alt="Português (Brasil)"></a>
  <a href="./README.ar.md"><img src="https://img.shields.io/badge/lang-%D8%A7%D9%84%D8%B9%D8%B1%D8%A8%D9%8A%D8%A9-334155?style=flat-square" alt="العربية"></a>
  <a href="./README.zh-Hans.md"><img src="https://img.shields.io/badge/lang-%E7%AE%80%E4%BD%93%E4%B8%AD%E6%96%87-334155?style=flat-square" alt="简体中文"></a>
  <a href="./README.zh-Hant.md"><img src="https://img.shields.io/badge/lang-%E7%B9%81%E9%AB%94%E4%B8%AD%E6%96%87-334155?style=flat-square" alt="繁體中文"></a>
  <a href="./README.ja.md"><img src="https://img.shields.io/badge/lang-%E6%97%A5%E6%9C%AC%E8%AA%9E-334155?style=flat-square" alt="日本語"></a>
  <a href="./README.ko.md"><img src="https://img.shields.io/badge/lang-%ED%95%9C%EA%B5%AD%EC%96%B4-334155?style=flat-square" alt="한국어"></a>
</p>

# pg_mailwoman

Extensão PostgreSQL e PostGIS construída com [`pgrx`](https://github.com/pgcentralfoundation/pgrx) que incorpora o analisador neural de endereços postais em Rust puro do Mailwoman (`mailwoman-parse`) diretamente no PostgreSQL, além de um complemento assíncrono de geocodificação PostGIS para enriquecimento global de coordenadas.

## Recursos

- **Análise neural dentro do banco de dados (`mw_parse_address`)**: executa o transformer compacto int8 `MWN1` com byte-stem do Mailwoman, os canais de evidência soft-feed e o decodificador CRF Viterbi dentro do PostgreSQL, sem dependência de runtime Node.js.
- **Cache de analisador por processo**: armazena em cache cada `Arc<mailwoman_parse::Parser>` carregado por diretório de modelo resolvido em um `OnceLock<RwLock<HashMap<PathBuf, Arc<Parser>>>>`, permitindo que consultas linha a linha reutilizem pesos carregados sem recarregá-los do disco.
- **Volatilidade de função segura por padrão**: `mw_parse_address` é declarada como `STABLE PARALLEL SAFE` (não `IMMUTABLE`) para que atualizações dos pesos do modelo nunca corrompam silenciosamente índices de expressão ou colunas geradas.
- **Normalização determinística de maiúsculas e minúsculas (`mw_normalize_address`)**: declarada como `IMMUTABLE PARALLEL SAFE STRICT`, encapsulando `mailwoman_parse::normalize_input_case`.
- **Complemento de enriquecimento PostGIS (`companion/`)**: tabela `mailwoman_geocode_queue`, triggers, função auxiliar `mw_enqueue_geocode()` e um worker em Node.js 24+ sem dependências (`companion/worker.mjs`) com `FOR UPDATE SKIP LOCKED` que chama `mailwoman serve` (`POST /geocode`) e grava pontos WGS84 permanentes `geometry(Point, 4326)` como complemento global ao `postgis_tiger_geocoder`.

## Versões suportadas do PostgreSQL

PostgreSQL 14, 15, 16, 17 e 18 (testado em CI com `pgrx 0.19.5` de `pg14` a `pg18`, além de um teste de integração com PostGIS).

## Configuração

O `pg_mailwoman` resolve o diretório que contém `model.mwn1` e `model-card.json` nesta ordem:

1. Parâmetro GUC do PostgreSQL `mailwoman.model_dir` (`GucContext::Userset` — configurável por sessão com `SET`, por banco de dados/função com `ALTER DATABASE` / `ALTER ROLE` ou em todo o cluster em `postgresql.conf`).
2. Variável de ambiente `MAILWOMAN_MODEL_DIR`.
3. Variáveis de ambiente `MAILWOMAN_WEIGHTS_OVERLAY_ROOT` ou `MAILWOMAN_DATA_ROOT` (`$MAILWOMAN_DATA_ROOT/weights/en-us`).

Os pesos do modelo são carregados a partir do sistema de arquivos e nunca são incorporados ao binário da biblioteca compartilhada.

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

## Referência SQL

| Função | Volatilidade / Paralelismo | Descrição |
| --- | --- | --- |
| `mw_parse_address(raw text, locale text DEFAULT 'en-US') RETURNS jsonb` | `STABLE PARALLEL SAFE` | Analisa `raw` em JSONB estruturado (`components`, `spans`, `tokens`, `locale_country`, `outcome_distribution`). Passar `NULL` para `locale` desativa a dica de localidade; passar `NULL` para `raw` retorna `NULL`. |
| `mw_normalize_address(raw text) RETURNS text` | `IMMUTABLE PARALLEL SAFE STRICT` | Aplica o normalizador determinístico de maiúsculas e minúsculas do Mailwoman (`normalize_input_case`). |
| `mw_model_version() RETURNS text` | `STABLE PARALLEL SAFE` | Retorna a string `version` de `model-card.json` para o diretório de modelo configurado, ou `NULL` quando nenhum diretório de modelo está configurado. |

## Índices de expressão opcionais (wrapper `IMMUTABLE` fixado por versão)

`mw_parse_address` é `STABLE` em vez de `IMMUTABLE` porque atualizar `model.mwn1` pode alterar os trechos e componentes analisados. Índices de expressão do PostgreSQL e colunas geradas `STORED` exigem funções `IMMUTABLE`; marcar `mw_parse_address` como `IMMUTABLE` permitiria que entradas de índice armazenadas divergissem silenciosamente dos resultados de consultas ao vivo após uma atualização do modelo.

Se você precisar de um índice de expressão sobre componentes analisados, defina um wrapper `IMMUTABLE` explícito fixado por versão (veja [sql/immutable-wrapper-example.sql](./sql/immutable-wrapper-example.sql)) e execute `REINDEX INDEX CONCURRENTLY` sempre que atualizar os pesos:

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

## Complemento de enriquecimento PostGIS

O PostGIS traz o `postgis_tiger_geocoder` para dados TIGER/Line dos EUA, enquanto a geocodificação global exige grandes bancos de dados espaciais somente leitura que não devem residir na memória do backend do PostgreSQL. O diretório `companion/` oferece um complemento global baseado em fila:

1. Aplique o esquema do complemento (cria `mailwoman_geocode_queue`, índices, triggers e `mw_enqueue_geocode()`):

   ```sh
   psql "$DATABASE_URL" -f companion/schema.sql
   ```

2. Enfileire endereços em SQL (passe `true` como terceiro argumento para pré-analisar `parsed_components` de forma síncrona com `mw_parse_address`):

   ```sql
   SELECT mw_enqueue_geocode('350 5th Ave, New York, NY 10118', 'en-US', true);
   SELECT mw_enqueue_geocode('10 Rue de la Paix, 75002 Paris', 'fr-FR');
   ```

3. Execute o worker em Node.js 24+ sem dependências apontando para uma instância em execução de `mailwoman serve`:

   ```sh
   node companion/worker.mjs \
     --database-url "$DATABASE_URL" \
     --mailwoman-url http://127.0.0.1:9895
   ```

   Passe `--once` para esvaziar a fila e encerrar (adequado para cron ou CI). O worker reserva linhas pendentes com `FOR UPDATE SKIP LOCKED`, chama `POST /geocode` e grava geometrias permanentes `ST_SetSRID(ST_MakePoint(lon, lat), 4326)` (`geometry(Point, 4326)`) juntamente com `parsed_components` e `resolution_tier`.

## Compilação, testes e empacotamento

### Compilar a partir do código-fonte com `cargo-pgrx`

Pré-requisitos: toolchain Rust (edição 2024), `clang` / `libclang-dev`, cabeçalhos de desenvolvimento do servidor PostgreSQL (`postgresql-server-dev-<major>`) e `cargo-pgrx` compatível com `Cargo.toml` (`0.19.5`):

```sh
cargo install --locked cargo-pgrx --version 0.19.5
cargo pgrx init --pg17=/usr/lib/postgresql/17/bin/pg_config

# Run in-process PostgreSQL tests against PG 17
cargo pgrx test pg17

# Install into local PostgreSQL 17
cargo pgrx install --release --pg-config /usr/lib/postgresql/17/bin/pg_config
```

### Docker (`postgis/postgis` + `pg_mailwoman`)

Construa uma imagem PostGIS com `pg_mailwoman` pré-instalado:

```sh
docker build --build-arg PG_MAJOR=17 --build-arg POSTGIS_VERSION=3.5 -t pg-mailwoman:17 .
```

Monte seu diretório de pesos do Mailwoman (por exemplo `-v /path/to/weights:/var/lib/mailwoman/weights:ro`) e defina `MAILWOMAN_MODEL_DIR=/var/lib/mailwoman/weights/en-us` ou configure `mailwoman.model_dir` no PostgreSQL.

### PGXN

`META.json` segue a especificação PGXN Meta Spec v1.0.0 para distribuição de arquivos-fonte via PGXN.

### Empacotamento Debian / Ubuntu (Apt) e RHEL / Fedora (RPM)

Use `cargo pgrx package` para organizar a biblioteca compartilhada da extensão, o arquivo de controle e os scripts SQL gerados na estrutura de diretórios do PostgreSQL de destino e, em seguida, empacote a árvore gerada com `fpm`, `debhelper` ou `rpmbuild`:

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

## Licença

Licenciamento duplo sob `AGPL-3.0-only OR LicenseRef-Commercial`. Consulte [LICENSE](./LICENSE).
