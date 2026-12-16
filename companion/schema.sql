-- SPDX-FileCopyrightText: Teffen Ellis and Mailwoman contributors
-- SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Commercial
--
-- PostGIS asynchronous geocoding companion schema for Mailwoman.
--
-- Provides a global complement to `postgis_tiger_geocoder`: rows are queued in PostgreSQL,
-- claimed concurrently with `FOR UPDATE SKIP LOCKED` by `companion/worker.mjs`, resolved
-- against `mailwoman serve` (`POST /v1/geocode`), and written back as permanent WGS84
-- `geometry(Point, 4326)` points plus structured `jsonb` components.

CREATE EXTENSION IF NOT EXISTS postgis;

CREATE TABLE IF NOT EXISTS mailwoman_geocode_queue (
    id bigserial PRIMARY KEY,
    raw_address text NOT NULL,
    country_hint text,
    status text NOT NULL DEFAULT 'pending'
        CHECK (status IN ('pending', 'processing', 'done', 'failed')),
    parsed_components jsonb,
    geom geometry(Point, 4326),
    resolution_tier text,
    updated_at timestamptz NOT NULL DEFAULT now(),
    error text
);

CREATE INDEX IF NOT EXISTS mailwoman_geocode_queue_pending_idx
    ON mailwoman_geocode_queue (id)
    WHERE status = 'pending';

CREATE INDEX IF NOT EXISTS mailwoman_geocode_queue_geom_gix
    ON mailwoman_geocode_queue
    USING GIST (geom)
    WHERE geom IS NOT NULL;

CREATE OR REPLACE FUNCTION mw_geocode_queue_touch_updated_at()
RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
    NEW.updated_at := now();
    RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS mailwoman_geocode_queue_touch_updated_at
    ON mailwoman_geocode_queue;

CREATE TRIGGER mailwoman_geocode_queue_touch_updated_at
    BEFORE UPDATE ON mailwoman_geocode_queue
    FOR EACH ROW
    EXECUTE FUNCTION mw_geocode_queue_touch_updated_at();

CREATE OR REPLACE FUNCTION mw_geocode_queue_notify()
RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
    PERFORM pg_notify('mailwoman_geocode_queue', NEW.id::text);
    RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS mailwoman_geocode_queue_notify
    ON mailwoman_geocode_queue;

CREATE TRIGGER mailwoman_geocode_queue_notify
    AFTER INSERT ON mailwoman_geocode_queue
    FOR EACH ROW
    WHEN (NEW.status = 'pending')
    EXECUTE FUNCTION mw_geocode_queue_notify();

-- Enqueues an address for asynchronous PostGIS geocoding.
-- When `p_preparse` is true and `pg_mailwoman` is installed with a configured model directory,
-- `parsed_components` is populated immediately via `mw_parse_address()`.
CREATE OR REPLACE FUNCTION mw_enqueue_geocode(
    p_raw_address text,
    p_country_hint text DEFAULT NULL,
    p_preparse boolean DEFAULT false
)
RETURNS bigint
LANGUAGE plpgsql
AS $$
DECLARE
    v_parsed jsonb := NULL;
    v_id bigint;
BEGIN
    IF p_preparse THEN
        v_parsed := mw_parse_address(p_raw_address, COALESCE(p_country_hint, 'en-US'));
    END IF;

    INSERT INTO mailwoman_geocode_queue (raw_address, country_hint, parsed_components)
    VALUES (p_raw_address, p_country_hint, v_parsed)
    RETURNING id INTO v_id;

    RETURN v_id;
END;
$$;
