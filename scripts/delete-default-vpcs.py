#!/usr/bin/env python3
"""Delete the AWS-created default VPC in eu-north-1 in the Shipsure account.

Owner-approved action only (docs/runbooks/delete-default-vpcs.md). CIS AWS
Foundations recommends removing unused default VPCs.

Safety: skipped if the default VPC has any network interface (something is
using it). Dry run by default; pass --execute to delete. Uses the profile
named by --profile (default shipsure-demo, the `aws login` profile; decision
0029).
"""
import json, subprocess, sys

REGION = "eu-north-1"
PROFILE = next((a.split("=", 1)[1] for a in sys.argv if a.startswith("--profile=")), "shipsure-demo")
ACCOUNTS = [PROFILE]
EXECUTE = "--execute" in sys.argv


def aws(profile, *args):
    out = subprocess.run(["aws", "--profile", profile, "--region", REGION, "--output", "json", *args],
                         capture_output=True, text=True)
    if out.returncode != 0:
        raise RuntimeError(out.stderr.strip().splitlines()[-1])
    return json.loads(out.stdout) if out.stdout.strip() else {}


failed = False
for acct in ACCOUNTS:
    vpcs = aws(acct, "ec2", "describe-vpcs", "--filters", "Name=isDefault,Values=true")["Vpcs"]
    if not vpcs:
        print(f"{acct:11} no default VPC")
        continue
    vpc = vpcs[0]["VpcId"]
    f = f"Name=vpc-id,Values={vpc}"
    enis = aws(acct, "ec2", "describe-network-interfaces", "--filters", f)["NetworkInterfaces"]
    if enis:
        print(f"{acct:11} SKIP: default VPC has {len(enis)} network interface(s) in use")
        failed = True
        continue
    igws = [g["InternetGatewayId"] for g in aws(acct, "ec2", "describe-internet-gateways", "--filters", f"Name=attachment.vpc-id,Values={vpc}")["InternetGateways"]]
    subnets = [s["SubnetId"] for s in aws(acct, "ec2", "describe-subnets", "--filters", f)["Subnets"]]
    print(f"{acct:11} {'deleting' if EXECUTE else 'would delete'} default VPC with {len(subnets)} subnets and {len(igws)} internet gateway(s)")
    if not EXECUTE:
        continue
    for g in igws:
        aws(acct, "ec2", "detach-internet-gateway", "--internet-gateway-id", g, "--vpc-id", vpc)
        aws(acct, "ec2", "delete-internet-gateway", "--internet-gateway-id", g)
    for s in subnets:
        aws(acct, "ec2", "delete-subnet", "--subnet-id", s)
    aws(acct, "ec2", "delete-vpc", "--vpc-id", vpc)
    left = aws(acct, "ec2", "describe-vpcs", "--filters", "Name=isDefault,Values=true")["Vpcs"]
    print(f"{acct:11} {'FAILED: still present' if left else 'deleted'}")
    failed = failed or bool(left)

sys.exit(1 if failed else 0)
