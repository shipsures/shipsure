# Service control policies (docs/BRIEF.md §5 Accounts and access).
# SCPs never apply to the management account. A target holds at most five
# SCPs; Root now holds five (FullAWSAccess plus these four).

# Existing policy created during sign-up, imported unchanged.
import {
  to = aws_organizations_policy.deny_leave_and_close
  id = local.existing_deny_leave_policy_id
}

resource "aws_organizations_policy" "deny_leave_and_close" {
  name        = "DenyLeaveAndCloseAccount"
  description = "Prevents member accounts from leaving the organization and self closure"
  type        = "SERVICE_CONTROL_POLICY"
  content     = jsonencode(jsondecode(file("${path.module}/policies/deny-leave-and-close.json")))
}

import {
  to = aws_organizations_policy_attachment.deny_leave_and_close
  id = "${local.root_id}:${local.existing_deny_leave_policy_id}"
}

resource "aws_organizations_policy_attachment" "deny_leave_and_close" {
  policy_id = aws_organizations_policy.deny_leave_and_close.id
  target_id = local.root_id
}

resource "aws_organizations_policy" "protect_security_baseline" {
  name        = "shipsure-protect-security-baseline"
  description = "Members cannot stop or remove CloudTrail, Config, GuardDuty, Security Hub, Access Analyzer or the log archive bucket, except through the apply role."
  type        = "SERVICE_CONTROL_POLICY"
  content = jsonencode(jsondecode(templatefile("${path.module}/policies/protect-security-baseline.json.tftpl", {
    exempt_role = local.exempt_role_name
    log_bucket  = local.log_bucket_name
  })))
}

resource "aws_organizations_policy" "deny_long_lived_credentials" {
  name        = "shipsure-deny-long-lived-credentials"
  description = "No IAM users, console passwords or access keys in member accounts."
  type        = "SERVICE_CONTROL_POLICY"
  content     = jsonencode(jsondecode(file("${path.module}/policies/deny-long-lived-credentials.json")))
}

resource "aws_organizations_policy" "region_guardrail" {
  name        = "shipsure-region-guardrail"
  description = "Deny regional services outside eu-north-1 (decision 0014); global services stay allowed."
  type        = "SERVICE_CONTROL_POLICY"
  content = jsonencode(jsondecode(templatefile("${path.module}/policies/region-guardrail.json.tftpl", {
    region = var.region
  })))
}

resource "aws_organizations_policy_attachment" "root" {
  for_each = {
    protect_security_baseline   = aws_organizations_policy.protect_security_baseline.id
    deny_long_lived_credentials = aws_organizations_policy.deny_long_lived_credentials.id
    region_guardrail            = aws_organizations_policy.region_guardrail.id
  }

  policy_id = each.value
  target_id = local.root_id
}

# Not attached here: the budget action attaches it to the Platform OU when
# the organisation budget reaches 100% (budgets.tf).
resource "aws_organizations_policy" "budget_brake" {
  name        = "shipsure-budget-brake"
  description = "Applied automatically at 100% of the development budget: blocks new load balancers, databases, endpoints, NAT gateways, instances and ECS services. The owner removes it."
  type        = "SERVICE_CONTROL_POLICY"
  content     = jsonencode(jsondecode(file("${path.module}/policies/budget-brake.json")))
}
