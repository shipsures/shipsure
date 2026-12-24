# Alarms and the dashboard (decision 0031). Alarms watch what AWS records
# anyway (load balancer, queues, ECS) and ERROR lines in the logs; AWS does
# not document alarms on OTLP metrics. Every alarm names its runbook and
# notifies shipsure-ops-alerts (infra/bootstrap), which outlives the
# environment, so the owner confirms the email once.

locals {
  ops_topic_arn = "arn:${local.partition}:sns:${local.region}:${local.account}:shipsure-ops-alerts"
  runbook_base  = "https://github.com/${var.github_repository}/blob/main/docs/runbooks/alarms.md"
  metric_ns     = "Shipsure/${var.environment}"
  jobs_queue    = "${local.prefix}-jobs"
  jobs_dlq      = "${local.prefix}-jobs-dlq"

  lb_dimension = { LoadBalancer = aws_lb.this.arn_suffix }
  tg_dimensions = merge(
    { for k in ["api", "web", "model-proxy"] : k => merge(local.lb_dimension, { TargetGroup = aws_lb_target_group.service[k].arn_suffix }) },
    { preview-proxy = { LoadBalancer = aws_lb.preview.arn_suffix, TargetGroup = aws_lb_target_group.preview.arn_suffix } },
  )

  alarms = merge(
    { for k in ["api", "web", "preview-proxy", "model-proxy"] : "${k}-5xx" => {
      description = "${k} answers with server errors (5xx)"
      namespace   = "AWS/ApplicationELB"
      metric      = "HTTPCode_Target_5XX_Count"
      dimensions  = local.tg_dimensions[k]
      statistic   = "Sum"
      extended    = null
      period      = 300
      threshold   = 5
      comparison  = "GreaterThanOrEqualToThreshold"
      missing     = "notBreaching"
      runbook     = "server-errors"
      evaluations = 1
    } },
    { for k in ["api", "web"] : "${k}-latency" => {
      description = "${k} p95 response time above 2 seconds"
      namespace   = "AWS/ApplicationELB"
      metric      = "TargetResponseTime"
      dimensions  = local.tg_dimensions[k]
      statistic   = null
      extended    = "p95"
      period      = 300
      threshold   = 2
      comparison  = "GreaterThanThreshold"
      missing     = "notBreaching"
      runbook     = "slow-responses"
      evaluations = 1
    } },
    { for k in ["api", "web", "preview-proxy", "model-proxy"] : "${k}-unhealthy" => {
      description = "${k} has a target the load balancer considers unhealthy"
      namespace   = "AWS/ApplicationELB"
      metric      = "UnHealthyHostCount"
      dimensions  = local.tg_dimensions[k]
      statistic   = "Maximum"
      extended    = null
      period      = 60
      threshold   = 1
      comparison  = "GreaterThanOrEqualToThreshold"
      missing     = "notBreaching"
      runbook     = "unhealthy-targets"
      evaluations = 10
    } },
    # Without Container Insights (it costs per task), ECS reports CPU per
    # service only while tasks run: no samples means nothing is running.
    { for k in ["api", "web", "worker", "egress-proxy", "preview-proxy", "model-proxy"] : "${k}-not-running" => {
      description = "${k} has no running task"
      namespace   = "AWS/ECS"
      metric      = "CPUUtilization"
      dimensions  = { ClusterName = aws_ecs_cluster.this.name, ServiceName = k }
      statistic   = "SampleCount"
      extended    = null
      period      = 300
      threshold   = 1
      comparison  = "LessThanThreshold"
      missing     = "breaching"
      runbook     = "service-not-running"
      evaluations = 3
    } },
    {
      "worker-dead-letters" = {
        description = "a job message ended in the dead-letter queue"
        namespace   = "AWS/SQS"
        metric      = "ApproximateNumberOfMessagesVisible"
        dimensions  = { QueueName = local.jobs_dlq }
        statistic   = "Maximum"
        extended    = null
        period      = 60
        threshold   = 1
        comparison  = "GreaterThanOrEqualToThreshold"
        missing     = "notBreaching"
        runbook     = "dead-letters"
        evaluations = 1
      }
      "worker-backlog" = {
        description = "the oldest job message waits longer than 5 minutes"
        namespace   = "AWS/SQS"
        metric      = "ApproximateAgeOfOldestMessage"
        dimensions  = { QueueName = local.jobs_queue }
        statistic   = "Maximum"
        extended    = null
        period      = 60
        threshold   = 300
        comparison  = "GreaterThanThreshold"
        missing     = "notBreaching"
        runbook     = "queue-backlog"
        evaluations = 1
      }
    },
    {
      # The hard monthly cap (decision 0033): warn at 80 %. The model proxy
      # logs the platform's spend this month on every budget check.
      "model-spend-80-percent" = {
        description = "model spend this month passed 80 % of the platform cap"
        namespace   = local.metric_ns
        metric      = "ModelPlatformSpendMicroUsd"
        dimensions  = {}
        statistic   = "Maximum"
        extended    = null
        period      = 300
        threshold   = local.model_cap_micro * 0.8
        comparison  = "GreaterThanOrEqualToThreshold"
        missing     = "notBreaching"
        runbook     = "model-spend"
        evaluations = 1
      }
      "model-bedrock-errors" = {
        description = "Bedrock answered the model proxy with server errors"
        namespace   = "AWS/Bedrock"
        metric      = "InvocationServerErrors"
        dimensions  = { ModelId = var.agent_model }
        statistic   = "Sum"
        extended    = null
        period      = 300
        threshold   = 3
        comparison  = "GreaterThanOrEqualToThreshold"
        missing     = "notBreaching"
        runbook     = "model-errors"
        evaluations = 1
      }
    },
    { for k in local.error_log_services : "${k}-errors" => {
      description = "${k} logged an ERROR line"
      namespace   = local.metric_ns
      metric      = "ErrorLogLines-${k}"
      dimensions  = {}
      statistic   = "Sum"
      extended    = null
      period      = 60
      threshold   = 1
      comparison  = "GreaterThanOrEqualToThreshold"
      missing     = "notBreaching"
      runbook     = "error-log-lines"
      evaluations = 1
    } },
  )

  # The Rust services log JSON with "level"; the collector logs JSON with a
  # lower-case level. The Next.js server's output is not structured yet.
  error_log_services = toset(["api", "worker", "egress-proxy", "preview-proxy", "model-proxy"])
}

