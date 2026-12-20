#!/usr/bin/env python3
"""Validate every IAM policy an OpenTofu plan writes with IAM Access Analyzer
(decision 0029: Access Analyzer policy validation in CI replaces the
analyzer itself, which the Free plan does not include).

Reads `tofu show -json <plan>` on stdin. For each policy document in the
planned state (identity policies, role trust policies, bucket, key, topic and
log resource policies) it calls `aws accessanalyzer validate-policy` and
prints one line per finding. Exit 1 if any finding is an ERROR or a
SECURITY_WARNING; WARNING and SUGGESTION are printed only. Account ids are
masked. Policies still unknown at plan time are listed as skipped.

Usage: tofu show -json plan.tfplan | python3 -I scripts/validate-iam-policies.py
"""
import json
import re
import subprocess
import sys

# resource type -> [(attribute, policy type, validate-policy resource type)]
POLICY_ATTRIBUTES = {
    "aws_iam_policy": [("policy", "IDENTITY_POLICY", None)],
    "aws_iam_role_policy": [("policy", "IDENTITY_POLICY", None)],
    "aws_iam_role": [("assume_role_policy", "RESOURCE_POLICY", "AWS::IAM::AssumeRolePolicyDocument")],
    "aws_s3_bucket_policy": [("policy", "RESOURCE_POLICY", "AWS::S3::Bucket")],
    "aws_kms_key": [("policy", "RESOURCE_POLICY", None)],
    "aws_sns_topic_policy": [("policy", "RESOURCE_POLICY", None)],
    "aws_cloudwatch_log_resource_policy": [("policy_document", "RESOURCE_POLICY", None)],
    "aws_ecr_repository_policy": [("policy", "RESOURCE_POLICY", None)],
    "aws_sqs_queue_policy": [("policy", "RESOURCE_POLICY", None)],
}
BLOCKING = {"ERROR", "SECURITY_WARNING"}


def mask(text):
    return re.sub(r"\b\d{12}\b", "<id>", text)


def planned_resources(plan):
    """Resources as they will be after the plan: changes and unchanged state."""
    seen = {}
    for change in plan.get("resource_changes", []):
        if "delete" in change["change"]["actions"] and "create" not in change["change"]["actions"]:
            continue
        after = change["change"].get("after") or {}
        unknown = change["change"].get("after_unknown") or {}
        seen[change["address"]] = (change["type"], after, unknown)
    return seen


def validate(document, policy_type, resource_type):
    args = [
        "aws", "accessanalyzer", "validate-policy", "--output", "json",
        "--policy-type", policy_type, "--policy-document", document,
    ]
    if resource_type:
        args += ["--validate-policy-resource-type", resource_type]
    out = subprocess.run(args, capture_output=True, text=True)
    if out.returncode != 0:
        raise RuntimeError(mask(out.stderr.strip().splitlines()[-1] if out.stderr.strip() else "validate-policy failed"))
    return json.loads(out.stdout).get("findings", [])


def main():
    plan = json.load(sys.stdin)
    checked, skipped, blocking = 0, [], 0
    for address, (rtype, after, unknown) in sorted(planned_resources(plan).items()):
        for attribute, policy_type, resource_type in POLICY_ATTRIBUTES.get(rtype, []):
            if unknown.get(attribute) is True:
                skipped.append(address)
                continue
            document = after.get(attribute)
            if not document:
                continue
            checked += 1
            for finding in validate(document, policy_type, resource_type):
                kind = finding["findingType"]
                blocking += kind in BLOCKING
                print(f"{kind:16} {finding['issueCode']:40} {address}.{attribute}")
    print(f"checked {checked} policies; {blocking} blocking finding(s)")
    if skipped:
        print("skipped (not known until apply): " + ", ".join(skipped))
    return 1 if blocking else 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except RuntimeError as error:
        print(f"policy validation could not run: {error}", file=sys.stderr)
        sys.exit(1)  # fail closed (AGENTS.md hard rule 10)
