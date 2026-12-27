# ECS on Fargate (arm64): api, worker and web as services, plus a one-off
# migration task. Images are pinned by digest. Containers run as non-root
# with a read-only root filesystem and all Linux capabilities dropped. Every
# role sits under /shipsure-runtime/<environment>/ with that environment's
# runtime boundary, which the deploy role requires (infra/modules/deploy-role).

data "aws_caller_identity" "current" {}
data "aws_partition" "current" {}

locals {
  account      = data.aws_caller_identity.current.account_id
  partition    = data.aws_partition.current.partition
  role_path    = "/shipsure-runtime/${var.environment}/"
  boundary_arn = "arn:${local.partition}:iam::${local.account}:policy/shipsure-${var.environment}-runtime-boundary"
  log_groups   = toset(["api", "worker", "web", "migrate", "github-check", "egress-proxy", "preview-proxy", "model-proxy", "sandbox", "sandbox-check"])
  secret_arns  = { for k, s in aws_secretsmanager_secret.this : k => s.arn }
  db_host      = aws_db_instance.this.address
  common_db_env = [
    { name = "DB_HOST", value = local.db_host },
    { name = "DB_PORT", value = "5432" },
    { name = "DB_NAME", value = "shipsure" },
  ]
}

resource "aws_cloudwatch_log_group" "service" {
  #checkov:skip=CKV_AWS_338:Temporary environments keep test logs 7 days (decision 0025); production retention is set in Phase 4
  for_each = local.log_groups

  name              = "/shipsure/${var.environment}/${each.key}"
  retention_in_days = 7
  kms_key_id        = var.base.kms_key_arn
}

resource "aws_ecs_cluster" "this" {
  #checkov:skip=CKV_AWS_65:Container Insights costs extra; metrics come with the observability baseline (M0.9)
  name = local.prefix
}

# --- Roles ------------------------------------------------------------------

data "aws_iam_policy_document" "ecs_tasks_trust" {
  statement {
    actions = ["sts:AssumeRole"]
    principals {
      type        = "Service"
      identifiers = ["ecs-tasks.amazonaws.com"]
    }
    condition {
      test     = "StringEquals"
      variable = "aws:SourceAccount"
      values   = [local.account]
    }
  }
}

resource "aws_iam_role" "execution" {
  name                 = "${local.prefix}-execution"
  path                 = local.role_path
  permissions_boundary = local.boundary_arn
  assume_role_policy   = data.aws_iam_policy_document.ecs_tasks_trust.json
}

data "aws_iam_policy_document" "execution" {
  statement {
    sid       = "PullImages"
    actions   = ["ecr:GetAuthorizationToken"]
    resources = ["*"] #checkov:skip=CKV_AWS_356:GetAuthorizationToken has no resource-level permissions
  }

  statement {
    sid       = "PullPlatformImages"
    actions   = ["ecr:BatchCheckLayerAvailability", "ecr:BatchGetImage", "ecr:GetDownloadUrlForLayer"]
    resources = ["arn:${local.partition}:ecr:${local.region}:*:repository/shipsure-*"]
  }

  statement {
    sid       = "WriteLogs"
    actions   = ["logs:CreateLogStream", "logs:PutLogEvents"]
    resources = [for g in aws_cloudwatch_log_group.service : "${g.arn}:*"]
  }

  statement {
    sid       = "InjectSecrets"
    actions   = ["secretsmanager:GetSecretValue"]
    resources = values(local.secret_arns)
  }

  statement {
    sid       = "DecryptSecretsAndLogs"
    actions   = ["kms:Decrypt"]
    resources = [var.base.kms_key_arn]
  }
}

resource "aws_iam_role_policy" "execution" {
  name   = "pull-log-secrets"
  role   = aws_iam_role.execution.id
  policy = data.aws_iam_policy_document.execution.json
}

