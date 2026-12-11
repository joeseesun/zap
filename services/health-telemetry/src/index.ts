/**
 * [INPUT]: depends on Cloudflare Workers runtime, D1 (`DB`), and KV (`HEALTH_KV`).
 * [OUTPUT]: exports `GET /health`, `POST /v1/health`, `GET /v1/health/snapshot`, and `POST /v1/health/query` for privacy-safe crowdsourced IPTV/Radio stream health aggregation.
 * [POS]: sole edge entrypoint for `services/health-telemetry`. Zero PII/IP/raw-URL storage.
 * [PROTOCOL]: Update this header on change, then check ../../../GEMINI.md
 */

export interface Env {
  DB: D1Database;
  HEALTH_KV: KVNamespace;
}

interface ProbeItem {
  url_sha256: string;
  alive: boolean;
  latency_ms: number;
}

interface ReportPayload {
  probes: ProbeItem[];
  region?: string;
  app_ver?: string;
}

interface SnapshotEntry {
  score: number;
  aliveRate: number;
  avgLatencyMs: number;
  votes: number;
  status: 'fast' | 'slow' | 'dead';
  updatedAt: number;
}

interface HealthRow {
  url_sha256: string;
  alive_votes: number;
  dead_votes: number;
  latency_sum: number;
  latency_count: number;
  last_updated: number;
}

const HEX64_RE = /^[0-9a-f]{64}$/;
const REGION_RE = /^[A-Z]{2}$/;
const MAX_BATCH = 200;
const SNAPSHOT_KEY = 'snapshot:v1';
const SNAPSHOT_TTL_SECS = 600;
const RATE_WINDOW_SECS = 300;
const RATE_MAX_REQ = 6;
const FAST_MS = 1800;

const CORS_HEADERS: Record<string, string> = {
  'Access-Control-Allow-Origin': '*',
  'Access-Control-Allow-Methods': 'GET, POST, OPTIONS',
  'Access-Control-Allow-Headers': 'Content-Type, X-Zap-Version',
};

function jsonResponse(body: unknown, status = 200, extraHeaders: Record<string, string> = {}): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: {
      'Content-Type': 'application/json; charset=utf-8',
      ...CORS_HEADERS,
      ...extraHeaders,
    },
  });
}

async function sha256Hex(input: string): Promise<string> {
  const data = new TextEncoder().encode(input);
  const digest = await crypto.subtle.digest('SHA-256', data);
  return Array.from(new Uint8Array(digest))
    .map((b) => b.toString(16).padStart(2, '0'))
    .join('');
}

function computeEntry(row: HealthRow): SnapshotEntry {
  const alive = Math.max(0, Number(row.alive_votes) || 0);
  const dead = Math.max(0, Number(row.dead_votes) || 0);
  const votes = alive + dead;
  const aliveRate = votes > 0 ? alive / votes : 0;
  const confidence = 1 - Math.exp(-votes / 12);
  const score = Number(((alive / (votes + 1)) * confidence).toFixed(4));
  const avgLatencyMs =
    row.latency_count > 0 ? Math.round(row.latency_sum / row.latency_count) : 0;
  const status: 'fast' | 'slow' | 'dead' =
    aliveRate < 0.35
      ? 'dead'
      : avgLatencyMs > 0 && avgLatencyMs < FAST_MS
        ? 'fast'
        : 'slow';
  return {
    score,
    aliveRate: Number(aliveRate.toFixed(3)),
    avgLatencyMs,
    votes,
    status,
    updatedAt: Number(row.last_updated) || 0,
  };
}

async function checkRateLimit(request: Request, env: Env): Promise<boolean> {
  const ip = request.headers.get('CF-Connecting-IP') || 'unknown';
  const bucket = Math.floor(Date.now() / 1000 / RATE_WINDOW_SECS);
  const key = `rl:${bucket}:${await sha256Hex(ip)}`;
  const raw = await env.HEALTH_KV.get(key);
  const count = raw ? Number(raw) : 0;
  if (count >= RATE_MAX_REQ) {
    return false;
  }
  await env.HEALTH_KV.put(key, String(count + 1), {
    expirationTtl: RATE_WINDOW_SECS + 30,
  });
  return true;
}

async function rebuildSnapshot(env: Env): Promise<{ updatedAt: number; entries: Record<string, SnapshotEntry> }> {
  const nowSec = Math.floor(Date.now() / 1000);
  const cutoff = nowSec - 14 * 86400;
  const { results } = await env.DB.prepare(
    `SELECT url_sha256, alive_votes, dead_votes, latency_sum, latency_count, last_updated
     FROM channel_health
     WHERE last_updated >= ?1
     ORDER BY (alive_votes + dead_votes) DESC, last_updated DESC
     LIMIT 5000`
  )
    .bind(cutoff)
    .all<HealthRow>();

  const entries: Record<string, SnapshotEntry> = {};
  for (const row of results ?? []) {
    if (HEX64_RE.test(row.url_sha256)) {
      entries[row.url_sha256] = computeEntry(row);
    }
  }
  const snapshot = { updatedAt: nowSec, entries };
  await env.HEALTH_KV.put(SNAPSHOT_KEY, JSON.stringify(snapshot), {
    expirationTtl: SNAPSHOT_TTL_SECS,
  });
  return snapshot;
}

