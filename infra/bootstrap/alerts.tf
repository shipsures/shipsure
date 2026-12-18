# Route high and critical findings to the owner (docs/BRIEF.md §5 Detection).
# The SNS subscription needs a one-time confirmation click in the email.

data "aws_iam_policy_document" "alerts_key" {
  #checkov:skip=CKV_AWS_109:Key policy: "*" is the key itself; EventBridge is scoped by SourceAccount
  #checkov:skip=CKV_AWS_111:Key policy: "*" is the key itself
  #checkov:skip=CKV_AWS_356:Key policy: "*" is the key itself
  statement {
    sid       = "AccountRoot"
    actions   = ["kms:*"]
    resources = ["*"]
    principals {
      type        = "AWS"
      identifiers = ["arn:aws:iam::${var.account_ids.security}:root"]
    }
  }

  statement {
    sid       = "EventBridgePublish"
    actions   = ["kms:Decrypt", "kms:GenerateDataKey*"]
    resources = ["*"]
    principals {
      type        = "Service"
      identifiers = ["events.amazonaws.com"]
    }
    condition {
      test     = "StringEquals"
      variable = "aws:SourceAccount"
      values   = [var.account_ids.security]
    }
  }
}

resource "aws_kms_key" "alerts" {
  provider = aws.security

  description             = "Encrypts the security alerts topic."
  enable_key_rotation     = true
  deletion_window_in_days = 30
  policy                  = data.aws_iam_policy_document.alerts_key.json
}

resource "aws_kms_alias" "alerts" {
  provider = aws.security

  name          = "alias/shipsure-security-alerts"
  target_key_id = aws_kms_key.alerts.key_id
}

resource "aws_sns_topic" "security_alerts" {
  provider = aws.security

  name              = "shipsure-security-alerts"
  kms_master_key_id = aws_kms_key.alerts.arn
}

data "aws_iam_policy_document" "security_alerts_topic" {
  statement {
    sid       = "EventBridgePublish"
    actions   = ["sns:Publish"]
    resources = [aws_sns_topic.security_alerts.arn]
    principals {
      type        = "Service"
      identifiers = ["events.amazonaws.com"]
    }
    condition {
      test     = "StringEquals"
      variable = "aws:SourceAccount"
      values   = [var.account_ids.security]
    }
  }
}

resource "aws_sns_topic_policy" "security_alerts" {
  provider = aws.security

  arn    = aws_sns_topic.security_alerts.arn
  policy = data.aws_iam_policy_document.security_alerts_topic.json
}

resource "aws_sns_topic_subscription" "owner" {
  provider = aws.security

  topic_arn = aws_sns_topic.security_alerts.arn
  protocol  = "email"
  endpoint  = var.alert_email
}

locals {
  alert_rules = {
    guardduty-high = {
      description = "GuardDuty findings of severity 7 (high) or more."
      pattern = {
        source        = ["aws.guardduty"]
        "detail-type" = ["GuardDuty Finding"]
        detail        = { severity = [{ numeric = [">=", 7] }] }
      }
      paths    = { title = "$.detail.title", severity = "$.detail.severity", account = "$.detail.accountId", type = "$.detail.type" }
      template = "\"GuardDuty <severity> in account <account>: <title> (<type>)\""
    }
    securityhub-critical-high = {
      description = "New, active Security Hub findings labelled CRITICAL or HIGH (GuardDuty has its own rule)."
      pattern = {
        source        = ["aws.securityhub"]
        "detail-type" = ["Security Hub Findings - Imported"]
        detail = {
          findings = {
            Severity    = { Label = ["CRITICAL", "HIGH"] }
            Workflow    = { Status = ["NEW"] }
            RecordState = ["ACTIVE"]
            ProductName = [{ "anything-but" = "GuardDuty" }]
          }
        }
      }
      paths    = { title = "$.detail.findings[0].Title", severity = "$.detail.findings[0].Severity.Label", account = "$.detail.findings[0].AwsAccountId", control = "$.detail.findings[0].Compliance.SecurityControlId" }
      template = "\"Security Hub <severity> in account <account>: <title> (<control>)\""
    }
    access-analyzer-active = {
      description = "New active IAM Access Analyzer findings (unintended external access)."
      pattern = {
        source        = ["aws.access-analyzer"]
        "detail-type" = ["Access Analyzer Finding"]
        detail        = { status = ["ACTIVE"] }
      }
      paths    = { resource = "$.detail.resource", account = "$.detail.accountId", type = "$.detail.resourceType" }
      template = "\"Access Analyzer: <type> <resource> in account <account> is reachable from outside the organisation.\""
    }
  }
}

resource "aws_cloudwatch_event_rule" "alerts" {
  provider = aws.security
  for_each = local.alert_rules

  name          = "shipsure-${each.key}"
  description   = each.value.description
  event_pattern = jsonencode(each.value.pattern)
}

resource "aws_cloudwatch_event_target" "alerts" {
  provider = aws.security
  for_each = local.alert_rules

  rule = aws_cloudwatch_event_rule.alerts[each.key].name
  arn  = aws_sns_topic.security_alerts.arn

  input_transformer {
    input_paths    = each.value.paths
    input_template = each.value.template
  }
}
