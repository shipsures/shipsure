# Cost controls (decision 0013, docs/phases/phase-0-cost.md):
# organisation and per-account budgets that measure real usage (credits not
# counted), a budget action that applies the brake SCP to the Platform OU at
# 100%, and the AWS-created anomaly monitor, imported.

locals {
  budget_cost_types = {
    include_credit   = false
    include_refund   = false
    include_discount = true
    include_tax      = true
    include_support  = true
  }
}

resource "aws_budgets_budget" "org" {
  name         = "shipsure-org-monthly"
  budget_type  = "COST"
  limit_amount = format("%.1f", var.monthly_budget_usd)
  limit_unit   = "USD"
  time_unit    = "MONTHLY"

  cost_types {
    include_credit   = local.budget_cost_types.include_credit
    include_refund   = local.budget_cost_types.include_refund
    include_discount = local.budget_cost_types.include_discount
    include_tax      = local.budget_cost_types.include_tax
    include_support  = local.budget_cost_types.include_support
  }

  dynamic "notification" {
    for_each = [50, 80, 100]
    content {
      comparison_operator        = "GREATER_THAN"
      threshold                  = notification.value
      threshold_type             = "PERCENTAGE"
      notification_type          = "ACTUAL"
      subscriber_email_addresses = [var.alert_email]
    }
  }

  notification {
    comparison_operator        = "GREATER_THAN"
    threshold                  = 100
    threshold_type             = "PERCENTAGE"
    notification_type          = "FORECASTED"
    subscriber_email_addresses = [var.alert_email]
  }
}

resource "aws_budgets_budget" "account" {
  for_each = var.account_budgets_usd

  name         = "shipsure-${replace(each.key, "_", "-")}-monthly"
  budget_type  = "COST"
  limit_amount = format("%.1f", each.value)
  limit_unit   = "USD"
  time_unit    = "MONTHLY"

  cost_filter {
    name   = "LinkedAccount"
    values = [var.account_ids[each.key]]
  }

  cost_types {
    include_credit   = local.budget_cost_types.include_credit
    include_refund   = local.budget_cost_types.include_refund
    include_discount = local.budget_cost_types.include_discount
    include_tax      = local.budget_cost_types.include_tax
    include_support  = local.budget_cost_types.include_support
  }

  dynamic "notification" {
    for_each = [80, 100]
    content {
      comparison_operator        = "GREATER_THAN"
      threshold                  = notification.value
      threshold_type             = "PERCENTAGE"
      notification_type          = "ACTUAL"
      subscriber_email_addresses = [var.alert_email]
    }
  }
}

# --- Budget brake ---------------------------------------------------------

data "aws_iam_policy_document" "budget_action_trust" {
  statement {
    actions = ["sts:AssumeRole"]
    principals {
      type        = "Service"
      identifiers = ["budgets.amazonaws.com"]
    }
    condition {
      test     = "StringEquals"
      variable = "aws:SourceAccount"
      values   = [var.account_ids.management]
    }
  }
}

data "aws_iam_policy_document" "budget_action" {
  statement {
    actions   = ["organizations:AttachPolicy", "organizations:DetachPolicy"]
    resources = [aws_organizations_policy.budget_brake.arn, local.ou["Platform"].arn]
  }

  statement {
    actions   = ["organizations:DescribePolicy", "organizations:ListTargetsForPolicy", "organizations:DescribeOrganizationalUnit"]
    resources = [aws_organizations_policy.budget_brake.arn, local.ou["Platform"].arn]
  }
}

resource "aws_iam_role" "budget_action" {
  name               = "shipsure-budget-brake"
  description        = "Lets AWS Budgets attach the budget-brake SCP to the Platform OU."
  assume_role_policy = data.aws_iam_policy_document.budget_action_trust.json
}

resource "aws_iam_role_policy" "budget_action" {
  name   = "attach-budget-brake"
  role   = aws_iam_role.budget_action.id
  policy = data.aws_iam_policy_document.budget_action.json
}

resource "aws_budgets_budget_action" "brake" {
  budget_name        = aws_budgets_budget.org.name
  action_type        = "APPLY_SCP_POLICY"
  approval_model     = "AUTOMATIC"
  notification_type  = "ACTUAL"
  execution_role_arn = aws_iam_role.budget_action.arn

  action_threshold {
    action_threshold_type  = "PERCENTAGE"
    action_threshold_value = 100
  }

  definition {
    scp_action_definition {
      policy_id  = aws_organizations_policy.budget_brake.id
      target_ids = [local.ou["Platform"].id]
    }
  }

  subscriber {
    address           = var.alert_email
    subscription_type = "EMAIL"
  }
}

# --- Cost Anomaly Detection (created by AWS, imported) ---------------------

import {
  to = aws_ce_anomaly_monitor.services
  id = var.anomaly_monitor_arn
}

resource "aws_ce_anomaly_monitor" "services" {
  name              = "Default-Services-Monitor"
  monitor_type      = "DIMENSIONAL"
  monitor_dimension = "SERVICE"
}

import {
  to = aws_ce_anomaly_subscription.owner
  id = var.anomaly_subscription_arn
}

resource "aws_ce_anomaly_subscription" "owner" {
  name             = "Default-Services-Subscription"
  frequency        = "DAILY"
  monitor_arn_list = [aws_ce_anomaly_monitor.services.arn]

  subscriber {
    type    = "EMAIL"
    address = var.alert_email
  }

  threshold_expression {
    dimension {
      key           = "ANOMALY_TOTAL_IMPACT_ABSOLUTE"
      match_options = ["GREATER_THAN_OR_EQUAL"]
      values        = [tostring(var.anomaly_alert_threshold_usd)]
    }
  }
}
