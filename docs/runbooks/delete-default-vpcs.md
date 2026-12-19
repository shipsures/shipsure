# Runbook: delete the default VPC

- Needs: the owner's approval each time (it deletes AWS-created resources). First done 2026-12-18 in the old organisation's five accounts; the one account of decision 0029 still has its default VPC until the owner approves.
- Why: CIS AWS Foundations recommends removing unused default VPCs; Shipsure uses only its own VPCs (`infra/modules/network`).
- Scope: **eu-north-1** in the one account. Other Regions keep their default VPCs; the CI boundary stops the CI roles from working there.

## Steps

```bash
mise exec -- aws login --profile shipsure-demo
mise exec -- python3 -I scripts/delete-default-vpcs.py            # dry run
mise exec -- python3 -I scripts/delete-default-vpcs.py --execute  # delete
mise run verify-aws                                               # "No default VPC" must PASS
```

The script skips any account whose default VPC has a network interface in use.

## Result in the old organisation (2026-12-18)

Deleted in management, log-archive, security, cp-dev and cp-staging: each had 3 subnets and 1 internet gateway, nothing attached. Remaining VPCs: `shipsure-dev` (10.10.0.0/16) and `shipsure-staging` (10.20.0.0/16).

## If a default VPC is needed again

`aws ec2 create-default-vpc` recreates it. Do not, unless a decision note says why.
