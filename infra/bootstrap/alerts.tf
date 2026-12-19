# Security alerts to the owner (decision 0029: GuardDuty, Security Hub and
# Access Analyzer are not on the Free plan; decision 0030: the account can
# create nothing outside eu-north-1).
#
# - Regional events (trail, Config, security groups, KMS) are matched by
#   EventBridge rules in eu-north-1.
# - Console sign-in, IAM and Organizations events reach EventBridge only in
#   us-east-1, where AWS's organisation lets the account create nothing. The
#   multi-Region trail does record them, so the trail is also sent to a
#   CloudWatch Logs group here, and metric filters with alarms watch it (the
#   CIS benchmark's own method).
#
# Both paths email the owner through one SNS topic. The subscription needs a
# one-time confirmation click in the email. The topic is not encrypted with
# a customer key: messages hold only event names, ARNs and alarm names.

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

# --- eu-north-1: trail, Config, network, keys --------------------------------

resource "aws_sns_topic" "alerts" {
  #checkov:skip=CKV_AWS_26:Messages hold only event names, ARNs and alarm names; see the note at the top of this file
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
  policy = data.aws_iam_policy_document.alerts_from_alarms.json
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

# --- Trail to CloudWatch Logs: sign-in, IAM, Organizations -------------------

resource "aws_cloudwatch_log_group" "trail" {
  name              = "/shipsure/cloudtrail"
  retention_in_days = 365
  kms_key_id        = aws_kms_key.state.arn
}

data "aws_iam_policy_document" "trail_to_logs_trust" {
  statement {
    actions = ["sts:AssumeRole"]
    principals {
      type        = "Service"
      identifiers = ["cloudtrail.amazonaws.com"]
    }
    condition {
      test     = "StringEquals"
      variable = "aws:SourceArn"
      values   = [local.trail_arn]
    }
  }
}

resource "aws_iam_role" "trail_to_logs" {
  name               = "shipsure-cloudtrail-to-logs"
  description        = "Lets the account trail write to its CloudWatch Logs group."
  assume_role_policy = data.aws_iam_policy_document.trail_to_logs_trust.json
}

data "aws_iam_policy_document" "trail_to_logs" {
  statement {
    actions   = ["logs:CreateLogStream", "logs:PutLogEvents"]
    resources = ["${aws_cloudwatch_log_group.trail.arn}:log-stream:*"]
  }
}

resource "aws_iam_role_policy" "trail_to_logs" {
  name   = "write-trail-log-group"
  role   = aws_iam_role.trail_to_logs.id
  policy = data.aws_iam_policy_document.trail_to_logs.json
}

locals {
  # Callers that are not the CI roles: root, IAM users, or a role session
  # whose role name does not start with shipsure-ci-.
  not_ci_filter = "($.userIdentity.type = \"Root\") || ($.userIdentity.type = \"IAMUser\") || ($.userIdentity.sessionContext.sessionIssuer.userName != \"${local.ci_role_prefix}*\")"

  trail_alarms = {
    root-sign-in = {
      description = "The root user signed in or used the account."
      pattern     = "{ $.userIdentity.type = \"Root\" && $.userIdentity.invokedBy NOT EXISTS && $.eventType != \"AwsServiceEvent\" }"
    }
    sign-in-without-mfa = {
      description = "A console sign-in without MFA."
      pattern     = "{ ($.eventName = \"ConsoleLogin\") && ($.additionalEventData.MFAUsed != \"Yes\") && ($.responseElements.ConsoleLogin = \"Success\") && ($.userIdentity.type != \"AssumedRole\") }"
    }
    iam-change-outside-ci = {
      description = "IAM users, keys, roles, policies, boundaries or identity providers changed by someone other than CI."
      pattern     = "{ ($.eventSource = \"iam.amazonaws.com\") && (($.eventName = \"Create*\") || ($.eventName = \"Delete*\") || ($.eventName = \"Attach*\") || ($.eventName = \"Detach*\") || ($.eventName = \"Put*\") || ($.eventName = \"Update*\") || ($.eventName = \"Add*\") || ($.eventName = \"SetDefaultPolicyVersion\")) && (${local.not_ci_filter}) }"
    }
    organisation-change = {
      description = "Any Organizations or Control Tower write: it would end the Free plan credits (decision 0029)."
      pattern     = "{ (($.eventSource = \"organizations.amazonaws.com\") || ($.eventSource = \"controltower.amazonaws.com\")) && ($.readOnly IS FALSE) }"
    }
  }
}

resource "aws_cloudwatch_log_metric_filter" "trail" {
  for_each = local.trail_alarms

  name           = "shipsure-${each.key}"
  log_group_name = aws_cloudwatch_log_group.trail.name
  pattern        = each.value.pattern

  metric_transformation {
    name          = each.key
    namespace     = "Shipsure/Security"
    value         = "1"
    default_value = "0"
  }
}

resource "aws_cloudwatch_metric_alarm" "trail" {
  for_each = local.trail_alarms

  alarm_name          = "shipsure-${each.key}"
  alarm_description   = each.value.description
  namespace           = "Shipsure/Security"
  metric_name         = each.key
  statistic           = "Sum"
  period              = 300
  evaluation_periods  = 1
  threshold           = 1
  comparison_operator = "GreaterThanOrEqualToThreshold"
  treat_missing_data  = "notBreaching"
  alarm_actions       = [aws_sns_topic.alerts.arn]

  depends_on = [aws_cloudwatch_log_metric_filter.trail]
}

# CloudWatch alarms publish to the topic as well as EventBridge.
data "aws_iam_policy_document" "alerts_from_alarms" {
  source_policy_documents = [data.aws_iam_policy_document.alerts.json]

  statement {
    sid       = "CloudWatchAlarmsPublish"
    actions   = ["sns:Publish"]
    resources = [aws_sns_topic.alerts.arn]
    principals {
      type        = "Service"
      identifiers = ["cloudwatch.amazonaws.com"]
    }
    condition {
      test     = "StringEquals"
      variable = "aws:SourceAccount"
      values   = [local.account]
    }
  }
}
