# Runbook: delete the default VPCs (done 2026-12-18)

- Approved by: the owner, 2026-12-18 (deletes AWS-created resources)
- Why: CIS AWS Foundations recommends removing unused default VPCs; Shipsure uses only its own VPCs (`infra/modules/network`).
- Scope: **eu-north-1** in all five accounts. Other Regions keep their default VPCs, but the `shipsure-region-guardrail` SCP blocks member accounts from using them (and from deleting them).

## Steps

```bash
aws sso login --sso-session shipsure
mise exec -- python3 -I scripts/delete-default-vpcs.py            # dry run
mise exec -- python3 -I scripts/delete-default-vpcs.py --execute  # delete
mise run verify-aws                                               # "No default VPC" must PASS
```

The script skips any account whose default VPC has a network interface in use.

## Result (2026-12-18)

Deleted in management, log-archive, security, cp-dev and cp-staging: each had 3 subnets and 1 internet gateway, nothing attached. Remaining VPCs: `shipsure-dev` (10.10.0.0/16) and `shipsure-staging` (10.20.0.0/16).

## If a default VPC is needed again

`aws ec2 create-default-vpc` recreates it. Do not, unless a decision note says why.
