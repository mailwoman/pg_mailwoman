-- SPDX-FileCopyrightText: Teffen Ellis and Mailwoman contributors
-- SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Commercial
--
-- Optional version-pinned IMMUTABLE wrapper for expression indexes and generated columns.
--
-- Why `mw_parse_address` is STABLE PARALLEL SAFE by default:
--   Mailwoman's neural weights change across releases. Marking the built-in function IMMUTABLE
--   would allow PostgreSQL expression indexes and STORED generated columns to silently diverge
--   from live query results after a model upgrade.
--
-- When you specifically want an expression index over parsed JSONB components:
--   1. Pin the wrapper name to the exact model version you deployed (for example `12.6.0`).
--   2. Create your expression index against that version-pinned wrapper.
--   3. Whenever you upgrade `model.mwn1`, create a new wrapper for the new version (or replace
--      the function and immediately run `REINDEX INDEX CONCURRENTLY ...` on every dependent index).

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

COMMENT ON FUNCTION mw_parse_address_v12_6_0(text, text) IS
    'Version-pinned IMMUTABLE wrapper around mw_parse_address() for expression indexes. Requires REINDEX on model upgrades.';

-- Example usage:
--
-- CREATE TABLE customer_addresses (
--     id bigserial PRIMARY KEY,
--     raw_address text NOT NULL
-- );
--
-- CREATE INDEX customer_addresses_postcode_idx
--     ON customer_addresses (
--         (mw_parse_address_v12_6_0(raw_address)->'components'->>'postcode')
--     );
--
-- After upgrading Mailwoman weights from 12.6.0 to a newer version:
--   REINDEX INDEX CONCURRENTLY customer_addresses_postcode_idx;
