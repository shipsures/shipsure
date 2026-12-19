# 0030. The account can create nothing outside eu-north-1: alerts from the trail log, WAF on the load balancer

- Status: Proposed (found on the first apply, 2026-12-19; Accepted when the owner merges the pull request that adds it)
- Date: 2026-12-19
- Deciders: owner
- Amends: [0029](0029-demo-build-one-free-account.md) (alerts; answers its open checks), [0025](0025-thin-slice-cheap-environments.md) (WAF placement)
- Departs from: the stack default "CloudFront + WAF" (`AGENTS.md` §4), for the demo only

## Context

The first bootstrap apply in the new account (2026-12-19) created everything in eu-north-1. It was refused every resource in us-east-1 with "explicit deny in a service control policy". The policy belongs to the organisation that AWS runs for "Sign up for AWS (new)" accounts (decision 0029); Shipsure cannot see or change it. A dry-run `ec2 create-vpc` confirms the pattern: allowed in eu-north-1, refused in us-east-1 and eu-west-1. Reads in other Regions still work. This matches the Free plan's "Multi-Region or cross-Region features are not supported".

Two parts of the design needed us-east-1:

1. **Alerts on console sign-in, IAM and Organizations events.** Those events reach EventBridge only in us-east-1.
2. **The CloudFront web ACL.** A WAF web ACL with CloudFront scope must be created in us-east-1.

## Decision

- **Alerts.**
  - The account trail is multi-Region, so it already records the global events. It now also writes to a CloudWatch Logs group in eu-north-1 (`/shipsure/cloudtrail`, kept one year as CIS asks, KMS).
  - Metric filters and alarms on that group email the owner through the existing SNS topic. They cover a root sign-in, a console sign-in without MFA, IAM changes outside CI, and any Organizations or Control Tower write. This is the CIS benchmark's own method.
  - Regional events stay on EventBridge rules: the trail or Config stopped, a security group opened to the world, KMS key deletion.
- **WAF.**
  - The web ACL becomes **regional** and is attached to the internal ALB that CloudFront reaches through its VPC origin. Every request CloudFront forwards is still inspected by the same managed rule groups.
  - The rate limit counts the client address from `X-Forwarded-For`, because the ALB sees CloudFront as the source.
  - The IP reputation list sees only CloudFront's addresses at the ALB, so it adds little until WAF can sit on CloudFront again.
- **CI boundary.** It now allows regional work in eu-north-1 only; global services such as IAM and CloudFront are exempt.

## Answers to decision 0029's open checks

- Fargate: available. The `FARGATE` capacity provider is `ACTIVE`. The first staging run will prove a task starts.
- A CloudFront web ACL in us-east-1: **not possible**; see above.
- `aws login`: works, issuing `AccountFullAccessRole` credentials.
- A blocking policy from AWS's organisation: yes, the Region restriction.

## Consequences

- Alert latency is a few minutes: CloudTrail's delivery to CloudWatch Logs plus a five-minute alarm period.
- The emails name the alarm, not the event. The owner looks up the event in CloudTrail.
- Cost: CloudWatch Logs ingestion of management events (cents a month), plus 4 alarms inside the free 10.
- WAF on the ALB costs the same as on CloudFront. Requests blocked by WAF now reach CloudFront first. CloudFront's own protections are unchanged.
- Checkov's CKV_AWS_68 ("CloudFront distribution should have WAF enabled") is skipped on the distribution, with this note as the reason. The ALB is its only origin, and the ALB only accepts traffic from CloudFront, so every request still passes the web ACL.
- Whether CloudFront distributions and VPC origins can be created is shown by the first staging run. CloudFront is a global service, and reads work.
- **Reverts** when Shipsure moves to its own organisation (decision 0029, checkpoint 2): WAF goes back on CloudFront, and the alerts may move to EventBridge in us-east-1.
