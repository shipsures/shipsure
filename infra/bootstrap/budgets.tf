# Cost controls (decision 0029): one monthly budget of actual usage (credits
# not counted, so the alerts show what the credits are really paying for),
# a brake that stops the deploy roles from creating costly resources at
# 100%, and a cost anomaly monitor.

resource "aws_budgets_budget" "monthly" {
  name         = "shipsure-monthly"
  budget_type  = "COST"
  limit_amount = format("%.1f", var.monthly_budget_usd)
  limit_unit   = "USD"
  time_unit    = "MONTHLY"

  cost_types {
    include_credit   = false
    include_refund   = false
    include_discount = true
    include_tax      = true
    include_support  = true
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

# --- Budget brake -----------------------------------------------------------
# Without an organisation there is no SCP to apply (decision 0029). At 100%
# AWS Budgets attaches this deny policy to every deploy role. Lifting it:
# detach shipsure-budget-brake from the roles in IAM once the cause is
# understood, and note it in CURRENT_MILESTONE.md.

resource "aws_iam_policy" "budget_brake" {
  name        = "shipsure-budget-brake"
  description = "Attached to the deploy roles by AWS Budgets at 100% of the monthly budget."
  policy      = file("${path.module}/policies/budget-brake.json")
}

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
      values   = [local.account]
    }
  }
}

data "aws_iam_policy_document" "budget_action" {
  statement {
    actions   = ["iam:AttachRolePolicy", "iam:DetachRolePolicy"]
    resources = [for r in module.deploy_role : r.role_arn]
    condition {
      test     = "ArnEquals"
      variable = "iam:PolicyARN"
      values   = [aws_iam_policy.budget_brake.arn]
    }
  }
}

resource "aws_iam_role" "budget_action" {
  name               = "shipsure-budget-action"
  description        = "Lets AWS Budgets attach the budget brake to the deploy roles."
  assume_role_policy = data.aws_iam_policy_document.budget_action_trust.json
}

resource "aws_iam_role_policy" "budget_action" {
  name   = "attach-budget-brake"
  role   = aws_iam_role.budget_action.id
  policy = data.aws_iam_policy_document.budget_action.json
}

resource "aws_budgets_budget_action" "brake" {
  budget_name        = aws_budgets_budget.monthly.name
  action_type        = "APPLY_IAM_POLICY"
  approval_model     = "AUTOMATIC"
  notification_type  = "ACTUAL"
  execution_role_arn = aws_iam_role.budget_action.arn

  action_threshold {
    action_threshold_type  = "PERCENTAGE"
    action_threshold_value = 100
  }

  definition {
    iam_action_definition {
      policy_arn = aws_iam_policy.budget_brake.arn
      roles      = [for r in module.deploy_role : split("/", r.role_arn)[1]]
    }
  }

  subscriber {
    address           = var.alert_email
    subscription_type = "EMAIL"
  }
}

# --- Cost Anomaly Detection ---------------------------------------------------

resource "aws_ce_anomaly_monitor" "services" {
  name              = "shipsure-services"
  monitor_type      = "DIMENSIONAL"
  monitor_dimension = "SERVICE"
}

resource "aws_ce_anomaly_subscription" "owner" {
  name             = "shipsure-owner"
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
