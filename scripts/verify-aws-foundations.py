#!/usr/bin/env python3
"""Read-only verification of the AWS foundations in the one account (M0.5,
decision 0029).

Uses AWS_PROFILE (mise sets shipsure-readonly). Prints PASS, WAIT (AWS still
converging, for example Config rules not yet evaluated) or FAIL per check,
never account ids or emails. Exit code 1 if any check FAILs.

Run: mise run verify-aws   (after `aws login --profile shipsure-demo`)
"""
import json
import subprocess

results = []


def aws(*args, region="eu-north-1"):
    out = subprocess.run(
        ["aws", "--region", region, "--output", "json", *args],
        capture_output=True, text=True,
    )
    if out.returncode != 0:
        raise RuntimeError(out.stderr.strip().splitlines()[-1] if out.stderr.strip() else "error")
    return json.loads(out.stdout) if out.stdout.strip() else {}


def check(name, fn):
    try:
        status, detail = fn()
    except Exception as e:  # report, do not crash
        status, detail = "FAIL", str(e)[:160]
    results.append(status)
    print(f"{status:4}  {name}" + (f"  ({detail})" if detail else ""))


ACCOUNT = aws("sts", "get-caller-identity")["Account"]


def not_our_organisation():
    try:
        org = aws("organizations", "describe-organization")["Organization"]
    except RuntimeError as e:
        if "AWSOrganizationsNotInUseException" in str(e):
            return "PASS", "not in an organisation"
        raise
    if org["MasterAccountId"] == ACCOUNT:
        return "FAIL", "this account manages an organisation: the Free plan credits are gone"
    return "PASS", "member of AWS's own organisation"


def no_iam_users():
    users = aws("iam", "list-users")["Users"]
    return ("PASS", "") if not users else ("FAIL", f"{len(users)} IAM user(s)")


def root():
    s = aws("iam", "get-account-summary")["SummaryMap"]
    if s.get("AccountAccessKeysPresent"):
        return "FAIL", "root has access keys"
    if not s.get("AccountMFAEnabled"):
        return "FAIL", "root has no MFA"
    return "PASS", ""


def trail():
    trails = [t for t in aws("cloudtrail", "describe-trails")["trailList"] if t["Name"] == "shipsure-trail"]
    if not trails:
        return "FAIL", "shipsure-trail missing"
    t = trails[0]
    if not (t["IsMultiRegionTrail"] and t["LogFileValidationEnabled"] and t.get("KmsKeyId")):
        return "FAIL", "not multi-Region, validated and KMS-encrypted"
    if not aws("cloudtrail", "get-trail-status", "--name", t["TrailARN"])["IsLogging"]:
        return "FAIL", "not logging"
    return "PASS", ""


def bucket(prefix):
    def run():
        name = next((b["Name"] for b in aws("s3api", "list-buckets")["Buckets"] if b["Name"].startswith(prefix)), None)
        if not name:
            return "FAIL", f"{prefix}* missing"
        enc = aws("s3api", "get-bucket-encryption", "--bucket", name)["ServerSideEncryptionConfiguration"]["Rules"][0]
        ver = aws("s3api", "get-bucket-versioning", "--bucket", name).get("Status")
        pab = aws("s3api", "get-public-access-block", "--bucket", name)["PublicAccessBlockConfiguration"]
        ok = enc["ApplyServerSideEncryptionByDefault"]["SSEAlgorithm"] == "aws:kms" and ver == "Enabled" and all(pab.values())
        return ("PASS", "") if ok else ("FAIL", "KMS, versioning or public access block missing")
    return run


def tls_only(prefix):
    """TM-030/TM-039: the bucket policy refuses requests without TLS. The same
    read is allowed over HTTPS and explicitly denied over plain HTTP."""
    def run():
        name = next((b["Name"] for b in aws("s3api", "list-buckets")["Buckets"] if b["Name"].startswith(prefix)), None)
        if not name:
            return "FAIL", f"{prefix}* missing"
        aws("s3api", "list-objects-v2", "--bucket", name, "--max-items", "1")
        try:
            aws("s3api", "list-objects-v2", "--bucket", name, "--max-items", "1",
                "--endpoint-url", "http://s3.eu-north-1.amazonaws.com")
        except RuntimeError as e:
            if "explicit deny in a resource-based policy" in str(e):
                return "PASS", "HTTPS allowed, plain HTTP denied by the bucket policy"
            return "FAIL", "plain HTTP refused, but not by the bucket policy"
        return "FAIL", "plain HTTP request was allowed"
    return run


def s3_account_block():
    pab = aws("s3control", "get-public-access-block", "--account-id", ACCOUNT)["PublicAccessBlockConfiguration"]
    return ("PASS", "") if all(pab.values()) else ("FAIL", "not fully blocked")


def ebs_default():
    return ("PASS", "") if aws("ec2", "get-ebs-encryption-by-default")["EbsEncryptionByDefault"] else ("FAIL", "off")


