-- [INPUT]: Cloudflare D1 SQLite database `zap-health-db`
-- [OUTPUT]: defines anonymized channel health aggregation table `channel_health`
-- [POS]: schema definition for `services/health-telemetry`
-- [PROTOCOL]: Update this header on change, then check ../../GEMINI.md

CREATE TABLE IF NOT EXISTS channel_health (
  url_sha256 TEXT PRIMARY KEY,
  alive_votes INTEGER NOT NULL DEFAULT 0,
  dead_votes INTEGER NOT NULL DEFAULT 0,
  latency_sum REAL NOT NULL DEFAULT 0.0,
  latency_count INTEGER NOT NULL DEFAULT 0,
  region_votes TEXT NOT NULL DEFAULT '{}',
  last_updated INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_channel_health_updated
  ON channel_health(last_updated DESC);