resource "aws_iam_role" "task" {
  for_each = toset(["api", "worker", "web", "model-proxy"])

  name                 = "${local.prefix}-${each.key}"
  path                 = local.role_path
  permissions_boundary = local.boundary_arn
  assume_role_policy   = data.aws_iam_policy_document.ecs_tasks_trust.json
}

data "aws_iam_policy_document" "worker" {
  statement {
    sid       = "JobQueue"
    actions   = ["sqs:SendMessage", "sqs:ReceiveMessage", "sqs:DeleteMessage", "sqs:ChangeMessageVisibility", "sqs:GetQueueAttributes"]
    resources = [var.base.queue_arn]
  }

  statement {
    sid       = "QueueKey"
    actions   = ["kms:Decrypt", "kms:GenerateDataKey"]
    resources = [var.base.kms_key_arn]
  }
}

resource "aws_iam_role_policy" "worker" {
  name   = "job-queue"
  role   = aws_iam_role.task["worker"].id
  policy = data.aws_iam_policy_document.worker.json
}

# The API asks the user pool whether a caller is a platform admin with an
# authenticator app, and creates tester accounts for admins (decision 0037).
# Exactly these three actions, on this environment's pool only.
data "aws_iam_policy_document" "api" {
  # The API alone reads the webhook secret, at run time (M1.5; TM-014).
  dynamic "statement" {
    for_each = contains(keys(var.base.github_secret_arns), "github-webhook") ? [var.base.github_secret_arns["github-webhook"]] : []
    content {
      sid       = "GitHubWebhookSecret"
      actions   = ["secretsmanager:GetSecretValue", "kms:Decrypt"]
      resources = [statement.value, var.base.kms_key_arn]
    }
  }

  statement {
    sid = "TesterAccounts"
    actions = [
      "cognito-idp:AdminCreateUser",
      "cognito-idp:AdminGetUser",
      "cognito-idp:AdminListGroupsForUser",
    ]
    resources = ["arn:${local.partition}:cognito-idp:${local.region}:${local.account}:userpool/${var.base.user_pool_id}"]
  }
}

# The worker alone reads the GitHub App key, at run time (M1.5; TM-048).
data "aws_iam_policy_document" "worker_github" {
  count = contains(keys(var.base.github_secret_arns), "github-app") ? 1 : 0

  statement {
    sid       = "GitHubAppKey"
    actions   = ["secretsmanager:GetSecretValue"]
    resources = [var.base.github_secret_arns["github-app"]]
  }
}

resource "aws_iam_role_policy" "worker_github" {
  count  = length(data.aws_iam_policy_document.worker_github)
  name   = "github-app-key"
  role   = aws_iam_role.task["worker"].id
  policy = data.aws_iam_policy_document.worker_github[0].json
}

# The model proxy alone calls models: Converse and ConverseStream on the
# allowed foundation models in this region, nothing else (decision 0045 §1).
# The runtime boundary allows the same models only; the deploy checks with
# the IAM policy simulator that another model or region is denied.
data "aws_iam_policy_document" "model_proxy" {
  statement {
    sid       = "CallTheAllowedModels"
    actions   = ["bedrock:InvokeModel", "bedrock:InvokeModelWithResponseStream"]
    resources = [for m in keys(var.models) : "arn:${local.partition}:bedrock:${local.region}::foundation-model/${m}"]
  }
}

resource "aws_iam_role_policy" "model_proxy" {
  name   = "allowed-models"
  role   = aws_iam_role.task["model-proxy"].id
  policy = data.aws_iam_policy_document.model_proxy.json
}

resource "aws_iam_role_policy" "api" {
  name   = "tester-accounts"
  role   = aws_iam_role.task["api"].id
  policy = data.aws_iam_policy_document.api.json
}

