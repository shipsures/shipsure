#!/usr/bin/env python3
"""Fail if any workspace crate other than the provider crates depends on a cloud SDK.

Decision 0007 and docs/BRIEF.md §3: all AWS calls live in crates/providers/aws;
no other crate may import an AWS SDK. Azure crates are allowed only in
crates/providers/azure (Phase 6). Checks declared dependencies of every
workspace member, including dev- and build-dependencies.
Run: python3 -I scripts/check-cloud-sdk.py
"""
import json, re, subprocess, sys

# Cloud SDK crate families. aws-lc-rs / aws-lc-sys are a cryptography library
# (used by rustls and jsonwebtoken), not an AWS SDK, and are not matched.
CLOUD = re.compile(
    r"^(aws-sdk-|aws-config$|aws-smithy-|aws-types$|aws-runtime|aws-sigv4$|aws-credential-types$"
    r"|azure_|azure-|google-cloud-|gcp_|gcloud-)"
)
ALLOWED = {
    "shipsure-providers-aws": re.compile(r"^aws-"),
    "shipsure-providers-azure": re.compile(r"^(azure_|azure-)"),
}

meta = json.loads(subprocess.run(
    ["cargo", "metadata", "--no-deps", "--format-version", "1"],
    check=True, capture_output=True, text=True).stdout)

bad = []
for pkg in meta["packages"]:
    for dep in pkg["dependencies"]:
        name = dep.get("rename") or dep["name"]
        real = dep["name"]
        if CLOUD.match(real):
            allow = ALLOWED.get(pkg["name"])
            if not (allow and allow.match(real)):
                bad.append(f"{pkg['name']} depends on cloud SDK crate '{real}'" + (f" (as '{name}')" if name != real else ""))

if bad:
    print("check-cloud-sdk: FAILED (decision 0007: cloud SDKs only in provider crates)")
    for b in bad:
        print("  -", b)
    sys.exit(1)
print(f"check-cloud-sdk: OK ({len(meta['packages'])} crates)")
