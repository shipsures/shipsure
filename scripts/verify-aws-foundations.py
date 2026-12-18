#!/usr/bin/env python3
"""Read-only verification of the AWS foundations (M0.5, decision 0023).

Uses the SSO read-only profiles shipsure-<account>-ro. Prints PASS, WAIT
(AWS still converging) or FAIL per check, never account ids or emails.
Exit code 1 if any check FAILs.

Run: python3 -I scripts/verify-aws-foundations.py   (after aws sso login)
"""
import json, subprocess, sys

ACCOUNTS = ["mgmt", "log-archive", "security", "cp-dev", "cp-staging"]
MEMBERS = ["log-archive", "security", "cp-dev", "cp-staging"]
results = []


def aws(profile, *args, region="eu-north-1"):
    out = subprocess.run(
        ["aws", "--profile", f"shipsure-{profile}-ro", "--region", region, "--output", "json", *args],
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


def scps():
    root = aws("mgmt", "organizations", "list-roots")["Roots"][0]["Id"]
    names = {p["Name"] for p in aws("mgmt", "organizations", "list-policies-for-target", "--target-id", root, "--filter", "SERVICE_CONTROL_POLICY")["Policies"]}
    want = {"FullAWSAccess", "DenyLeaveAndCloseAccount", "shipsure-protect-security-baseline", "shipsure-deny-long-lived-credentials", "shipsure-region-guardrail"}
    missing = want - names
    return ("PASS", "") if not missing else ("FAIL", f"missing {sorted(missing)}")


def region_guardrail():
    try:
        aws("cp-dev", "ec2", "describe-vpcs", region="eu-west-1")
    except RuntimeError as e:
        if "explicit deny in a service control policy" in str(e) or "UnauthorizedOperation" in str(e):
            return "PASS", "eu-west-1 denied by SCP"
        return "FAIL", str(e)[:120]
    return "FAIL", "a call outside eu-north-1 was allowed"


def no_iam_users():
    counts = {p: len(aws(p, "iam", "list-users")["Users"]) for p in ACCOUNTS}
    bad = {p: n for p, n in counts.items() if n}
    return ("PASS", "") if not bad else ("FAIL", f"IAM users in {sorted(bad)}")


def mgmt_root():
    s = aws("mgmt", "iam", "get-account-summary")["SummaryMap"]
    ok = s.get("AccountMFAEnabled") == 1 and s.get("AccountAccessKeysPresent") == 0
    return ("PASS", "") if ok else ("FAIL", "root MFA off or root access keys present")


def trail():
    st = aws("mgmt", "cloudtrail", "get-trail-status", "--name", "shipsure-org-trail")
    t = aws("mgmt", "cloudtrail", "describe-trails", "--trail-name-list", "shipsure-org-trail")["trailList"][0]
    ok = st.get("IsLogging") and t["IsOrganizationTrail"] and t["LogFileValidationEnabled"] and t.get("KmsKeyId")
    err = st.get("LatestDeliveryError")
    if ok and not err:
        return "PASS", ""
    return "FAIL", f"logging={st.get('IsLogging')} deliveryError={err}"


def bucket(profile, prefix):
    def fn():
        names = [b["Name"] for b in aws(profile, "s3api", "list-buckets")["Buckets"] if b["Name"].startswith(prefix)]
        if len(names) != 1:
            return "FAIL", f"expected one {prefix}* bucket"
        n = names[0]
        pab = aws(profile, "s3api", "get-public-access-block", "--bucket", n)["PublicAccessBlockConfiguration"]
        enc = aws(profile, "s3api", "get-bucket-encryption", "--bucket", n)["ServerSideEncryptionConfiguration"]["Rules"][0]["ApplyServerSideEncryptionByDefault"]["SSEAlgorithm"]
        ver = aws(profile, "s3api", "get-bucket-versioning", "--bucket", n).get("Status")
        ok = all(pab.values()) and enc == "aws:kms" and ver == "Enabled"
        return ("PASS", "") if ok else ("FAIL", f"publicBlock={all(pab.values())} enc={enc} versioning={ver}")
    return fn


def per_account(fn_name, fn):
    def run():
        bad = [p for p in ACCOUNTS if not fn(p)]
        return ("PASS", "") if not bad else ("FAIL", f"not set in {bad}")
    return run


def s3_account_block(p):
    acct = aws(p, "sts", "get-caller-identity")["Account"]
    c = aws(p, "s3control", "get-public-access-block", "--account-id", acct)["PublicAccessBlockConfiguration"]
    return all(c.values())


def ebs_default(p):
    return aws(p, "ec2", "get-ebs-encryption-by-default")["EbsEncryptionByDefault"]


def imds_default(p):
    return aws(p, "ec2", "get-instance-metadata-defaults")["AccountLevel"].get("HttpTokens") == "required"


def no_default_vpc(p):
    return not aws(p, "ec2", "describe-vpcs", "--filters", "Name=isDefault,Values=true")["Vpcs"]


def config_recording(p):
    st = aws(p, "configservice", "describe-configuration-recorder-status")["ConfigurationRecordersStatus"]
    return bool(st) and st[0]["recording"] and st[0].get("lastStatus") in ("SUCCESS", "PENDING")


def guardduty():
    det = aws("security", "guardduty", "list-detectors")["DetectorIds"][0]
    oc = aws("security", "guardduty", "describe-organization-configuration", "--detector-id", det)
    members = aws("security", "guardduty", "list-members", "--detector-id", det, "--only-associated", "false")["Members"]
    enabled = sum(1 for m in members if m["RelationshipStatus"] == "Enabled")
    if oc.get("AutoEnableOrganizationMembers") != "ALL":
        return "FAIL", "auto-enable is not ALL"
    if enabled >= len(ACCOUNTS) - 1:
        return "PASS", f"{enabled} member accounts enabled"
    return "WAIT", f"{enabled} of {len(ACCOUNTS) - 1} member accounts enabled so far (AWS: up to 24 h)"


def securityhub():
    members = aws("security", "securityhub", "list-members", "--no-only-associated")["Members"]
    enabled = sum(1 for m in members if m["MemberStatus"] == "Enabled")
    stds = {s["StandardsArn"].split("standards/", 1)[-1]: s["StandardsStatus"] for s in aws("security", "securityhub", "get-enabled-standards")["StandardsSubscriptions"]}
    want = {"aws-foundational-security-best-practices/v/1.0.0", "cis-aws-foundations-benchmark/v/3.0.0"}
    if not want <= set(stds):
        return "FAIL", f"standards missing: {sorted(want - set(stds))}"
    if any(stds[w] == "FAILED" for w in want):
        return "FAIL", f"standards {stds}"
    if enabled < len(ACCOUNTS) - 1 or any(stds[w] != "READY" for w in want):
        return "WAIT", f"{enabled} members enabled; standards {sorted(set(stds[w] for w in want))}"
    return "PASS", f"{enabled} members; FSBP and CIS v3.0 READY"


def access_analyzer():
    a = [x for x in aws("security", "accessanalyzer", "list-analyzers")["analyzers"] if x["name"] == "shipsure-org"]
    if not a or a[0]["type"] != "ORGANIZATION":
        return "FAIL", "organisation analyzer missing"
    return ("PASS", "") if a[0]["status"] == "ACTIVE" else ("WAIT", f"status {a[0]['status']}")


def budgets():
    acct = aws("mgmt", "sts", "get-caller-identity")["Account"]
    bs = {b["BudgetName"]: b for b in aws("mgmt", "budgets", "describe-budgets", "--account-id", acct)["Budgets"]}
    org = bs.get("shipsure-org-monthly")
    if not org:
        return "FAIL", "shipsure-org-monthly missing"
    if org["CostTypes"].get("IncludeCredit"):
        return "FAIL", "org budget counts credits"
    actions = aws("mgmt", "budgets", "describe-budget-actions-for-budget", "--account-id", acct, "--budget-name", "shipsure-org-monthly")["Actions"]
    if not actions:
        return "FAIL", "budget brake action missing"
    per = [n for n in bs if n.startswith("shipsure-") and n != "shipsure-org-monthly"]
    return "PASS", f"org budget {float(org['BudgetLimit']['Amount']):.0f} USD, {len(per)} account budgets, brake action {actions[0]['Status']}"


def alert_subscription():
    subs = aws("security", "sns", "list-subscriptions")["Subscriptions"]
    s = [x for x in subs if x["TopicArn"].endswith(":shipsure-security-alerts") and x["Protocol"] == "email"]
    if not s:
        return "FAIL", "no email subscription"
    return ("PASS", "") if s[0]["SubscriptionArn"] != "PendingConfirmation" else ("FAIL", "email subscription not confirmed")


check("SCPs attached to Root", scps)
check("Region guardrail denies other Regions", region_guardrail)
check("No IAM users in any account", no_iam_users)
check("Management root: MFA on, no access keys", mgmt_root)
check("Organisation trail logging to log archive", trail)
check("State bucket: KMS, versioned, public access blocked", bucket("mgmt", "shipsure-tfstate-"))
check("Log bucket: KMS, versioned, public access blocked", bucket("log-archive", "shipsure-logs-"))
check("S3 account-level Block Public Access in every account", per_account("s3", s3_account_block))
check("EBS encryption by default in every account", per_account("ebs", ebs_default))
check("IMDSv2 required by default in every account", per_account("imds", imds_default))
check("AWS Config recording in every account", per_account("config", config_recording))
check("No default VPC in eu-north-1 in any account", per_account("vpc", no_default_vpc))
check("GuardDuty organisation-wide", guardduty)
check("Security Hub organisation-wide with FSBP and CIS v3.0", securityhub)
check("IAM Access Analyzer organisation analyzer", access_analyzer)
check("Budgets ignore credits; brake action present", budgets)
check("Security alert email subscription confirmed", alert_subscription)

print(f"\n{results.count('PASS')} pass, {results.count('WAIT')} wait, {results.count('FAIL')} fail")
sys.exit(1 if "FAIL" in results else 0)
