#!/usr/bin/env node
// SPDX-FileCopyrightText: Teffen Ellis and Mailwoman contributors
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Commercial

/**
 * Zero-dependency PostGIS enrichment worker for `mailwoman_geocode_queue`.
 *
 * Polls pending rows with `FOR UPDATE SKIP LOCKED`, resolves each address through
 * `mailwoman serve` (`POST /geocode`), and persists permanent WGS84
 * `ST_SetSRID(ST_MakePoint(lon, lat), 4326)` geometries plus structured `jsonb`
 * components back into PostgreSQL.
 *
 * Requirements:
 *   - Node.js 24+ (uses built-in `fetch` and `node:util` `parseArgs`)
 *   - `psql` on `PATH` (or `--psql /path/to/psql`), configured via `--database-url`,
 *     `DATABASE_URL`, or standard libpq `PG*` environment variables.
 */

import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { parseArgs } from "node:util";

const execFileAsync = promisify(execFile);

const { values: opts } = parseArgs({
	options: {
		"database-url": { type: "string" },
		"mailwoman-url": { type: "string" },
		"batch-size": { type: "string", default: "25" },
		"poll-interval-ms": { type: "string", default: "1000" },
		psql: { type: "string", default: "psql" },
		once: { type: "boolean", default: false },
		help: { type: "boolean", short: "h", default: false },
	},
	strict: true,
});

if (opts.help) {
	console.log(`Usage: node companion/worker.mjs [options]

Options:
  --database-url <url>      PostgreSQL connection string (default: $DATABASE_URL or libpq PG* env)
  --mailwoman-url <url>     Base URL of mailwoman serve (default: $MAILWOMAN_URL or http://127.0.0.1:9895)
  --batch-size <n>          Maximum rows claimed per poll (default: 25)
  --poll-interval-ms <ms>   Sleep duration between empty polls (default: 1000)
  --psql <path>             Path to psql binary (default: psql)
  --once                    Drain currently pending rows and exit
  -h, --help                Show this help text`);
	process.exit(0);
}

const databaseUrl = opts["database-url"] ?? process.env.DATABASE_URL ?? "";
const mailwomanUrl = (
	opts["mailwoman-url"] ??
	process.env.MAILWOMAN_URL ??
	"http://127.0.0.1:9895"
).replace(/\/+$/, "");
const batchSize = Number.parseInt(opts["batch-size"], 10);
const pollIntervalMs = Number.parseInt(opts["poll-interval-ms"], 10);
const psqlBin = opts.psql;
const runOnce = opts.once;

if (!Number.isInteger(batchSize) || batchSize < 1 || batchSize > 10_000) {
	throw new Error(`invalid --batch-size: ${opts["batch-size"]}`);
}
if (!Number.isInteger(pollIntervalMs) || pollIntervalMs < 50) {
	throw new Error(`invalid --poll-interval-ms: ${opts["poll-interval-ms"]}`);
}

let stopping = false;
for (const sig of ["SIGINT", "SIGTERM"]) {
	process.on(sig, () => {
		stopping = true;
	});
}

async function runPsql(sql) {
	const args = ["--no-psqlrc", "-v", "ON_ERROR_STOP=1", "-Atq"];
	if (databaseUrl.length > 0) {
		args.push(databaseUrl);
	}
	args.push("-c", sql);
	const { stdout } = await execFileAsync(psqlBin, args, {
		maxBuffer: 32 * 1024 * 1024,
		env: process.env,
	});
	return stdout;
}

async function claimBatch(limit) {
	const sql = `
WITH claimed AS (
    SELECT id
    FROM mailwoman_geocode_queue
    WHERE status = 'pending'
    ORDER BY id
    FOR UPDATE SKIP LOCKED
    LIMIT ${limit}
)
UPDATE mailwoman_geocode_queue AS q
SET status = 'processing', error = NULL
FROM claimed
WHERE q.id = claimed.id
RETURNING json_build_object(
    'id', q.id,
    'raw_address', q.raw_address,
    'country_hint', q.country_hint
)::text;
`;
	const stdout = await runPsql(sql);
	const lines = stdout
		.split(/\r?\n/)
		.map((line) => line.trim())
		.filter((line) => line.length > 0 && line.startsWith("{"));
	return lines.map((line) => JSON.parse(line));
}

function toBase64Json(obj) {
	return Buffer.from(JSON.stringify(obj), "utf8").toString("base64");
}

