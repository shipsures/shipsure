#!/bin/sh
# A builder sandbox (decision 0041). One Fargate task per session, no task
# role, no route out except the egress proxy (HTTPS_PROXY). Modes:
#   start  (default) clone the session's branch, start PostgreSQL with an
#          empty database, build and start the backend, then the frontend's
#          development server, keep them running and pick up new commits on
#          the branch.
#   probe  the deploy's network check (probe.sh).
# Settings come from the worker (RunTask overrides): SESSION_ID, REPOSITORY,
# BRANCH, GIT_TOKEN (contents of this one repository, under an hour),
# WEB_KIND; and from the task definition: PREVIEW_ORIGIN, HTTPS_PROXY.
set -eu

case "${1:-start}" in
  probe) exec /opt/shipsure/bin/probe.sh ;;
  start) ;;
  *) echo "usage: start | probe" >&2; exit 64 ;;
esac

: "${SESSION_ID:?}" "${REPOSITORY:?}" "${BRANCH:?}" "${GIT_TOKEN:?}" "${WEB_KIND:?}" "${PREVIEW_ORIGIN:?}"
started="$(date +%s)"
log() { # one JSON line per step, with the seconds since start
  printf '{"level":"%s","message":"%s","session_id":"%s","seconds":%s}\n' \
    "${2:-INFO}" "$1" "$SESSION_ID" "$(( $(date +%s) - started ))"
}
fail() { log "$1" ERROR; exit 1; }

# No sandbox outlives the platform's limit, even if the worker misses it
# (4 hours plus a margin; the worker stops sandboxes at 4 hours).
max="${SANDBOX_MAX_SECONDS:-15000}"
( sleep "$max"; log "time limit reached"; kill -TERM $$ ) &

# 1. PostgreSQL with an empty database: seed data only, never production
#    data (TM-042). Listens on loopback; the security group admits only the
#    preview port anyway.
export PGDATA="$HOME/pg"
initdb --auth=trust --username=sandbox --no-instructions > /dev/null || fail "database init failed"
pg_ctl --wait --log="$HOME/pg.log" -o "-c listen_addresses=127.0.0.1 -k /tmp" start > /dev/null || fail "database start failed"
createdb --host=127.0.0.1 --username=sandbox app || fail "database create failed"
log "database ready"

# 2. Clone the session's branch through the proxy. The token travels in a
#    header from git's environment configuration: never in a URL, a command
#    line or a file.
work="$HOME/app"
auth="$(printf 'x-access-token:%s' "$GIT_TOKEN" | base64 | tr -d '\n')"
GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=http.extraHeader GIT_CONFIG_VALUE_0="AUTHORIZATION: basic $auth" \
  git clone --quiet --depth 50 --branch "$BRANCH" "https://github.com/${REPOSITORY}.git" "$work" \
  || fail "clone failed"
unset auth
log "repository cloned"

# 3. The backend, from the prebuilt dependency cache (offline first).
cd "$work/backend"
cargo build --offline --quiet 2> "$HOME/build.log" || cargo build --quiet 2>> "$HOME/build.log" \
  || { tail -n 40 "$HOME/build.log" >&2; fail "backend build failed"; }
log "backend built"
at="@"
DATABASE_URL="postgres://sandbox@127.0.0.1:5432/app" APP_ORIGIN="$PREVIEW_ORIGIN" PORT=8080 \
  EMAIL_FROM="app${at}preview.invalid" PLATFORM_LOCAL_DIR="$HOME/platform" \
  "$CARGO_TARGET_DIR/debug/app" &
backend=$!

# 4. The frontend's development server on the preview port.
cd "$work/frontend"
pnpm install --offline --frozen-lockfile --reporter=silent || pnpm install --frozen-lockfile --reporter=silent \
  || fail "frontend install failed"
export BACKEND_URL="http://127.0.0.1:8080" NEXT_TELEMETRY_DISABLED=1
if [ "$WEB_KIND" = server ]; then
  port=3000
  pnpm dev --hostname 0.0.0.0 &
else
  port=5173
  __VITE_ADDITIONAL_SERVER_ALLOWED_HOSTS="${PREVIEW_ORIGIN#https://}" pnpm dev --host 0.0.0.0 &
fi
frontend=$!

for _ in $(seq 1 300); do
  if curl -fs -o /dev/null --noproxy '*' "http://127.0.0.1:${port}/"; then
    log "preview ready"
    break
  fi
  kill -0 "$frontend" 2> /dev/null || fail "frontend stopped"
  sleep 1
done

# Pick up commits added to the branch outside the sandbox, such as an undo
# (decision 0043). Fast-forward only, so nothing here is ever overwritten;
# the development servers reload changed files by themselves. The token
# lasts under an hour: after that a fetch fails, which is logged once.
fetch() {
  auth="$(printf 'x-access-token:%s' "$GIT_TOKEN" | base64 | tr -d '\n')"
  GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=http.extraHeader GIT_CONFIG_VALUE_0="AUTHORIZATION: basic $auth" \
    git -C "$work" fetch --quiet origin "$BRANCH" 2> /dev/null
}
fetching=yes

# Keep running while both run; the worker stops the task when the session
# ends or idles.
while kill -0 "$backend" 2> /dev/null && kill -0 "$frontend" 2> /dev/null; do
  sleep 5
  if fetch; then
    before="$(git -C "$work" rev-parse HEAD)"
    if git -C "$work" merge --ff-only --quiet FETCH_HEAD 2> /dev/null \
      && [ "$(git -C "$work" rev-parse HEAD)" != "$before" ]; then
      log "checkpoint applied"
    fi
  elif [ "$fetching" = yes ]; then
    log "fetching the branch failed; later checkpoints need a new session" WARN
    fetching=no
  fi
done
fail "backend or frontend stopped"