resource "aws_cloudwatch_log_metric_filter" "errors" {
  for_each = local.error_log_services

  name           = "${local.prefix}-${each.key}-errors"
  log_group_name = aws_cloudwatch_log_group.service[each.key].name
  pattern        = "{ ($.level = \"ERROR\") || ($.level = \"error\") }"

  # One metric per service without dimensions: the alarm watches exactly
  # what the filter emits.
  metric_transformation {
    name          = "ErrorLogLines-${each.key}"
    namespace     = local.metric_ns
    value         = "1"
    default_value = "0"
    unit          = "Count"
  }
}

locals {
  model_cap_micro = tonumber(var.model_budgets.platform_usd) * 1000000
}

resource "aws_cloudwatch_log_metric_filter" "model_spend" {
  name           = "${local.prefix}-model-spend"
  log_group_name = aws_cloudwatch_log_group.service["model-proxy"].name
  pattern        = "{ $.platform_spend_usd_micro = * }"

  metric_transformation {
    name      = "ModelPlatformSpendMicroUsd"
    namespace = local.metric_ns
    value     = "$.platform_spend_usd_micro"
    unit      = "None"
  }
}

resource "aws_cloudwatch_metric_alarm" "this" {
  for_each = local.alarms

  alarm_name          = "${local.prefix}-${each.key}"
  alarm_description   = "${each.value.description}. Runbook: ${local.runbook_base}#${each.value.runbook}"
  namespace           = each.value.namespace
  metric_name         = each.value.metric
  dimensions          = each.value.dimensions
  statistic           = each.value.extended == null ? each.value.statistic : null
  extended_statistic  = each.value.extended
  period              = each.value.period
  evaluation_periods  = each.value.evaluations
  datapoints_to_alarm = each.value.evaluations
  threshold           = each.value.threshold
  comparison_operator = each.value.comparison
  treat_missing_data  = each.value.missing
  # Email only when an alarm fires. Temporary environments create fresh
  # alarms on every run, and an "OK" email per alarm per run is noise.
  alarm_actions = [local.ops_topic_arn]

  # Created after the services and destroyed before them, so starting and
  # tearing down an environment does not fire "not running".
  depends_on = [aws_cloudwatch_log_metric_filter.errors, aws_cloudwatch_log_metric_filter.model_spend, aws_ecs_service.this, aws_ecs_service.proxy]
}