async function markDone({ id, lat, lon, resolutionTier, parsedComponents }) {
	const payloadB64 = toBase64Json({
		id,
		lat,
		lon,
		resolution_tier: resolutionTier ?? null,
		parsed_components: parsedComponents ?? null,
	});
	const sql = `
WITH payload AS (
    SELECT convert_from(decode('${payloadB64}', 'base64'), 'UTF8')::jsonb AS j
)
UPDATE mailwoman_geocode_queue AS q
SET
    status = 'done',
    parsed_components = COALESCE(payload.j->'parsed_components', q.parsed_components),
    geom = ST_SetSRID(
        ST_MakePoint(
            (payload.j->>'lon')::double precision,
            (payload.j->>'lat')::double precision
        ),
        4326
    ),
    resolution_tier = payload.j->>'resolution_tier',
    error = NULL
FROM payload
WHERE q.id = (payload.j->>'id')::bigint;
`;
	await runPsql(sql);
}

async function markFailed({ id, errorMessage }) {
	const payloadB64 = toBase64Json({
		id,
		error: String(errorMessage).slice(0, 2000),
	});
	const sql = `
WITH payload AS (
    SELECT convert_from(decode('${payloadB64}', 'base64'), 'UTF8')::jsonb AS j
)
UPDATE mailwoman_geocode_queue AS q
SET
    status = 'failed',
    error = payload.j->>'error'
FROM payload
WHERE q.id = (payload.j->>'id')::bigint;
`;
	await runPsql(sql);
}

let geocodePath = "/geocode";

async function geocodeAddress(rawAddress) {
	const requestInit = {
		method: "POST",
		headers: {
			"content-type": "application/json",
			accept: "application/json",
		},
		body: JSON.stringify({
			address: rawAddress,
			include_tree: true,
		}),
	};

	let response = await fetch(`${mailwomanUrl}${geocodePath}`, requestInit);
	// Fall back once to legacy /v1/geocode for Mailwoman v12.x servers.
	if (response.status === 404 && geocodePath === "/geocode") {
		const legacyResponse = await fetch(`${mailwomanUrl}/v1/geocode`, requestInit);
		if (legacyResponse.status !== 404) {
			geocodePath = "/v1/geocode";
			response = legacyResponse;
		}
	}

	if (!response.ok) {
		const bodyText = await response.text().catch(() => "");
		throw new Error(`HTTP ${response.status}: ${bodyText.slice(0, 400)}`);
	}

	const data = await response.json();
	const lat = data.lat;
	const lon = data.lon;
	if (
		typeof lat !== "number" ||
		!Number.isFinite(lat) ||
		typeof lon !== "number" ||
		!Number.isFinite(lon)
	) {
		throw new Error(
			`unresolved address (resolution_tier=${data.resolution_tier ?? "null"})`,
		);
	}

	const parsedComponents = {
		house_number: data.house_number ?? null,
		street: data.street ?? null,
		unit: data.unit ?? null,
		venue: data.venue ?? null,
		dependent_locality: data.dependent_locality ?? null,
		locality: data.locality ?? null,
		region: data.region ?? null,
		postcode: data.postcode ?? null,
		country_code: data.countryCode ?? null,
		...(data.tree != null ? { tree: data.tree } : {}),
	};

	return {
		lat,
		lon,
		resolutionTier:
			typeof data.resolution_tier === "string" ? data.resolution_tier : null,
		parsedComponents,
	};
}

async function processRow(row) {
	try {
		const result = await geocodeAddress(row.raw_address);
		await markDone({ id: row.id, ...result });
		return { ok: true, id: row.id };
	} catch (err) {
		const message = err instanceof Error ? err.message : String(err);
		await markFailed({ id: row.id, errorMessage: message });
		return { ok: false, id: row.id, error: message };
	}
}

function sleep(ms) {
	return new Promise((resolve) => setTimeout(resolve, ms));
}

async function main() {
	let processed = 0;
	let failed = 0;

	while (!stopping) {
		const rows = await claimBatch(batchSize);
		if (rows.length === 0) {
			if (runOnce) {
				break;
			}
			await sleep(pollIntervalMs);
			continue;
		}

		for (const row of rows) {
			const outcome = await processRow(row);
			if (outcome.ok) {
				processed += 1;
			} else {
				failed += 1;
				console.error(
					`[pg_mailwoman worker] row ${outcome.id} failed: ${outcome.error}`,
				);
			}
		}

		if (runOnce && rows.length < batchSize) {
			break;
		}
	}

	console.log(
		`[pg_mailwoman worker] finished: processed=${processed} failed=${failed}`,
	);
}

main().catch((err) => {
	console.error("[pg_mailwoman worker] fatal error:", err);
	process.exit(1);
});