def imds_default():
    d = aws("ec2", "get-instance-metadata-defaults")["AccountLevel"]
    return ("PASS", "") if d.get("HttpTokens") == "required" else ("FAIL", "IMDSv2 not required")


def config_recording():
    st = aws("configservice", "describe-configuration-recorder-status")["ConfigurationRecordersStatus"]
    return ("PASS", "") if st and st[0]["recording"] else ("FAIL", "not recording")


def config_rules():
    rules = aws("configservice", "describe-compliance-by-config-rule")["ComplianceByConfigRules"]
    ours = {r["ConfigRuleName"]: r.get("Compliance", {}).get("ComplianceType", "INSUFFICIENT_DATA") for r in rules if r["ConfigRuleName"].startswith("shipsure-")}
    if len(ours) < 9:
        return "FAIL", f"{len(ours)} of 9 rules present"
    bad = sorted(n for n, c in ours.items() if c == "NON_COMPLIANT")
    if bad:
        return "FAIL", f"non-compliant: {bad}"
    waiting = sorted(n for n, c in ours.items() if c not in ("COMPLIANT", "NOT_APPLICABLE"))
    return ("WAIT", f"not evaluated yet: {waiting}") if waiting else ("PASS", "")


def ci_boundaries():
    roles = [r for r in aws("iam", "list-roles")["Roles"] if r["RoleName"].startswith("shipsure-ci-")]
    if not roles:
        return "FAIL", "no CI roles"
    missing = []
    for r in roles:
        if r["RoleName"] == "shipsure-ci-bootstrap-apply":
            continue
        role = aws("iam", "get-role", "--role-name", r["RoleName"])["Role"]
        if not role.get("PermissionsBoundary", {}).get("PermissionsBoundaryArn", "").endswith(":policy/shipsure-ci-boundary"):
            missing.append(r["RoleName"])
    return ("PASS", f"{len(roles)} roles") if not missing else ("FAIL", f"no boundary: {missing}")


def budgets():
    b = [x for x in aws("budgets", "describe-budgets", "--account-id", ACCOUNT).get("Budgets", []) if x["BudgetName"] == "shipsure-monthly"]
    if not b:
        return "FAIL", "shipsure-monthly missing"
    if b[0]["CostTypes"].get("IncludeCredit"):
        return "FAIL", "credits counted"
    actions = aws("budgets", "describe-budget-actions-for-budget", "--account-id", ACCOUNT, "--budget-name", "shipsure-monthly").get("Actions", [])
    return ("PASS", "") if actions else ("FAIL", "no brake action")


def alert_subscriptions():
    topic = f"arn:aws:sns:eu-north-1:{ACCOUNT}:shipsure-security-alerts"
    subs = aws("sns", "list-subscriptions-by-topic", "--topic-arn", topic)["Subscriptions"]
    if not subs:
        return "FAIL", "no subscription"
    if any(s["SubscriptionArn"] == "PendingConfirmation" for s in subs):
        return "WAIT", "confirm the subscription email"
    return "PASS", ""


def trail_alarms():
    alarms = aws("cloudwatch", "describe-alarms", "--alarm-name-prefix", "shipsure-")["MetricAlarms"]
    names = {a["AlarmName"] for a in alarms}
    want = {"shipsure-root-sign-in", "shipsure-sign-in-without-mfa", "shipsure-iam-change-outside-ci", "shipsure-organisation-change"}
    missing = sorted(want - names)
    return ("PASS", "") if not missing else ("FAIL", f"missing {missing}")


def no_default_vpc():
    vpcs = aws("ec2", "describe-vpcs", "--filters", "Name=isDefault,Values=true")["Vpcs"]
    return ("PASS", "") if not vpcs else ("WAIT", "default VPC still present (deleting it needs the owner's OK)")


check("Not managing an organisation (Free plan credits kept)", not_our_organisation)
check("No IAM users", no_iam_users)
check("Root: MFA on, no access keys", root)
check("Account trail logging (multi-Region, validated, KMS)", trail)
check("State bucket: KMS, versioned, public access blocked", bucket(f"shipsure-tfstate-{ACCOUNT}"))
check("Log bucket: KMS, versioned, public access blocked", bucket(f"shipsure-logs-{ACCOUNT}"))
check("State bucket refuses requests without TLS", tls_only(f"shipsure-tfstate-{ACCOUNT}"))
check("Log bucket refuses requests without TLS", tls_only(f"shipsure-logs-{ACCOUNT}"))
check("S3 account-level Block Public Access", s3_account_block)
check("EBS encryption by default", ebs_default)
check("IMDSv2 required by default", imds_default)
check("AWS Config recording", config_recording)
check("AWS Config rules compliant (Phase 0 gate, decision 0029)", config_rules)
check("CI roles carry the CI boundary", ci_boundaries)
check("Budget ignores credits; brake action present", budgets)
check("Security alert email subscription confirmed", alert_subscriptions)
check("Sign-in, IAM and Organizations alarms on the trail log", trail_alarms)
check("No default VPC in eu-north-1", no_default_vpc)

raise SystemExit(1 if "FAIL" in results else 0)
