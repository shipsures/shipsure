# 0049. AWS Config records only lasting and security-relevant resources

- Status: Accepted (owner, 2026-12-27: "continue and fix all of them", in answer to the log review's proposal)
- Date: 2026-12-27
- Deciders: owner
- Amends: [0042](0042-config-daily-recording.md) (daily recording); narrows a detection control of [0029](0029-demo-build-one-free-account.md)

## Context

- **December's usage on 2026-12-27 was USD 28.94,** against the USD 15 monthly budget (0013). The credits pay it, so the net cost is zero.
  - AWS Config accounted for USD 18.47:
    - USD 14.08 in continuous recording before 0042;
    - USD 3.84 in daily recording since then;
    - USD 0.54 in rule evaluations.
  - After 0042, Config was still about half of each day's usage, USD 0.4 to 1.5 a day.
- **Why:** each deploy creates and destroys about 200 resources in the runtime layer. Each is a recorded configuration item, even when recording is daily.
- **Most of those resources matter only while a temporary environment exists.** Task definitions, ECS services, listeners, target groups, endpoints, NAT gateways, subnets, DNS firewall lists and alarms are rebuilt from code on every deploy. No Config rule reads them.

## Decision

1. **Not recorded** (`config_exclude_resource_types` in `infra/bootstrap/baselines.tf`), besides network interfaces (0042):
   - `AWS::ECS::Cluster`, `AWS::ECS::Service`, `AWS::ECS::TaskDefinition`;
   - `AWS::ElasticLoadBalancingV2::Listener`, `AWS::ElasticLoadBalancingV2::TargetGroup`;
   - `AWS::EC2::VPCEndpoint`, `AWS::EC2::NatGateway`, `AWS::EC2::EIP`, `AWS::EC2::Subnet`, `AWS::EC2::RouteTable`, `AWS::EC2::SubnetNetworkAclAssociation`;
   - `AWS::Route53Resolver::FirewallDomainList`, `AWS::Route53Resolver::FirewallRuleGroup`, `AWS::Route53Resolver::FirewallRuleGroupAssociation`;
   - `AWS::RDS::DBSubnetGroup`, `AWS::CloudWatch::Alarm`.
2. **Still recorded:** every other supported type. That covers IAM roles and policies, security groups, S3 buckets, KMS keys, secrets, database instances, CloudTrail, CloudFront, WAF, load balancers and VPCs, and so every resource the nine managed rules (0029) evaluate.
3. **Unchanged:** the CloudTrail-based EventBridge alerts (root sign-in, IAM and key changes, security groups open to the world), and the CI scans (Checkov, IAM Access Analyzer policy validation).
4. **Review:** like 0042, full recording returns with the move back to an organisation (before Phase 2) or production, in its own decision note.

## Consequences

- A change to an excluded type leaves no Config history. All of them are created only by OpenTofu from this repository, so the repository and the deploy logs hold their history, and CloudTrail records every API call that made them.
- **The saving is an estimate:** more than half of Config's daily cost. The next deploys measure it, and a progress note records it.
- **The change applies** through the `bootstrap-apply` workflow, which waits for the owner's approval in the `aws-bootstrap` environment.
