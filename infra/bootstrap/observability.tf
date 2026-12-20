# Observability that outlives the temporary environments (decision 0031).
#
# - `shipsure-ops-alerts`: the topic every runtime alarm notifies. It lives
#   here, not in the runtime layer, so the owner confirms the email once,
#   not after every deploy. Security alerts stay on shipsure-security-alerts.
# - Transaction Search: X-Ray stores spans sent to its OTLP endpoint in the
#   `aws/spans` log group (CloudWatch Logs prices; 1% indexed free). It needs
#   X-Ray to be allowed to write there and the segment destination set to
#   CloudWatch Logs. Reversible: set the destination back to XRay.

resource "aws_sns_topic" "ops_alerts" {
  #checkov:skip=CKV_AWS_26:Messages hold only alarm names, states and runbook links, no data
  name = "shipsure-ops-alerts"
}

data "aws_iam_policy_document" "ops_alerts" {
  statement {
    sid       = "CloudWatchAlarmsPublish"
    actions   = ["sns:Publish"]
    resources = [aws_sns_topic.ops_alerts.arn]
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

resource "aws_sns_topic_policy" "ops_alerts" {
  arn    = aws_sns_topic.ops_alerts.arn
  policy = data.aws_iam_policy_document.ops_alerts.json
}

resource "aws_sns_topic_subscription" "ops_alerts" {
  topic_arn = aws_sns_topic.ops_alerts.arn
  protocol  = "email"
  endpoint  = var.alert_email
}

data "aws_iam_policy_document" "xray_to_spans" {
  statement {
    sid     = "TransactionSearchXRayAccess"
    actions = ["logs:PutLogEvents"]
    resources = [
      "arn:${local.partition}:logs:${var.region}:${local.account}:log-group:aws/spans:*",
      "arn:${local.partition}:logs:${var.region}:${local.account}:log-group:/aws/application-signals/data:*",
    ]
    principals {
      type        = "Service"
      identifiers = ["xray.amazonaws.com"]
    }
    condition {
      test     = "ArnLike"
      variable = "aws:SourceArn"
      values   = ["arn:${local.partition}:xray:${var.region}:${local.account}:*"]
    }
    condition {
      test     = "StringEquals"
      variable = "aws:SourceAccount"
      values   = [local.account]
    }
  }
}

resource "aws_cloudwatch_log_resource_policy" "xray_to_spans" {
  policy_name     = "shipsure-transaction-search"
  policy_document = data.aws_iam_policy_document.xray_to_spans.json
}

resource "aws_xray_trace_segment_destination" "this" {
  destination = "CloudWatchLogs"
  depends_on  = [aws_cloudwatch_log_resource_policy.xray_to_spans]
}
