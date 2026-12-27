#!/bin/sh
# A builder sandbox (decision 0041). One Fargate task per session, no task
# role, no route out except the egress proxy (HTTPS_PROXY). Modes:
#   start  (default) clone the session's branch, start PostgreSQL with an
#          empty database, build and start the backend, then the frontend's
#          development server, then the coding agent (apps/agent-runner),
#          and keep them running.
#   probe  the deploy's network check (probe.sh).
# Settings come from the worker (RunTask overrides): SESSION_ID, REPOSITORY,
# BRANCH, MODEL_TOKEN (the session's model-proxy credential, decision 0045),
# WEB_KIND; and from the task definition: PREVIEW_ORIGIN, HTTPS_PROXY,
# MODEL_PROXY_URL. GitHub tokens (this one repository's contents, under an
# hour) come from the model proxy, never from the environment.
set -eu

case "${1:-start}" in
  probe) exec /opt/shipsure/bin/probe.sh ;;
  start) ;;
  *) echo "usage: start | probe" >&2; exit 64 ;;
esac

: "${SESSION_ID:?}" "${REPOSITORY:?}" "${BRANCH:?}" "${MODEL_TOKEN:?}" "${WEB_KIND:?}" "${PREVIEW_ORIGIN:?}" "${MODEL_PROXY_URL:?}"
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

# 2. Clone the session's branch through the egress proxy. The GitHub token
#    comes from the model proxy (decision 0045 §3); the credentials travel
#    in headers read from standard input and from git's environment
#    configuration: never in a URL, a command line or a file.
git_token() {
  printf 'Authorization: Bearer %s\n' "$MODEL_TOKEN" \
    | curl -fsS --max-time 30 -X POST -H @- "${MODEL_PROXY_URL%/}/v1/session/git-token" \
    | node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>process.stdout.write(JSON.parse(s).token))'
}
work="$HOME/app"
token="$(git_token)" || fail "git token refused"
auth="$(printf 'x-access-token:%s' "$token" | base64 | tr -d '\n')"
GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=http.extraHeader GIT_CONFIG_VALUE_0="AUTHORIZATION: basic $auth" \
  git clone --quiet --depth 50 --branch "$BRANCH" "https://github.com/${REPOSITORY}.git" "$work" \
  || fail "clone failed"
unset auth token
log "repository cloned"

# 3. The backend, from the prebuilt dependency cache (offline first).
cd "$work/backend"
# The JSON messages say which crates were compiled rather than taken from
# the cache: the log line counts them and names the first few, so a cache
# that stopped matching shows (it should be only `app`).
cached="$(ls "$CARGO_TARGET_DIR/debug/deps" 2> /dev/null | grep -c '^libproc_macro2-.*\.rlib$' || true)"
online=false
cargo build --offline -v --message-format=json > "$HOME/build.json" 2> "$HOME/build.log" \
  || { online=true; cargo build -v --message-format=json > "$HOME/build.json" 2>> "$HOME/build.log"; } \
  || { tail -n 40 "$HOME/build.log" >&2; fail "backend build failed"; }
compiled="$(grep '"reason":"compiler-artifact"' "$HOME/build.json" | grep -c '"fresh":false' || true)"
names="$(grep '"reason":"compiler-artifact"' "$HOME/build.json" | grep '"fresh":false' \
  | sed -n 's/.*"target":{[^}]*"name":"\([A-Za-z0-9_-]*\)".*/\1/p' | head -n 8 | tr '\n' ' ' | sed 's/ $//')"
# Why: cargo prints a `Dirty` line when a cached crate changed; when its
# hash changed (other settings or versions), it compiles a new copy without
# one. `cache_hashes` is how many cached proc_macro2 builds the image holds
# (1 expected), `online` whether the offline build failed, and `new_hash` the
# hash of the proc_macro2 build cargo wanted, to compare with the image's.
why="$(grep -m 2 -E '^ *Dirty ' "$HOME/build.log" | cut -c1-300 | tr -d '"\\' | tr '\n' ' ' || true)"
new_hash="$(grep '"reason":"compiler-artifact"' "$HOME/build.json" | grep -o 'libproc_macro2-[0-9a-f]*\.rlib' | head -n 1 || true)"
printf '{"level":"INFO","message":"backend built","session_id":"%s","seconds":%s,"compiled":%s,"compiled_crates":"%s","cache_miss":"%s","cache_hashes":%s,"online":%s,"new_hash":"%s"}\n' \
  "$SESSION_ID" "$(( $(date +%s) - started ))" "${compiled:-0}" "$names" "$why" "${cached:-0}" "$online" "$new_hash"