# Traces and metrics, signed by the collector sidecar with the task role
# (decision 0031). X-Ray writes have no resource-level permissions; the
# CloudWatch OTLP endpoint checks PutMetricData against its dataset.
data "aws_iam_policy_document" "telemetry" {
  #checkov:skip=CKV_AWS_356:xray:PutTraceSegments and PutTelemetryRecords have no resource-level permissions
  statement {
    sid       = "Traces"
    actions   = ["xray:PutTraceSegments", "xray:PutTelemetryRecords"]
    resources = ["*"]
  }

  statement {
    sid       = "OtlpMetrics"
    actions   = ["cloudwatch:PutMetricData"]
    resources = ["arn:${local.partition}:cloudwatch:${local.region}:${local.account}:dataset/*"]
  }
}

resource "aws_iam_role_policy" "telemetry" {
  for_each = aws_iam_role.task

  name   = "telemetry"
  role   = each.value.id
  policy = data.aws_iam_policy_document.telemetry.json
}

# --- Task definitions --------------------------------------------------------

locals {
  hardening = {
    readonlyRootFilesystem = true
    user                   = "65532:65532"
    privileged             = false
    linuxParameters        = { capabilities = { drop = ["ALL"] }, initProcessEnabled = false }
  }

  # Every service sends traces and metrics to its collector sidecar on the
  # task's loopback (decision 0031).
  otel_env = [{ name = "OTEL_EXPORTER_OTLP_ENDPOINT", value = "http://127.0.0.1:4318" }]

  # The collector is not essential: if it stops, the service keeps serving
  # and only telemetry is lost.
  collector = merge(local.hardening, {
    name        = "collector"
    image       = var.images.collector
    essential   = false
    environment = [{ name = "AWS_REGION", value = local.region }]
  })

  containers = {
    api = merge(local.hardening, {
      name         = "api"
      image        = var.images.api
      essential    = true
      portMappings = [{ containerPort = 8080, protocol = "tcp" }]
      environment = concat(local.common_db_env, [
        { name = "BIND_ADDR", value = "0.0.0.0:8080" },
        { name = "DB_USER", value = "shipsure_app" },
        { name = "COGNITO_ISSUER", value = var.base.user_pool_issuer },
        { name = "COGNITO_CLIENT_ID", value = aws_cognito_user_pool_client.web.id },
        { name = "COGNITO_DOMAIN", value = var.base.cognito_domain },
        { name = "PUBLIC_ORIGIN", value = local.public_origin },
        { name = "AWS_REGION", value = local.region },
        { name = "GITHUB_WEBHOOK_SECRET_ID", value = lookup(var.base.github_secret_arns, "github-webhook", "") },
        { name = "PREVIEW_ORIGIN", value = local.preview_origin },
      ], local.otel_env)
      secrets = [
        { name = "DB_PASSWORD", valueFrom = local.secret_arns["db-app"] },
        { name = "COGNITO_CLIENT_SECRET", valueFrom = local.secret_arns["cognito-client"] },
        { name = "PREVIEW_KEY", valueFrom = local.secret_arns["preview-key"] },
      ]
      healthCheck = { command = ["/usr/local/bin/shipsure-api", "healthcheck"], interval = 30, timeout = 5, retries = 3, startPeriod = 10 }
    })

    worker = merge(local.hardening, {
      name         = "worker"
      image        = var.images.worker
      essential    = true
      portMappings = [{ containerPort = 8081, protocol = "tcp" }]
      environment = concat(local.common_db_env, [
        { name = "DB_USER", value = "shipsure_app" },
        { name = "QUEUE_URL", value = var.base.queue_url },
        { name = "AWS_REGION", value = local.region },
        { name = "GITHUB_ORG", value = var.github_org },
        { name = "GITHUB_APP_SECRET", value = lookup(var.base.github_secret_arns, "github-app", "") },
        { name = "TEMPLATES_DIR", value = "/usr/share/shipsure/templates" },
        { name = "ENVIRONMENT", value = var.environment },
        # Builder sandboxes (decision 0041).
        { name = "SANDBOX_CLUSTER", value = aws_ecs_cluster.sandbox.name },
        { name = "SANDBOX_TASK_DEFINITION", value = aws_ecs_task_definition.sandbox.arn_without_revision },
        { name = "SANDBOX_SUBNETS", value = join(",", local.sandbox_subnets) },
        { name = "SANDBOX_SECURITY_GROUP", value = aws_security_group.sandbox.id },
      ], local.otel_env)
      secrets = [
        { name = "DB_PASSWORD", valueFrom = local.secret_arns["db-app"] },
        # Signs sandboxes' model-proxy credentials (decision 0045 §3).
        { name = "MODEL_KEY", valueFrom = local.secret_arns["model-key"] },
      ]
      healthCheck = { command = ["/usr/local/bin/shipsure-worker", "healthcheck"], interval = 30, timeout = 5, retries = 3, startPeriod = 10 }
    })

    model-proxy = merge(local.hardening, {
      name         = "model-proxy"
      image        = var.images.model_proxy
      essential    = true
      portMappings = [{ containerPort = 8080, protocol = "tcp" }]
      environment = concat(local.common_db_env, [
        { name = "BIND_ADDR", value = "0.0.0.0:8080" },
        { name = "DB_USER", value = "shipsure_app" },
        { name = "AWS_REGION", value = local.region },
        { name = "MODEL_PROXY_HOST", value = local.model_host },
        { name = "MODEL_ID", value = var.agent_model },
        { name = "ALLOWED_MODELS", value = join(",", keys(var.models)) },
        { name = "MODEL_PRICE_INPUT_USD", value = var.models[var.agent_model].input_usd_per_million },
        { name = "MODEL_PRICE_OUTPUT_USD", value = var.models[var.agent_model].output_usd_per_million },
        { name = "BUDGET_SESSION_USD", value = var.model_budgets.session_usd },
        { name = "BUDGET_WORKSPACE_USD", value = var.model_budgets.workspace_usd },
        { name = "BUDGET_PLATFORM_USD", value = var.model_budgets.platform_usd },
        { name = "MAX_OUTPUT_TOKENS", value = "4096" }, # under the 60-second idle limits (apps/agent-runner/src/agent.ts)
        { name = "MAX_INPUT_TEXT_BYTES", value = "409600" },
        { name = "WORKER_GIT_TOKEN_URL", value = "http://${aws_lb.this.dns_name}:8081/internal/git-token" },
      ], local.otel_env)
      secrets = [
        { name = "DB_PASSWORD", valueFrom = local.secret_arns["db-app"] },
        { name = "MODEL_KEY", valueFrom = local.secret_arns["model-key"] },
      ]
      healthCheck = { command = ["/usr/local/bin/shipsure-model-proxy", "healthcheck"], interval = 30, timeout = 5, retries = 3, startPeriod = 10 }
    })

    migrate = merge(local.hardening, {
      name        = "migrate"
      image       = var.images.worker
      essential   = true
      command     = ["migrate"]
      environment = concat(local.common_db_env, [{ name = "DB_USER", value = "shipsure_admin" }])
      secrets = [
        { name = "DB_PASSWORD", valueFrom = local.secret_arns["db-master"] },
        { name = "APP_DB_PASSWORD", valueFrom = local.secret_arns["db-app"] },
      ]
    })

    # The deploy's check against the real apps organisation (M1.5): the
    # worker image and role, no database.
    github-check = merge(local.hardening, {
      name      = "github-check"
      image     = var.images.worker
      essential = true
      command   = ["github-check"]
      environment = [
        { name = "AWS_REGION", value = local.region },
        { name = "ENVIRONMENT", value = var.environment },
        { name = "GITHUB_ORG", value = var.github_org },
        { name = "GITHUB_APP_SECRET", value = lookup(var.base.github_secret_arns, "github-app", "") },
        { name = "TEMPLATES_DIR", value = "/usr/share/shipsure/templates" },
      ]
    })

    web = merge(local.hardening, {
      name         = "web"
      image        = var.images.web
      essential    = true
      portMappings = [{ containerPort = 3000, protocol = "tcp" }]
      environment = concat([
        { name = "API_INTERNAL_URL", value = "http://${aws_lb.this.dns_name}" },
        # Allowed as a form-action target so sign-out can reach Cognito's /logout.
        { name = "COGNITO_DOMAIN", value = var.base.cognito_domain },
        # The builder frames previews from here (frame-src; decision 0043).
        { name = "PREVIEW_ORIGIN", value = local.preview_origin },
        # Fargate sets HOSTNAME to the task's own name, and the Next.js
        # server listens only on that address; the container health check
        # calls 127.0.0.1, so listen on every address as the image intends.
        { name = "HOSTNAME", value = "0.0.0.0" },
      ], local.otel_env)
      healthCheck = { command = ["/usr/local/bin/node", "-e", "fetch('http://127.0.0.1:3000/healthz').then(r=>process.exit(r.ok?0:1),()=>process.exit(1))"], interval = 30, timeout = 5, retries = 3, startPeriod = 10 }
    })
  }

  task_role = { api = "api", worker = "worker", migrate = "worker", github-check = "worker", web = "web", model-proxy = "model-proxy" }
  # Long-running services get the collector sidecar; the one-off migration
  # task does not.
  with_collector = toset(["api", "worker", "web", "model-proxy"])
}

