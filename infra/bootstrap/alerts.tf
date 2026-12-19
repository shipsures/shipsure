# Security alerts to the owner (decision 0029: GuardDuty, Security Hub and
# Access Analyzer are not on the Free plan). EventBridge rules match the
# CloudTrail management events that matter and email the owner through SNS.
# Console sign-in, IAM and Organizations events arrive in us-east-1 only, so
# those rules and their topic live there; the rest live in eu-north-1.
# Each SNS subscription needs a one-time confirmation click in the email.
#
# The topics are not encrypted with a customer key: the messages hold only
# event names, ARNs and the caller, and a key per Region would cost more
# than the rest of the alerting.

locals {
  # Changes made by the CI roles are reviewed in pull requests; alerts are
  # for changes made by anyone else.
  # A caller is "not CI" when it is not a role session at all (root, an
  # IAM user) or a role session whose role name does not start with
  # shipsure-ci-.
  not_ci = {
    "$or" = [
      { userIdentity = { type = ["Root", "IAMUser", "FederatedUser", "AWSAccount"] } },
      { userIdentity = { sessionContext = { sessionIssuer = { userName = [{ "anything-but" = { prefix = local.ci_role_prefix } }] } } } },
    ]
  }

  alert_paths = {
    event  = "$.detail.eventName"
    caller = "$.detail.userIdentity.arn"
    region = "$.detail.awsRegion"
    time   = "$.detail.eventTime"
  }

  global_alert_rules = {
    root-sign-in = {
      description = "The root user signed in."
      pattern = {
        "detail-type" = ["AWS Console Sign In via CloudTrail"]
        detail        = { userIdentity = { type = ["Root"] } }
      }
    }
    sign-in-without-mfa = {
      description = "A console sign-in without MFA."
      pattern = {
        "detail-type" = ["AWS Console Sign In via CloudTrail"]
        detail        = { additionalEventData = { MFAUsed = ["No"] }, responseElements = { ConsoleLogin = ["Success"] } }
      }
    }
    iam-change-outside-ci = {
      description = "IAM users, keys, roles, policies or boundaries changed by someone other than CI."
      pattern = {
        source        = ["aws.iam"]
        "detail-type" = ["AWS API Call via CloudTrail"]
        detail = merge(local.not_ci, {
          eventName = [
            "CreateUser", "CreateAccessKey", "CreateLoginProfile", "UpdateLoginProfile",
            "AttachUserPolicy", "PutUserPolicy", "AddUserToGroup",
            "CreateRole", "DeleteRole", "UpdateAssumeRolePolicy",
            "AttachRolePolicy", "DetachRolePolicy", "PutRolePolicy", "DeleteRolePolicy",
            "PutRolePermissionsBoundary", "DeleteRolePermissionsBoundary",
            "CreatePolicyVersion", "SetDefaultPolicyVersion", "DeletePolicy",
            "CreateOpenIDConnectProvider", "UpdateOpenIDConnectProviderThumbprint", "CreateSAMLProvider",
          ]
        })
      }
    }
    organisation-change = {
      description = "Any Organizations or Control Tower write: it would end the Free plan credits (decision 0029)."
      pattern = {
        source        = ["aws.organizations", "aws.controltower"]
        "detail-type" = ["AWS API Call via CloudTrail"]
        detail        = { readOnly = [false] }
      }
    }
  }

  regional_alert_rules = {
    trail-or-config-stopped = {
      description = "The trail or AWS Config was stopped, deleted or changed."
      pattern = {
        source        = ["aws.cloudtrail", "aws.config"]
        "detail-type" = ["AWS API Call via CloudTrail"]
        detail = {
          eventName = [
            "StopLogging", "DeleteTrail", "UpdateTrail", "PutEventSelectors",
            "StopConfigurationRecorder", "DeleteConfigurationRecorder", "DeleteDeliveryChannel",
          ]
        }
      }
    }
    security-group-open-to-the-world = {
      description = "A security group was opened to 0.0.0.0/0 or ::/0 by someone other than CI."
      pattern = {
        source        = ["aws.ec2"]
        "detail-type" = ["AWS API Call via CloudTrail"]
        detail = merge(local.not_ci, {
          eventName = ["AuthorizeSecurityGroupIngress"]
          requestParameters = {
            ipPermissions = { items = { "$or" = [
              { ipRanges = { items = { cidrIp = ["0.0.0.0/0"] } } },
              { ipv6Ranges = { items = { cidrIpv6 = ["::/0"] } } },
            ] } }
          }
        })
      }
    }
    key-deletion-outside-ci = {
      description = "A KMS key was scheduled for deletion or disabled by someone other than CI."
      pattern = {
        source        = ["aws.kms"]
        "detail-type" = ["AWS API Call via CloudTrail"]
        detail        = merge(local.not_ci, { eventName = ["ScheduleKeyDeletion", "DisableKey"] })
      }
    }
  }

  alert_template = "\"Shipsure security alert: <event> by <caller> in <region> at <time>.\""
}

