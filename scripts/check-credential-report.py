#!/usr/bin/env python3
"""Fail if the IAM credential report shows any IAM user or any access key
(brief §5: no IAM users, no long-lived keys; decision 0029: a scheduled
check of the credential report replaces what SCPs did).

Generates a fresh report, waits for it, and checks every row: the only row
allowed is the root account's, and root must have no active access key.
Prints counts only, never names or ids. Exit 1 on any finding or error.

Run: python3 -I scripts/check-credential-report.py   (any role with
iam:GenerateCredentialReport and iam:GetCredentialReport)
"""
import base64
import csv
import io
import json
import subprocess
import sys
import time


def aws(*args):
    out = subprocess.run(["aws", "--output", "json", *args], capture_output=True, text=True)
    if out.returncode != 0:
        raise RuntimeError(out.stderr.strip().splitlines()[-1] if out.stderr.strip() else "aws failed")
    return json.loads(out.stdout) if out.stdout.strip() else {}


def findings(rows):
    """Problems in the parsed report rows (pure; tested)."""
    problems = []
    users = [r for r in rows if r.get("user") != "<root_account>"]
    if users:
        problems.append(f"{len(users)} IAM user(s) exist")
    for r in rows:
        who = "root" if r.get("user") == "<root_account>" else "an IAM user"
        for n in ("1", "2"):
            if r.get(f"access_key_{n}_active") == "true":
                problems.append(f"{who} has an active access key")
        if r.get("user") != "<root_account>" and r.get("password_enabled") == "true":
            problems.append("an IAM user can sign in with a password")
    return problems


def main():
    for _ in range(20):
        if aws("iam", "generate-credential-report").get("State") == "COMPLETE":
            break
        time.sleep(3)
    report = aws("iam", "get-credential-report")
    rows = list(csv.DictReader(io.StringIO(base64.b64decode(report["Content"]).decode())))
    problems = findings(rows)
    for p in problems:
        print(f"FAIL  {p}")
    print(f"credential report: {len(rows)} row(s), {len(problems)} finding(s)")
    return 1 if problems else 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (RuntimeError, KeyError, ValueError) as error:
        print(f"credential report check could not run: {error}", file=sys.stderr)
        sys.exit(1)