async function handleReport(request: Request, env: Env): Promise<Response> {
  const allowed = await checkRateLimit(request, env);
  if (!allowed) {
    return jsonResponse({ ok: false, error: 'rate_limited' }, 429);
  }

  let payload: ReportPayload;
  try {
    payload = (await request.json()) as ReportPayload;
  } catch {
    return jsonResponse({ ok: false, error: 'invalid_json' }, 400);
  }

  if (!Array.isArray(payload.probes) || payload.probes.length === 0) {
    return jsonResponse({ ok: false, error: 'empty_probes' }, 400);
  }

  const rawRegion = (payload.region || request.cf?.country || 'ZZ').toString().toUpperCase();
  const region = REGION_RE.test(rawRegion) ? rawRegion : 'ZZ';
  const nowSec = Math.floor(Date.now() / 1000);

  const valid: ProbeItem[] = [];
  const seen = new Set<string>();
  for (const p of payload.probes.slice(0, MAX_BATCH)) {
    if (!p || typeof p.url_sha256 !== 'string' || typeof p.alive !== 'boolean') {
      continue;
    }
    const hash = p.url_sha256.trim().toLowerCase();
    if (!HEX64_RE.test(hash) || seen.has(hash)) {
      continue;
    }
    const lat = Number(p.latency_ms);
    if (!Number.isFinite(lat) || lat < 0 || lat > 20_000) {
      continue;
    }
    if (p.alive && (lat < 1 || lat > 15_000)) {
      continue;
    }
    seen.add(hash);
    valid.push({ url_sha256: hash, alive: p.alive, latency_ms: Math.round(lat) });
  }

  if (valid.length === 0) {
    return jsonResponse({ ok: false, error: 'no_valid_probes' }, 400);
  }

  const stmt = env.DB.prepare(
    `INSERT INTO channel_health (url_sha256, alive_votes, dead_votes, latency_sum, latency_count, region_votes, last_updated)
     VALUES (?1, ?2, ?3, ?4, ?5, json_object(?6, 1), ?7)
     ON CONFLICT(url_sha256) DO UPDATE SET
       alive_votes = alive_votes + excluded.alive_votes,
       dead_votes = dead_votes + excluded.dead_votes,
       latency_sum = latency_sum + excluded.latency_sum,
       latency_count = latency_count + excluded.latency_count,
       last_updated = excluded.last_updated`
  );

  const batch = valid.map((p) =>
    stmt.bind(
      p.url_sha256,
      p.alive ? 1 : 0,
      p.alive ? 0 : 1,
      p.alive ? p.latency_ms : 0,
      p.alive ? 1 : 0,
      region,
      nowSec
    )
  );

  await env.DB.batch(batch);
  await env.HEALTH_KV.delete(SNAPSHOT_KEY);

  return jsonResponse({ ok: true, accepted: valid.length, region });
}

async function handleSnapshot(env: Env): Promise<Response> {
  const cached = await env.HEALTH_KV.get(SNAPSHOT_KEY);
  if (cached) {
    return new Response(cached, {
      status: 200,
      headers: {
        'Content-Type': 'application/json; charset=utf-8',
        'Cache-Control': 'public, max-age=300',
        ...CORS_HEADERS,
      },
    });
  }
  const fresh = await rebuildSnapshot(env);
  return jsonResponse(fresh, 200, { 'Cache-Control': 'public, max-age=300' });
}

async function handleQuery(request: Request, env: Env): Promise<Response> {
  let body: { hashes?: unknown };
  try {
    body = (await request.json()) as { hashes?: unknown };
  } catch {
    return jsonResponse({ ok: false, error: 'invalid_json' }, 400);
  }
  if (!Array.isArray(body.hashes)) {
    return jsonResponse({ ok: false, error: 'invalid_hashes' }, 400);
  }
  const hashes = body.hashes
    .filter((h): h is string => typeof h === 'string' && HEX64_RE.test(h))
    .slice(0, 200);
  if (hashes.length === 0) {
    return jsonResponse({ entries: {} });
  }
  const placeholders = hashes.map((_, i) => `?${i + 1}`).join(',');
  const { results } = await env.DB.prepare(
    `SELECT url_sha256, alive_votes, dead_votes, latency_sum, latency_count, last_updated
     FROM channel_health
     WHERE url_sha256 IN (${placeholders})`
  )
    .bind(...hashes)
    .all<HealthRow>();

  const entries: Record<string, SnapshotEntry> = {};
  for (const row of results ?? []) {
    entries[row.url_sha256] = computeEntry(row);
  }
  return jsonResponse({ entries });
}

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    if (request.method === 'OPTIONS') {
      return new Response(null, { status: 204, headers: CORS_HEADERS });
    }
    const url = new URL(request.url);
    if (request.method === 'GET' && url.pathname === '/health') {
      return jsonResponse({ ok: true, service: 'zap-health-telemetry', version: '1.0.0' });
    }
    if (request.method === 'POST' && url.pathname === '/v1/health') {
      return handleReport(request, env);
    }
    if (request.method === 'GET' && url.pathname === '/v1/health/snapshot') {
      return handleSnapshot(env);
    }
    if (request.method === 'POST' && url.pathname === '/v1/health/query') {
      return handleQuery(request, env);
    }
    return jsonResponse({ ok: false, error: 'not_found' }, 404);
  },
};
