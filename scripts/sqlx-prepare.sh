#!/usr/bin/env bash
# Regenerate the SQLx offline query cache (crates/db/.sqlx) against a
# throwaway PostgreSQL with all migrations applied. Commit the result.
# Needs Docker (Colima locally).
set -euo pipefail
cd "$(dirname "$0")/.."
cid=$(docker run -d --rm -e POSTGRES_PASSWORD=postgres -p 127.0.0.1::5432 postgres:18-alpine)
trap 'docker rm -f "$cid" >/dev/null' EXIT
port=$(docker port "$cid" 5432/tcp | head -1 | sed 's/.*://')
until docker exec "$cid" pg_isready -h 127.0.0.1 -U postgres >/dev/null 2>&1; do sleep 0.5; done
export DATABASE_URL="postgres://postgres:postgres@127.0.0.1:${port}/postgres" SQLX_OFFLINE=false
sqlx migrate run --source crates/db/migrations
(cd crates/db && cargo sqlx prepare -- --lib)
echo "query cache updated: crates/db/.sqlx"
