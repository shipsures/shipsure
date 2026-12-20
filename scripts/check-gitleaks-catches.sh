#!/usr/bin/env bash
# Seeded-secret test (Phase 0 threat "secret in repo or CI logs"): gitleaks,
# with this repository's configuration, must refuse a commit holding an
# AWS-style access key or a personal email address. The values are generated
# at run time, so nothing key-like is ever committed. Exit 1 if gitleaks
# misses either one.
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
config="${repo_root}/.gitleaks.toml"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# Finite input: with SIGPIPE ignored, `tr < /dev/urandom | head` never ends.
rand() { head -c 4096 /dev/urandom | LC_ALL=C tr -dc "$1" | head -c "$2"; }
key_id="AKIA$(rand 'A-Z2-7' 16)"
secret="$(rand 'A-Za-z0-9/+' 40)"
# The domain is split so this file itself does not look like an address.
mail_domain="gmail"
email="$(rand 'a-z' 8).$(rand 'a-z' 6)@${mail_domain}.com"

placeholder_domain="example.invalid" # the throwaway repository's commit identity
failed=0
seed() { # seed <label> <file content>
  local label="$1" content="$2" dir="${work}/$1"
  mkdir -p "$dir" && cd "$dir"
  git init -q && git config user.email "seed@${placeholder_domain}" && git config user.name t
  printf '%s\n' "$content" > leaked.txt
  git add leaked.txt && git commit -qm seed
  if gitleaks git --config "$config" --no-banner --redact . > /dev/null 2>&1; then
    echo "FAIL  gitleaks missed a seeded ${label}"
    failed=1
  else
    echo "ok    gitleaks refuses a seeded ${label}"
  fi
}

seed aws-key "aws_access_key_id = ${key_id}
aws_secret_access_key = ${secret}"
seed email "contact: ${email}"
exit "$failed"
