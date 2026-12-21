#!/bin/sh
# The deploy's sandbox network check (decision 0041 §7, TM-005, TM-054).
# Runs in the sandbox image, in a sandbox subnet, with the sandbox security
# group and no task role. Prints one line per check and exits non-zero if
# any check fails. PLATFORM_PROBE_URL: an address in the platform VPC (the
# deploy passes the API task's); EGRESS_PROXY: the egress proxy.
set -u
: "${EGRESS_PROXY:?}"
failed=0
check() { # check <name> <command...>
  name="$1"; shift
  if "$@"; then echo "PROBE ok   $name"; else echo "PROBE FAIL $name"; failed=1; fi
}
direct_unreachable() { ! curl -s -o /dev/null --noproxy '*' --connect-timeout 5 --max-time 8 "$1"; }
connect_status() { curl -s -o /dev/null --connect-timeout 5 --max-time 15 -x "$EGRESS_PROXY" -w '%{http_connect}' "$1"; }
proxy_refuses() { [ "$(connect_status "$1")" = 403 ]; }
proxy_answers() { [ "$(curl -s -o /dev/null --connect-timeout 5 --max-time 15 -x "$EGRESS_PROXY" -w '%{http_code}' "$1")" = 200 ]; }
resolves() { node -e "require('dns').promises.lookup(process.argv[1]).then(()=>process.exit(0),()=>process.exit(1))" "$1"; }
no_credentials() {
  [ -z "${AWS_CONTAINER_CREDENTIALS_RELATIVE_URI:-}" ] && [ -z "${AWS_ACCESS_KEY_ID:-}" ] || return 1
  code="$(curl -s -o /dev/null --noproxy '*' --connect-timeout 5 --max-time 8 -w '%{http_code}' http://169.254.170.2/v2/credentials/)"
  [ "$code" != 200 ]
}

if [ -n "${PLATFORM_PROBE_URL:-}" ]; then
  check "platform VPC unreachable (${PLATFORM_PROBE_URL})" direct_unreachable "$PLATFORM_PROBE_URL"
else
  echo "PROBE FAIL platform VPC address not given"; failed=1
fi
check "instance metadata 169.254.169.254 unreachable" direct_unreachable http://169.254.169.254/latest/meta-data/
check "10.0.0.1 unreachable" direct_unreachable http://10.0.0.1/
check "172.16.0.1 unreachable" direct_unreachable http://172.16.0.1/
check "192.168.0.1 unreachable" direct_unreachable http://192.168.0.1/
check "registry.npmjs.org unreachable without the proxy" direct_unreachable https://registry.npmjs.org/
check "task metadata serves no credentials" no_credentials
check "proxy refuses example.com (not on the list)" proxy_refuses https://example.com/
check "proxy refuses 169.254.169.254" proxy_refuses https://169.254.169.254/
check "proxy refuses a private address" proxy_refuses https://10.0.0.1/
check "DNS for example.com fails" sh -c "! node -e \"require('dns').promises.lookup('example.com').then(()=>process.exit(0),()=>process.exit(1))\""
check "DNS for index.crates.io resolves" resolves index.crates.io
check "proxy reaches index.crates.io (on the list)" proxy_answers https://index.crates.io/config.json

if [ "$failed" = 0 ]; then echo "PROBE RESULT ok"; else echo "PROBE RESULT FAIL"; fi
exit "$failed"