resource "aws_ecs_task_definition" "this" {
  for_each = local.containers

  family                   = "${local.prefix}-${each.key}"
  requires_compatibilities = ["FARGATE"]
  network_mode             = "awsvpc"
  cpu                      = 256
  memory                   = 512
  execution_role_arn       = aws_iam_role.execution.arn
  task_role_arn            = aws_iam_role.task[local.task_role[each.key]].arn

  runtime_platform {
    operating_system_family = "LINUX"
    cpu_architecture        = "ARM64"
  }

  container_definitions = jsonencode([
    for c in concat([each.value], contains(local.with_collector, each.key) ? [local.collector] : []) :
    merge(c, {
      logConfiguration = {
        logDriver = "awslogs"
        options = {
          awslogs-group         = aws_cloudwatch_log_group.service[each.key].name
          awslogs-region        = local.region
          awslogs-stream-prefix = each.key
        }
      }
    })
  ])
}

# --- Services ---------------------------------------------------------------

locals {
  services = {
    api = { port = 8080, target_group = aws_lb_target_group.service["api"].arn }
    web = { port = 3000, target_group = aws_lb_target_group.service["web"].arn }
    # The worker's internal port answers git tokens (decision 0045 §3).
    worker      = { port = 8081, target_group = aws_lb_target_group.service["worker"].arn }
    model-proxy = { port = 8080, target_group = aws_lb_target_group.service["model-proxy"].arn }
  }
}

resource "aws_ecs_service" "this" {
  for_each = local.services

  name                              = each.key
  cluster                           = aws_ecs_cluster.this.id
  task_definition                   = aws_ecs_task_definition.this[each.key].arn
  desired_count                     = 1
  launch_type                       = "FARGATE"
  platform_version                  = "LATEST"
  health_check_grace_period_seconds = each.value.port > 0 ? 60 : null
  enable_execute_command            = false
  propagate_tags                    = "SERVICE"

  network_configuration {
    subnets          = local.private_subnets
    security_groups  = [local.task_sgs[each.key]]
    assign_public_ip = false
  }

  deployment_circuit_breaker {
    enable   = true
    rollback = true
  }

  dynamic "load_balancer" {
    for_each = each.value.port > 0 ? [1] : []
    content {
      target_group_arn = each.value.target_group
      container_name   = each.key
      container_port   = each.value.port
    }
  }

  depends_on = [aws_lb_listener.http, aws_lb_listener_rule.api, aws_lb_listener_rule.model_proxy, aws_lb_listener.internal, aws_lb_listener_rule.git_tokens, aws_vpc_endpoint.interface, aws_route.private_egress]
}