resource "aws_cloudwatch_dashboard" "this" {
  dashboard_name = local.prefix
  dashboard_body = jsonencode({
    widgets = [
      {
        type = "alarm", x = 0, y = 0, width = 24, height = 4
        properties = {
          title  = "Alarms"
          alarms = [for a in aws_cloudwatch_metric_alarm.this : a.arn]
        }
      },
      {
        type = "metric", x = 0, y = 4, width = 12, height = 6
        properties = {
          title  = "Requests (rate)"
          region = local.region
          stat   = "Sum"
          period = 60
          metrics = [for k in ["api", "web", "preview-proxy", "model-proxy"] : concat(
            ["AWS/ApplicationELB", "RequestCount"],
            flatten([for n, v in local.tg_dimensions[k] : [n, v]]),
            [{ label = k }]
          )]
        }
      },
      {
        type = "metric", x = 12, y = 4, width = 12, height = 6
        properties = {
          title  = "Server errors (5xx)"
          region = local.region
          stat   = "Sum"
          period = 60
          metrics = [for k in ["api", "web", "preview-proxy", "model-proxy"] : concat(
            ["AWS/ApplicationELB", "HTTPCode_Target_5XX_Count"],
            flatten([for n, v in local.tg_dimensions[k] : [n, v]]),
            [{ label = k }]
          )]
        }
      },
      {
        type = "metric", x = 0, y = 10, width = 12, height = 6
        properties = {
          title  = "Response time p95 (seconds)"
          region = local.region
          stat   = "p95"
          period = 60
          metrics = [for k in ["api", "web", "preview-proxy", "model-proxy"] : concat(
            ["AWS/ApplicationELB", "TargetResponseTime"],
            flatten([for n, v in local.tg_dimensions[k] : [n, v]]),
            [{ label = k }]
          )]
        }
      },
      {
        type = "metric", x = 12, y = 10, width = 12, height = 6
        properties = {
          title  = "Job queue"
          region = local.region
          stat   = "Maximum"
          period = 60
          metrics = [
            ["AWS/SQS", "ApproximateNumberOfMessagesVisible", "QueueName", local.jobs_queue, { label = "waiting" }],
            ["AWS/SQS", "ApproximateNumberOfMessagesVisible", "QueueName", local.jobs_dlq, { label = "dead letters" }],
            ["AWS/SQS", "ApproximateAgeOfOldestMessage", "QueueName", local.jobs_queue, { label = "oldest (s)", yAxis = "right" }],
          ]
        }
      },
      {
        type = "log", x = 0, y = 16, width = 24, height = 6
        properties = {
          title  = "Sandboxes: started, stopped, ready time and egress refusals"
          region = local.region
          query  = "SOURCE '${aws_cloudwatch_log_group.service["worker"].name}' | SOURCE '${aws_cloudwatch_log_group.service["egress-proxy"].name}' | fields @timestamp, @logStream, message, session_id, sandbox_ready_seconds, host, verdict | filter ispresent(session_id) or verdict = 'refused' | sort @timestamp desc | limit 50"
          view   = "table"
        }
      },
      {
        type = "log", x = 0, y = 28, width = 24, height = 6
        properties = {
          title  = "Model calls: tokens, cost, refusals (decision 0045)"
          region = local.region
          query  = "SOURCE '${aws_cloudwatch_log_group.service["model-proxy"].name}' | fields @timestamp, message, session_id, workspace_id, input_tokens, output_tokens, cost_usd_micro, limit, platform_spend_usd_micro | filter message like /model/ | sort @timestamp desc | limit 50"
          view   = "table"
        }
      },
      {
        type = "log", x = 0, y = 22, width = 24, height = 6
        properties = {
          title  = "Recent ERROR lines"
          region = local.region
          query  = "SOURCE '${aws_cloudwatch_log_group.service["api"].name}' | SOURCE '${aws_cloudwatch_log_group.service["worker"].name}' | SOURCE '${aws_cloudwatch_log_group.service["egress-proxy"].name}' | SOURCE '${aws_cloudwatch_log_group.service["preview-proxy"].name}' | SOURCE '${aws_cloudwatch_log_group.service["model-proxy"].name}' | fields @timestamp, @logStream, message | filter level = 'ERROR' or level = 'error' | sort @timestamp desc | limit 50"
          view   = "table"
        }
      },
    ]
  })
}
