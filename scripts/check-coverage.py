#!/usr/bin/env python3
"""Enforce the coverage thresholds (AGENTS.md §6): at least 80% of lines
overall, and at least 90% in gate, authorisation, tenancy, sign-off and
pipeline code. Reads the JSON summary of `cargo llvm-cov --json
--summary-only`. Prints a table; exit 1 if any threshold is missed.

Usage: python3 -I scripts/check-coverage.py <llvm-cov-summary.json>
"""
import json
import os
import sys

OVERALL = 80.0
CRITICAL = 90.0
# Paths (relative to the repository) that hold gate, authorisation, tenancy,
# sign-off and pipeline code. Extend as those areas grow (Phase 1+).
CRITICAL_PATHS = (
    "apps/api/src/auth.rs",
    "apps/api/src/signin.rs",
    "apps/api/src/oidc.rs",
    "apps/api/src/routes.rs",
    "apps/api/src/lib.rs",
    "crates/domain/src/permission.rs",
    "crates/domain/src/session.rs",
    "crates/db/src/sessions.rs",
    "crates/db/src/tenancy.rs",
    "crates/domain/src/ids.rs",
    "crates/domain/src/role.rs",
    "apps/api/src/workspaces.rs",
    "apps/api/src/ratelimit.rs",
    "apps/api/src/admin.rs",
    "apps/api/src/webhooks.rs",
    "crates/github/src/webhook.rs",
    "crates/db/src/workspaces.rs",
    "crates/gate/",
)


def relative(path, root):
    return os.path.relpath(path, root) if os.path.isabs(path) else path


def main(summary_path):
    root = os.getcwd()
    data = json.load(open(summary_path, encoding="utf-8"))["data"][0]
    files = [(relative(f["filename"], root), f["summary"]["lines"]) for f in data["files"]]
    files = [(p, s) for p, s in files if not p.startswith(("..", "/")) and "/target/" not in p]

    def pct(covered, count):
        return 100.0 if count == 0 else 100.0 * covered / count

    total_count = sum(s["count"] for _, s in files)
    total_covered = sum(s["covered"] for _, s in files)
    crit = [(p, s) for p, s in files if p.startswith(CRITICAL_PATHS)]
    crit_count = sum(s["count"] for _, s in crit)
    crit_covered = sum(s["covered"] for _, s in crit)

    failed = False
    print(f"{'file':60} {'lines':>7} {'covered':>8} {'%':>6}")
    for p, s in sorted(files):
        mark = "*" if p.startswith(CRITICAL_PATHS) else " "
        print(f"{mark}{p:59} {s['count']:7} {s['covered']:8} {pct(s['covered'], s['count']):6.1f}")
    overall = pct(total_covered, total_count)
    critical = pct(crit_covered, crit_count)
    print(f"\noverall:  {overall:5.1f}% of {total_count} lines (threshold {OVERALL}%)")
    print(f"critical: {critical:5.1f}% of {crit_count} lines (threshold {CRITICAL}%, files marked *)")
    if overall < OVERALL:
        print("FAIL overall coverage below threshold")
        failed = True
    if critical < CRITICAL:
        print("FAIL critical-code coverage below threshold")
        failed = True
    return 1 if failed else 0


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: check-coverage.py <llvm-cov-summary.json>")
    sys.exit(main(sys.argv[1]))