# --- us-east-1: sign-in, IAM, Organizations ---------------------------------

resource "aws_sns_topic" "alerts_global" {
  #checkov:skip=CKV_AWS_26:Messages hold only event names and ARNs; see the note at the top of this file
  provider = aws.us_east_1
  name     = "shipsure-security-alerts"
}

data "aws_iam_policy_document" "alerts_global" {
  statement {
    sid       = "EventBridgePublish"
    actions   = ["sns:Publish"]
    resources = [aws_sns_topic.alerts_global.arn]
    principals {
      type        = "Service"
      identifiers = ["events.amazonaws.com"]
    }
    condition {
      test     = "StringEquals"
      variable = "aws:SourceAccount"
      values   = [local.account]
    }
  }
}

resource "aws_sns_topic_policy" "alerts_global" {
  provider = aws.us_east_1
  arn      = aws_sns_topic.alerts_global.arn
  policy   = data.aws_iam_policy_document.alerts_global.json
}

resource "aws_sns_topic_subscription" "alerts_global" {
  provider  = aws.us_east_1
  topic_arn = aws_sns_topic.alerts_global.arn
  protocol  = "email"
  endpoint  = var.alert_email
}

resource "aws_cloudwatch_event_rule" "alerts_global" {
  provider = aws.us_east_1
  for_each = local.global_alert_rules

  name          = "shipsure-${each.key}"
  description   = each.value.description
  event_pattern = jsonencode(each.value.pattern)
}

resource "aws_cloudwatch_event_target" "alerts_global" {
  provider = aws.us_east_1
  for_each = local.global_alert_rules

  rule = aws_cloudwatch_event_rule.alerts_global[each.key].name
  arn  = aws_sns_topic.alerts_global.arn

  input_transformer {
    input_paths    = local.alert_paths
    input_template = local.alert_template
  }
}

# --- eu-north-1: trail, Config, network, keys --------------------------------

resource "aws_sns_topic" "alerts" {
  #checkov:skip=CKV_AWS_26:Messages hold only event names and ARNs; see the note at the top of this file
  name = "shipsure-security-alerts"
}

data "aws_iam_policy_document" "alerts" {
  statement {
    sid       = "EventBridgePublish"
    actions   = ["sns:Publish"]
    resources = [aws_sns_topic.alerts.arn]
    principals {
      type        = "Service"
      identifiers = ["events.amazonaws.com"]
    }
    condition {
      test     = "StringEquals"
      variable = "aws:SourceAccount"
      values   = [local.account]
    }
  }
}

resource "aws_sns_topic_policy" "alerts" {
  arn    = aws_sns_topic.alerts.arn
  policy = data.aws_iam_policy_document.alerts.json
}

resource "aws_sns_topic_subscription" "alerts" {
  topic_arn = aws_sns_topic.alerts.arn
  protocol  = "email"
  endpoint  = var.alert_email
}

resource "aws_cloudwatch_event_rule" "alerts" {
  for_each = local.regional_alert_rules

  name          = "shipsure-${each.key}"
  description   = each.value.description
  event_pattern = jsonencode(each.value.pattern)
}

resource "aws_cloudwatch_event_target" "alerts" {
  for_each = local.regional_alert_rules

  rule = aws_cloudwatch_event_rule.alerts[each.key].name
  arn  = aws_sns_topic.alerts.arn

  input_transformer {
    input_paths    = local.alert_paths
    input_template = local.alert_template
  }
}
