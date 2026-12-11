# health-telemetry/
> L2 | Parent: ../../GEMINI.md
Member list
wrangler.jsonc: Cloudflare Worker config binding D1 `zap-health-db` and KV `HEALTH_KV`
schema.sql: D1 `channel_health` table storing SHA-256 hashed stream URLs and aggregate votes
src/index.ts: Edge API serving `/health`, `/v1/health` batch ingestion, `/v1/health/snapshot`, and `/v1/health/query`
[PROTOCOL]: Update this header on change, then check GEMINI.md
