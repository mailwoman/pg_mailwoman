# SPDX-FileCopyrightText: Teffen Ellis and Mailwoman contributors
# SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Commercial

ARG PG_MAJOR=17
ARG POSTGIS_VERSION=3.5

FROM postgis/postgis:${PG_MAJOR}-${POSTGIS_VERSION} AS builder

ARG PG_MAJOR=17
ARG PGRX_VERSION=0.19.5

RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential \
    ca-certificates \
    clang \
    curl \
    git \
    libclang-dev \
    libssl-dev \
    pkg-config \
    postgresql-server-dev-${PG_MAJOR} \
    && rm -rf /var/lib/apt/lists/*

ENV RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    PATH=/usr/local/cargo/bin:$PATH

RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
    | sh -s -- -y --profile minimal --default-toolchain stable

RUN cargo install --locked cargo-pgrx --version "${PGRX_VERSION}" \
    && cargo pgrx init "--pg${PG_MAJOR}"="$(which pg_config)"

WORKDIR /build
COPY Cargo.toml pg_mailwoman.control ./
COPY src ./src

RUN cargo pgrx package --pg-config "$(which pg_config)" --out-dir /dist

FROM postgis/postgis:${PG_MAJOR}-${POSTGIS_VERSION}

ARG PG_MAJOR=17

COPY --from=builder /dist/usr/lib/postgresql/${PG_MAJOR}/lib/pg_mailwoman.so /usr/lib/postgresql/${PG_MAJOR}/lib/
COPY --from=builder /dist/usr/share/postgresql/${PG_MAJOR}/extension/pg_mailwoman* /usr/share/postgresql/${PG_MAJOR}/extension/
COPY companion/schema.sql /usr/share/pg_mailwoman/companion-schema.sql
COPY sql/immutable-wrapper-example.sql /usr/share/pg_mailwoman/immutable-wrapper-example.sql

LABEL org.opencontainers.image.source="https://github.com/mailwoman/pg_mailwoman" \
      org.opencontainers.image.licenses="AGPL-3.0-only OR LicenseRef-Commercial" \
      org.opencontainers.image.description="PostGIS with pg_mailwoman global postal-address parsing extension"