at="@"
start_backend() {
  # The app's own processes never see the platform's credential.
  env -u MODEL_TOKEN DATABASE_URL="postgres://sandbox@127.0.0.1:5432/app" APP_ORIGIN="$PREVIEW_ORIGIN" PORT=8080 \
    EMAIL_FROM="app${at}preview.invalid" PLATFORM_LOCAL_DIR="$HOME/platform" \
    "$CARGO_TARGET_DIR/debug/app" &
  backend=$!
}
start_backend
built="$(git -C "$work" rev-parse HEAD)"

# A checkpoint or an undo that changes the backend: rebuild it and restart
# it, so the preview shows the server's new code too (the frontend's
# development server reloads by itself). A failed build keeps the running
# backend and is logged; the next commit tries again.
refresh_backend() {
  local head
  head="$(git -C "$work" rev-parse HEAD 2> /dev/null)" || return 0
  [ "$head" != "$built" ] || return 0
  if git -C "$work" diff --quiet "$built" "$head" -- backend; then
    built="$head"
    return 0
  fi
  built="$head"
  if (cd "$work/backend" && cargo build --offline --quiet 2> "$HOME/build.log"); then
    kill "$backend" 2> /dev/null || true
    wait "$backend" 2> /dev/null || true
    start_backend
    log "backend rebuilt"
  else
    log "backend rebuild failed; the previous backend keeps running" WARN
  fi
}

# 4. The frontend's development server on the preview port.
cd "$work/frontend"
pnpm install --offline --frozen-lockfile --reporter=silent || pnpm install --frozen-lockfile --reporter=silent \
  || fail "frontend install failed"
export BACKEND_URL="http://127.0.0.1:8080" NEXT_TELEMETRY_DISABLED=1
if [ "$WEB_KIND" = server ]; then
  port=3000
  env -u MODEL_TOKEN PREVIEW_DEV_HOST="${PREVIEW_ORIGIN#https://}" pnpm dev --hostname 0.0.0.0 &
else
  port=5173
  env -u MODEL_TOKEN __VITE_ADDITIONAL_SERVER_ALLOWED_HOSTS="${PREVIEW_ORIGIN#https://}" pnpm dev --host 0.0.0.0 &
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

# 5. The coding agent (decision 0044). It owns git in the working copy:
#    it commits and pushes checkpoints and brings in commits added outside
#    the sandbox, such as an undo (decision 0043); the frontend's
#    development server reloads changed files by itself, and the backend is
#    rebuilt after each commit that changes it (refresh_backend). Its rules
#    and protected paths come from this image, not from the repository.
runner() {
  # NODE_USE_ENV_PROXY: Node's built-in fetch uses HTTPS_PROXY only with
  # it, and the egress proxy is the sandbox's only way out.
  NODE_USE_ENV_PROXY=1 WORK_DIR="$work" TEMPLATE_DIR=/opt/shipsure/templates/backend-rust-actix \
    DATABASE_URL="postgres://sandbox@127.0.0.1:5432/app" \
    node /opt/shipsure/agent-runner/dist/main.js &
  agent=$!
}
runner
restarts=0

# Keep running while all run; the worker stops the task when the session
# ends or idles. The agent exits by itself when the session has ended.
while kill -0 "$backend" 2> /dev/null && kill -0 "$frontend" 2> /dev/null; do
  sleep 5
  refresh_backend
  if ! kill -0 "$agent" 2> /dev/null; then
    if wait "$agent"; then
      log "session ended"
      exit 0
    fi
    restarts=$((restarts + 1))
    [ "$restarts" -le 5 ] || fail "the agent keeps stopping"
    log "the agent stopped; restarting" WARN
    runner
  fi
done
fail "backend or frontend stopped"
