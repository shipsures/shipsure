# The organisation was created by hand (docs/runbooks/aws-bootstrap.md) and is
# imported here. Accounts are read, never managed: an accidental destroy must
# never close an account (decision 0023).

import {
  to = aws_organizations_organization.this
  id = local.org_id
}

resource "aws_organizations_organization" "this" {
  feature_set = "ALL"

  aws_service_access_principals = [
    "access-analyzer.amazonaws.com",
    "cloudtrail.amazonaws.com",
    "config.amazonaws.com",
    "guardduty.amazonaws.com",
    "iam.amazonaws.com",
    "malware-protection.guardduty.amazonaws.com",
    "securityhub.amazonaws.com",
    "sso.amazonaws.com",
  ]

  enabled_policy_types = ["SERVICE_CONTROL_POLICY"]

  lifecycle {
    prevent_destroy = true
  }
}

resource "aws_organizations_delegated_administrator" "access_analyzer" {
  account_id        = var.account_ids.security
  service_principal = "access-analyzer.amazonaws.com"

  depends_on = [aws_organizations_organization.this]
}
