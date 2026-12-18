# Detection (docs/BRIEF.md §5): GuardDuty, Security Hub and IAM Access
# Analyzer, administered from the security account for the whole
# organisation. Findings are routed to the owner in alerts.tf.

# --- GuardDuty -----------------------------------------------------------

resource "aws_guardduty_detector" "security" {
  provider = aws.security

  enable                       = true
  finding_publishing_frequency = "FIFTEEN_MINUTES"
}

locals {
  # Cost control (decision 0013): only the protections Phase 0 needs.
  guardduty_features = {
    S3_DATA_EVENTS         = true
    RDS_LOGIN_EVENTS       = true
    EKS_AUDIT_LOGS         = false
    LAMBDA_NETWORK_LOGS    = false
    EBS_MALWARE_PROTECTION = false
    RUNTIME_MONITORING     = false
  }
}

resource "aws_guardduty_detector_feature" "security" {
  provider = aws.security
  for_each = local.guardduty_features

  detector_id = aws_guardduty_detector.security.id
  name        = each.key
  status      = each.value ? "ENABLED" : "DISABLED"
}

resource "aws_guardduty_organization_admin_account" "security" {
  admin_account_id = var.account_ids.security

  depends_on = [aws_organizations_organization.this, aws_guardduty_detector.security]
}

resource "aws_guardduty_organization_configuration" "this" {
  provider = aws.security

  detector_id                      = aws_guardduty_detector.security.id
  auto_enable_organization_members = "ALL"

  depends_on = [aws_guardduty_organization_admin_account.security]
}

resource "aws_guardduty_organization_configuration_feature" "this" {
  provider = aws.security
  for_each = local.guardduty_features

  detector_id = aws_guardduty_detector.security.id
  name        = each.key
  auto_enable = each.value ? "ALL" : "NONE"

  depends_on = [aws_guardduty_organization_configuration.this]
}

# --- Security Hub (central configuration) -------------------------------

resource "aws_securityhub_account" "security" {
  provider = aws.security

  enable_default_standards  = false
  control_finding_generator = "SECURITY_CONTROL"
  auto_enable_controls      = true
}

resource "aws_securityhub_organization_admin_account" "security" {
  admin_account_id = var.account_ids.security

  depends_on = [aws_organizations_organization.this, aws_securityhub_account.security]
}

resource "aws_securityhub_finding_aggregator" "this" {
  provider = aws.security

  linking_mode = "NO_REGIONS"

  depends_on = [aws_securityhub_organization_admin_account.security]
}

resource "aws_securityhub_organization_configuration" "this" {
  provider = aws.security

  auto_enable           = false
  auto_enable_standards = "NONE"

  organization_configuration {
    configuration_type = "CENTRAL"
  }

  depends_on = [aws_securityhub_finding_aggregator.this]
}

resource "aws_securityhub_configuration_policy" "baseline" {
  provider = aws.security

  name        = "shipsure-baseline"
  description = "AWS Foundational Security Best Practices and CIS AWS Foundations Benchmark v3.0 in every account."

  configuration_policy {
    service_enabled = true
    enabled_standard_arns = [
      "arn:aws:securityhub:${var.region}::standards/aws-foundational-security-best-practices/v/1.0.0",
      "arn:aws:securityhub:${var.region}::standards/cis-aws-foundations-benchmark/v/3.0.0",
    ]
    security_controls_configuration {
      disabled_control_identifiers = []
    }
  }

  depends_on = [aws_securityhub_organization_configuration.this]
}

resource "aws_securityhub_configuration_policy_association" "root" {
  provider = aws.security

  target_id = local.root_id
  policy_id = aws_securityhub_configuration_policy.baseline.id
}

# --- IAM Access Analyzer -------------------------------------------------

# An organisation analyzer needs Access Analyzer's service-linked role in the
# management account ("Access Analyzer Service Linked Role is not in the
# organizational management account", first apply 2026-12-18).
resource "aws_iam_service_linked_role" "access_analyzer" {
  aws_service_name = "access-analyzer.amazonaws.com"
}

resource "aws_accessanalyzer_analyzer" "org" {
  provider = aws.security

  analyzer_name = "shipsure-org"
  type          = "ORGANIZATION"

  depends_on = [
    aws_organizations_delegated_administrator.access_analyzer,
    aws_iam_service_linked_role.access_analyzer,
  ]
}
