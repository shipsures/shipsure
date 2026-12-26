# Builder sandboxes, the egress proxy and the preview proxy (decisions 0034
# and 0041). The sandbox VPC comes from the bootstrap and has no route to
# the platform VPC. Sandbox tasks run in its `sandbox` subnets, which have no
# route out: they reach registries and GitHub only through the egress proxy,
# and AWS only through the endpoints below. Sandboxes have no task role.

data "aws_vpc" "sandbox" {
  tags = { Name = "shipsure-${var.environment}-sandbox" }
}

data "aws_subnets" "sandbox_tier" {
  for_each = toset(["sandbox-public", "sandbox"])
  filter {
    name   = "vpc-id"
    values = [data.aws_vpc.sandbox.id]
  }
  tags = { tier = each.key }
}

data "aws_subnet" "sandbox" {
  for_each = toset(data.aws_subnets.sandbox_tier["sandbox"].ids)
  id       = each.value
}

locals {
  sandbox_prefix         = "${local.prefix}-sandbox"
  sandbox_public_subnets = sort(data.aws_subnets.sandbox_tier["sandbox-public"].ids)
  sandbox_subnets        = sort(data.aws_subnets.sandbox_tier["sandbox"].ids)
  sandbox_cidrs          = sort([for s in data.aws_subnet.sandbox : s.cidr_block])
  egress_proxy_url       = "http://${aws_lb.egress.dns_name}:3128"
  preview_origin         = "https://${aws_cloudfront_distribution.preview.domain_name}"
  # Allow-list v1 (decision 0041). Exact names, or ".suffix" for a domain
  # and its subdomains. DNS Firewall answers for the same names.
  # The model proxy's host joins it (decision 0045 §2).
  egress_allow_hosts = ["github.com", "codeload.github.com", "index.crates.io", "static.crates.io", "registry.npmjs.org", local.model_host]
  # Preview ports the proxy accepts: Next.js and Vite development servers.
  preview_ports = { server = 3000, static = 5173 }
}

# --- Security groups ---------------------------------------------------------

resource "aws_security_group" "sandbox" {
  #checkov:skip=CKV2_AWS_5:Attached at run time: the worker starts each sandbox with it (RunTask) and the deploy's probe task uses it (decision 0041)
  name        = "${local.sandbox_prefix}-tasks"
  description = "Builder sandboxes: out only to the egress proxy, endpoints and S3; in only from the preview proxy"
  vpc_id      = data.aws_vpc.sandbox.id
}

resource "aws_security_group" "sandbox_endpoints" {
  name        = "${local.sandbox_prefix}-endpoints"
  description = "Interface endpoints in the sandbox VPC: HTTPS from sandboxes"
  vpc_id      = data.aws_vpc.sandbox.id
}

resource "aws_security_group" "egress_lb" {
  name        = "${local.sandbox_prefix}-egress-lb"
  description = "Egress proxy load balancer: only from sandboxes"
  vpc_id      = data.aws_vpc.sandbox.id
}

resource "aws_security_group" "egress_proxy" {
  name        = "${local.sandbox_prefix}-egress-proxy"
  description = "Egress proxy tasks: in from their load balancer, out HTTPS"
  vpc_id      = data.aws_vpc.sandbox.id
}

resource "aws_security_group" "preview_alb" {
  name        = "${local.sandbox_prefix}-preview-alb"
  description = "Preview load balancer: HTTP from the CloudFront VPC origin"
  vpc_id      = data.aws_vpc.sandbox.id
}

resource "aws_security_group" "preview_proxy" {
  name        = "${local.sandbox_prefix}-preview-proxy"
  description = "Preview proxy tasks: in from the preview load balancer; out to sandboxes and HTTPS"
  vpc_id      = data.aws_vpc.sandbox.id
}

resource "aws_vpc_security_group_egress_rule" "sandbox_to_proxy" {
  security_group_id            = aws_security_group.sandbox.id
  description                  = "the egress proxy (allow-listed HTTPS only)"
  ip_protocol                  = "tcp"
  from_port                    = 3128
  to_port                      = 3128
  referenced_security_group_id = aws_security_group.egress_lb.id
}

resource "aws_vpc_security_group_egress_rule" "sandbox_to_endpoints" {
  security_group_id            = aws_security_group.sandbox.id
  description                  = "image pull and logs endpoints"
  ip_protocol                  = "tcp"
  from_port                    = 443
  to_port                      = 443
  referenced_security_group_id = aws_security_group.sandbox_endpoints.id
}

data "aws_ec2_managed_prefix_list" "s3" {
  name = "com.amazonaws.${local.region}.s3"
}

resource "aws_vpc_security_group_egress_rule" "sandbox_to_s3" {
  security_group_id = aws_security_group.sandbox.id
  description       = "image layers through the S3 gateway endpoint"
  ip_protocol       = "tcp"
  from_port         = 443
  to_port           = 443
  prefix_list_id    = data.aws_ec2_managed_prefix_list.s3.id
}

resource "aws_vpc_security_group_ingress_rule" "sandbox_from_preview" {
  for_each = local.preview_ports

  security_group_id            = aws_security_group.sandbox.id
  description                  = "preview proxy to the ${each.key} development server"
  ip_protocol                  = "tcp"
  from_port                    = each.value
  to_port                      = each.value
  referenced_security_group_id = aws_security_group.preview_proxy.id
}

# The endpoints' private DNS names apply to the whole sandbox VPC, so the
# proxies in the public subnets reach ECR and CloudWatch Logs through them
# too (image pull, log streams).
resource "aws_vpc_security_group_ingress_rule" "sandbox_endpoints_from" {
  for_each = {
    sandboxes     = aws_security_group.sandbox.id
    egress-proxy  = aws_security_group.egress_proxy.id
    preview-proxy = aws_security_group.preview_proxy.id
  }

  security_group_id            = aws_security_group.sandbox_endpoints.id
  description                  = "from ${each.key}"
  ip_protocol                  = "tcp"
  from_port                    = 443
  to_port                      = 443
  referenced_security_group_id = each.value
}

resource "aws_vpc_security_group_ingress_rule" "egress_lb_from_sandbox" {
  security_group_id            = aws_security_group.egress_lb.id
  description                  = "from sandboxes"
  ip_protocol                  = "tcp"
  from_port                    = 3128
  to_port                      = 3128
  referenced_security_group_id = aws_security_group.sandbox.id
}

resource "aws_vpc_security_group_egress_rule" "egress_lb_to_proxy" {
  security_group_id            = aws_security_group.egress_lb.id
  description                  = "to egress proxy tasks"
  ip_protocol                  = "tcp"
  from_port                    = 3128
  to_port                      = 3128
  referenced_security_group_id = aws_security_group.egress_proxy.id
}

resource "aws_vpc_security_group_ingress_rule" "egress_proxy_from_lb" {
  security_group_id            = aws_security_group.egress_proxy.id
  description                  = "from its load balancer (tunnels and health checks)"
  ip_protocol                  = "tcp"
  from_port                    = 3128
  to_port                      = 3128
  referenced_security_group_id = aws_security_group.egress_lb.id
}

resource "aws_vpc_security_group_egress_rule" "proxies_https" {
  for_each = { egress = aws_security_group.egress_proxy.id, preview = aws_security_group.preview_proxy.id }

  security_group_id = each.value
  description       = each.key == "egress" ? "allow-listed registries and GitHub (checked by the proxy), image pull, logs" : "ECS (find the task of a session), image pull, logs, telemetry"
  ip_protocol       = "tcp"
  from_port         = 443
  to_port           = 443
  cidr_ipv4         = "0.0.0.0/0"
}

resource "aws_vpc_security_group_ingress_rule" "preview_alb_from_cloudfront" {
  #checkov:skip=CKV_AWS_260:Source is CloudFront's origin-facing prefix list, not 0.0.0.0/0
  security_group_id = aws_security_group.preview_alb.id
  description       = "CloudFront VPC origin (decision 0026: HTTP inside the VPC until the domain exists)"
  ip_protocol       = "tcp"
  from_port         = 80
  to_port           = 80
  prefix_list_id    = data.aws_ec2_managed_prefix_list.cloudfront.id
}

resource "aws_vpc_security_group_egress_rule" "preview_alb_to_proxy" {
  security_group_id            = aws_security_group.preview_alb.id
  description                  = "to preview proxy tasks"
  ip_protocol                  = "tcp"
  from_port                    = 8080
  to_port                      = 8080
  referenced_security_group_id = aws_security_group.preview_proxy.id
}

resource "aws_vpc_security_group_ingress_rule" "preview_proxy_from_alb" {
  security_group_id            = aws_security_group.preview_proxy.id
  description                  = "from the preview load balancer"
  ip_protocol                  = "tcp"
  from_port                    = 8080
  to_port                      = 8080
  referenced_security_group_id = aws_security_group.preview_alb.id
}

resource "aws_vpc_security_group_egress_rule" "preview_proxy_to_sandbox" {
  for_each = local.preview_ports

  security_group_id            = aws_security_group.preview_proxy.id
  description                  = "to the sandbox ${each.key} development server"
  ip_protocol                  = "tcp"
  from_port                    = each.value
  to_port                      = each.value
  referenced_security_group_id = aws_security_group.sandbox.id
}

# --- Endpoints for sandboxes (one AZ, as in the platform VPC) ---------------

resource "aws_vpc_endpoint" "sandbox" {
  for_each = toset(["ecr.api", "ecr.dkr", "logs"])

  vpc_id              = data.aws_vpc.sandbox.id
  service_name        = "com.amazonaws.${local.region}.${each.key}"
  vpc_endpoint_type   = "Interface"
  subnet_ids          = [local.sandbox_subnets[0]]
  security_group_ids  = [aws_security_group.sandbox_endpoints.id]
  private_dns_enabled = true
  tags                = { Name = "${local.sandbox_prefix}-${each.key}" }
}

# --- DNS Firewall: names outside the allow-list get NXDOMAIN ----------------

resource "aws_route53_resolver_firewall_domain_list" "allow" {
  name    = "${local.sandbox_prefix}-allow"
  domains = concat(local.egress_allow_hosts, ["amazonaws.com", "*.amazonaws.com"])
}

resource "aws_route53_resolver_firewall_domain_list" "everything" {
  name    = "${local.sandbox_prefix}-everything"
  domains = ["*"]
}

resource "aws_route53_resolver_firewall_rule_group" "sandbox" {
  name = local.sandbox_prefix
}

resource "aws_route53_resolver_firewall_rule" "allow" {
  name   = "allow-list"
  action = "ALLOW"
  # Registries sit behind CDN aliases (index.crates.io is a CNAME to
  # CloudFront). An allowed name's alias chain is trusted; names asked for
  # directly must still be on the list.
  firewall_domain_redirection_action = "TRUST_REDIRECTION_DOMAIN"
  firewall_domain_list_id            = aws_route53_resolver_firewall_domain_list.allow.id
  firewall_rule_group_id             = aws_route53_resolver_firewall_rule_group.sandbox.id
  priority                           = 100
}

resource "aws_route53_resolver_firewall_rule" "block" {
  name                    = "everything-else"
  action                  = "BLOCK"
  block_response          = "NXDOMAIN"
  firewall_domain_list_id = aws_route53_resolver_firewall_domain_list.everything.id
  firewall_rule_group_id  = aws_route53_resolver_firewall_rule_group.sandbox.id
  priority                = 200
}

resource "aws_route53_resolver_firewall_rule_group_association" "sandbox" {
  name                   = local.sandbox_prefix
  firewall_rule_group_id = aws_route53_resolver_firewall_rule_group.sandbox.id
  vpc_id                 = data.aws_vpc.sandbox.id
  priority               = 101
  mutation_protection    = "DISABLED"
  depends_on             = [aws_route53_resolver_firewall_rule.allow, aws_route53_resolver_firewall_rule.block]
}

# --- Cluster and roles -------------------------------------------------------

resource "aws_ecs_cluster" "sandbox" {
  #checkov:skip=CKV_AWS_65:Container Insights costs extra; the worker reports sandbox counts and start times
  name = local.sandbox_prefix
}

# Sandboxes have no task role. Their execution role pulls only the sandbox
# image and writes only the sandbox log groups.
resource "aws_iam_role" "sandbox_execution" {
  name                 = "${local.sandbox_prefix}-execution"
  path                 = local.role_path
  permissions_boundary = local.boundary_arn
  assume_role_policy   = data.aws_iam_policy_document.ecs_tasks_trust.json
}

data "aws_iam_policy_document" "sandbox_execution" {
  statement {
    sid       = "EcrToken"
    actions   = ["ecr:GetAuthorizationToken"]
    resources = ["*"] #checkov:skip=CKV_AWS_356:GetAuthorizationToken has no resource-level permissions
  }
  statement {
    sid       = "PullTheSandboxImage"
    actions   = ["ecr:BatchCheckLayerAvailability", "ecr:BatchGetImage", "ecr:GetDownloadUrlForLayer"]
    resources = ["arn:${local.partition}:ecr:${local.region}:*:repository/shipsure-sandbox"]
  }
  statement {
    sid       = "WriteSandboxLogs"
    actions   = ["logs:CreateLogStream", "logs:PutLogEvents"]
    resources = [for k in ["sandbox", "sandbox-check"] : "${aws_cloudwatch_log_group.service[k].arn}:*"]
  }
  statement {
    sid       = "LogKey"
    actions   = ["kms:GenerateDataKey", "kms:Decrypt"]
    resources = [var.base.kms_key_arn]
  }
}

resource "aws_iam_role_policy" "sandbox_execution" {
  name   = "pull-sandbox-image-and-log"
  role   = aws_iam_role.sandbox_execution.id
  policy = data.aws_iam_policy_document.sandbox_execution.json
}

resource "aws_iam_role" "proxy" {
  for_each = toset(["egress-proxy", "preview-proxy"])

  name                 = "${local.prefix}-${each.key}"
  path                 = local.role_path
  permissions_boundary = local.boundary_arn
  assume_role_policy   = data.aws_iam_policy_document.ecs_tasks_trust.json
}

resource "aws_iam_role_policy" "proxy_telemetry" {
  for_each = aws_iam_role.proxy

  name   = "telemetry"
  role   = each.value.id
  policy = data.aws_iam_policy_document.telemetry.json
}

# The preview proxy finds a session's running task, and nothing else.
data "aws_iam_policy_document" "preview_proxy" {
  statement {
    sid       = "ListSandboxTasks"
    actions   = ["ecs:ListTasks"]
    resources = ["arn:${local.partition}:ecs:${local.region}:${local.account}:container-instance/${local.sandbox_prefix}/*"]
    condition {
      test     = "ArnEquals"
      variable = "ecs:cluster"
      values   = [aws_ecs_cluster.sandbox.arn]
    }
  }
  statement {
    sid       = "DescribeSandboxTasks"
    actions   = ["ecs:DescribeTasks"]
    resources = ["arn:${local.partition}:ecs:${local.region}:${local.account}:task/${local.sandbox_prefix}/*"]
  }
}

resource "aws_iam_role_policy" "preview_proxy" {
  name   = "find-sandboxes"
  role   = aws_iam_role.proxy["preview-proxy"].id
  policy = data.aws_iam_policy_document.preview_proxy.json
}

# The worker starts, watches and stops sandboxes (decision 0041).
data "aws_iam_policy_document" "worker_sandboxes" {
  statement {
    sid       = "StartSandboxes"
    actions   = ["ecs:RunTask"]
    resources = ["${aws_ecs_task_definition.sandbox.arn_without_revision}:*"]
    condition {
      test     = "ArnEquals"
      variable = "ecs:cluster"
      values   = [aws_ecs_cluster.sandbox.arn]
    }
  }
  statement {
    sid       = "ManageSandboxTasks"
    actions   = ["ecs:StopTask", "ecs:DescribeTasks", "ecs:TagResource"]
    resources = ["arn:${local.partition}:ecs:${local.region}:${local.account}:task/${local.sandbox_prefix}/*"]
  }
  statement {
    sid       = "ListSandboxTasks"
    actions   = ["ecs:ListTasks"]
    resources = ["arn:${local.partition}:ecs:${local.region}:${local.account}:container-instance/${local.sandbox_prefix}/*"]
    condition {
      test     = "ArnEquals"
      variable = "ecs:cluster"
      values   = [aws_ecs_cluster.sandbox.arn]
    }
  }
  statement {
    sid       = "PassTheSandboxExecutionRole"
    actions   = ["iam:PassRole"]
    resources = [aws_iam_role.sandbox_execution.arn]
    condition {
      test     = "StringEquals"
      variable = "iam:PassedToService"
      values   = ["ecs-tasks.amazonaws.com"]
    }
  }
}

resource "aws_iam_role_policy" "worker_sandboxes" {
  name   = "sandboxes"
  role   = aws_iam_role.task["worker"].id
  policy = data.aws_iam_policy_document.worker_sandboxes.json
}

# --- Task definitions --------------------------------------------------------

resource "aws_ecs_task_definition" "sandbox" {
  family                   = local.sandbox_prefix
  requires_compatibilities = ["FARGATE"]
  network_mode             = "awsvpc"
  cpu                      = 2048
  memory                   = 4096
  execution_role_arn       = aws_iam_role.sandbox_execution.arn
  # No task_role_arn: no AWS credentials inside a sandbox (decision 0034).

  ephemeral_storage {
    size_in_gib = 30
  }

  runtime_platform {
    operating_system_family = "LINUX"
    cpu_architecture        = "ARM64"
  }

  container_definitions = jsonencode([{
    name      = "sandbox"
    image     = var.images.sandbox
    essential = true
    # The sandbox builds code, so its root filesystem is writable; the task
    # is the isolation boundary (decision 0041). Non-root, no capabilities.
    readonlyRootFilesystem = false
    user                   = "1000:1000"
    privileged             = false
    linuxParameters        = { capabilities = { drop = ["ALL"] }, initProcessEnabled = true }
    portMappings           = [for p in values(local.preview_ports) : { containerPort = p, protocol = "tcp" }]
    environment = [
      { name = "HTTPS_PROXY", value = local.egress_proxy_url },
      { name = "https_proxy", value = local.egress_proxy_url },
      { name = "PREVIEW_ORIGIN", value = local.preview_origin },
      { name = "MODEL_PROXY_URL", value = "https://${local.model_host}" },
    ]
    logConfiguration = {
      logDriver = "awslogs"
      options = {
        awslogs-group         = aws_cloudwatch_log_group.service["sandbox"].name
        awslogs-region        = local.region
        awslogs-stream-prefix = "sandbox"
      }
    }
  }])
}

locals {
  proxy_containers = {
    egress-proxy = merge(local.hardening, {
      name         = "egress-proxy"
      image        = var.images.egress_proxy
      essential    = true
      portMappings = [{ containerPort = 3128, protocol = "tcp" }]
      environment = concat([
        { name = "BIND_ADDR", value = "0.0.0.0:3128" },
        { name = "ALLOW_HOSTS", value = join(",", local.egress_allow_hosts) },
      ], local.otel_env)
      healthCheck = { command = ["/usr/local/bin/shipsure-egress-proxy", "healthcheck"], interval = 30, timeout = 5, retries = 3, startPeriod = 10 }
    })
    preview-proxy = merge(local.hardening, {
      name         = "preview-proxy"
      image        = var.images.preview_proxy
      essential    = true
      portMappings = [{ containerPort = 8080, protocol = "tcp" }]
      environment = concat([
        { name = "BIND_ADDR", value = "0.0.0.0:8080" },
        { name = "AWS_REGION", value = local.region },
        { name = "PREVIEW_HOST", value = aws_cloudfront_distribution.preview.domain_name },
        { name = "SANDBOX_CLUSTER", value = aws_ecs_cluster.sandbox.name },
        { name = "SANDBOX_CIDRS", value = join(",", local.sandbox_cidrs) },
        # The builder may show previews in a frame; nothing else may (0043).
        { name = "BUILDER_ORIGIN", value = local.public_origin },
      ], local.otel_env)
      secrets     = [{ name = "PREVIEW_KEY", valueFrom = local.secret_arns["preview-key"] }]
      healthCheck = { command = ["/usr/local/bin/shipsure-preview-proxy", "healthcheck"], interval = 30, timeout = 5, retries = 3, startPeriod = 10 }
    })
  }
}

resource "aws_ecs_task_definition" "proxy" {
  for_each = local.proxy_containers

  family                   = "${local.prefix}-${each.key}"
  requires_compatibilities = ["FARGATE"]
  network_mode             = "awsvpc"
  cpu                      = 256
  memory                   = 512
  execution_role_arn       = aws_iam_role.execution.arn
  task_role_arn            = aws_iam_role.proxy[each.key].arn

  runtime_platform {
    operating_system_family = "LINUX"
    cpu_architecture        = "ARM64"
  }

  container_definitions = jsonencode([
    for c in [each.value, local.collector] :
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

# The deploy's sandbox check (decision 0041 §7): the sandbox image with
# `probe`, in a sandbox subnet with the sandbox security group.
resource "aws_ecs_task_definition" "sandbox_check" {
  family                   = "${local.sandbox_prefix}-check"
  requires_compatibilities = ["FARGATE"]
  network_mode             = "awsvpc"
  cpu                      = 256
  memory                   = 512
  execution_role_arn       = aws_iam_role.sandbox_execution.arn

  runtime_platform {
    operating_system_family = "LINUX"
    cpu_architecture        = "ARM64"
  }

  container_definitions = jsonencode([{
    name                   = "probe"
    image                  = var.images.sandbox
    essential              = true
    command                = ["probe"]
    readonlyRootFilesystem = true
    user                   = "1000:1000"
    privileged             = false
    linuxParameters        = { capabilities = { drop = ["ALL"] }, initProcessEnabled = true }
    environment = [
      { name = "HTTPS_PROXY", value = local.egress_proxy_url },
      { name = "EGRESS_PROXY", value = local.egress_proxy_url },
    ]
    logConfiguration = {
      logDriver = "awslogs"
      options = {
        awslogs-group         = aws_cloudwatch_log_group.service["sandbox-check"].name
        awslogs-region        = local.region
        awslogs-stream-prefix = "probe"
      }
    }
  }])
}

# --- Egress proxy behind an internal network load balancer ------------------

resource "aws_lb" "egress" {
  #checkov:skip=CKV_AWS_91:Access logs wait for production (Phase 4, decision 0031); the proxy logs every decision
  #checkov:skip=CKV_AWS_150:Temporary environment, destroyed after each run (decision 0025)
  name               = "${local.prefix}-egress"
  internal           = true
  load_balancer_type = "network"
  security_groups    = [aws_security_group.egress_lb.id]
  subnets            = local.sandbox_public_subnets

  enable_cross_zone_load_balancing = true
}

resource "aws_lb_target_group" "egress" {
  name                 = "${local.prefix}-egress"
  port                 = 3128
  protocol             = "TCP"
  target_type          = "ip"
  vpc_id               = data.aws_vpc.sandbox.id
  deregistration_delay = 15

  # HTTP on the proxy's own /healthz: a bare TCP check opens and closes a
  # connection without a request, which the proxy logged as a refused
  # request twice every ten seconds (staging, 2026-12-26).
  health_check {
    protocol            = "HTTP"
    path                = "/healthz"
    matcher             = "200"
    interval            = 10
    healthy_threshold   = 2
    unhealthy_threshold = 2
  }
}

resource "aws_lb_listener" "egress" {
  load_balancer_arn = aws_lb.egress.arn
  port              = 3128
  protocol          = "TCP"

  default_action {
    type             = "forward"
    target_group_arn = aws_lb_target_group.egress.arn
  }
}

# --- Preview: its own CloudFront distribution and load balancer --------------

resource "aws_lb" "preview" {
  #checkov:skip=CKV2_AWS_20:Internal HTTP-only listener until the domain exists (decision 0026)
  #checkov:skip=CKV_AWS_91:Access logs wait for production (Phase 4, decision 0031)
  #checkov:skip=CKV_AWS_150:Temporary environment, destroyed after each run (decision 0025)
  name                       = "${local.prefix}-preview"
  internal                   = true
  load_balancer_type         = "application"
  security_groups            = [aws_security_group.preview_alb.id]
  subnets                    = local.sandbox_subnets
  drop_invalid_header_fields = true
  idle_timeout               = 60
}

resource "aws_lb_target_group" "preview" {
  #checkov:skip=CKV_AWS_378:HTTP from the internal load balancer to the proxy until the domain exists (decision 0026)
  name                 = "${local.prefix}-preview"
  port                 = 8080
  protocol             = "HTTP"
  target_type          = "ip"
  vpc_id               = data.aws_vpc.sandbox.id
  deregistration_delay = 15

  health_check {
    path                = "/healthz"
    matcher             = "200"
    interval            = 15
    healthy_threshold   = 2
    unhealthy_threshold = 3
  }
}

resource "aws_lb_listener" "preview" {
  #checkov:skip=CKV_AWS_2:Internal load balancer reached only by CloudFront's VPC origin; TLS on this hop waits for the domain (decision 0026)
  #checkov:skip=CKV_AWS_103:Same: no TLS listener until the domain exists (decision 0026)
  #checkov:skip=CKV2_AWS_20:Same: no redirect to HTTPS on an internal HTTP-only listener (decision 0026)
  load_balancer_arn = aws_lb.preview.arn
  port              = 80
  protocol          = "HTTP"

  default_action {
    type             = "forward"
    target_group_arn = aws_lb_target_group.preview.arn
  }
}

resource "aws_wafv2_web_acl_association" "preview" {
  resource_arn = aws_lb.preview.arn
  web_acl_arn  = aws_wafv2_web_acl.this.arn
}

resource "aws_cloudfront_vpc_origin" "preview" {
  vpc_origin_endpoint_config {
    name                   = "${local.prefix}-preview"
    arn                    = aws_lb.preview.arn
    http_port              = 80
    https_port             = 443
    origin_protocol_policy = "http-only"

    origin_ssl_protocols {
      items    = ["TLSv1.2"]
      quantity = 1
    }
  }
}

resource "aws_cloudfront_distribution" "preview" {
  #checkov:skip=CKV_AWS_305:Dynamic previews; there is no static root object
  #checkov:skip=CKV_AWS_68:The web ACL is on the preview load balancer, the only origin (decision 0030)
  #checkov:skip=CKV_AWS_86:Access logs wait for production (Phase 4, decision 0031)
  #checkov:skip=CKV_AWS_174:The default cloudfront.net certificate is used until the domain exists (decision 0026)
  #checkov:skip=CKV_AWS_310:No origin failover for a temporary environment with one origin
  #checkov:skip=CKV_AWS_374:No geo restriction: Swedish market first, but not Sweden only
  #checkov:skip=CKV2_AWS_32:The preview proxy sets its own headers; the previewed app sets the rest
  #checkov:skip=CKV2_AWS_42:Custom certificate waits for the domain (decision 0026)
  #checkov:skip=CKV2_AWS_46:The origin is a load balancer, not S3
  #checkov:skip=CKV2_AWS_47:The AWS managed rule groups are attached; Log4j rules are inside AWSManagedRulesKnownBadInputsRuleSet
  enabled         = true
  comment         = "Shipsure ${var.environment} previews"
  http_version    = "http2and3"
  is_ipv6_enabled = true
  price_class     = "PriceClass_100"

  origin {
    origin_id   = "preview"
    domain_name = aws_lb.preview.dns_name
    vpc_origin_config {
      vpc_origin_id = aws_cloudfront_vpc_origin.preview.id
    }
  }

  default_cache_behavior {
    target_origin_id         = "preview"
    viewer_protocol_policy   = "redirect-to-https"
    allowed_methods          = ["GET", "HEAD", "OPTIONS", "PUT", "POST", "PATCH", "DELETE"]
    cached_methods           = ["GET", "HEAD"]
    cache_policy_id          = data.aws_cloudfront_cache_policy.disabled.id
    origin_request_policy_id = data.aws_cloudfront_origin_request_policy.all_viewer.id
    compress                 = true
  }

  restrictions {
    geo_restriction {
      restriction_type = "none"
    }
  }

  viewer_certificate {
    cloudfront_default_certificate = true
  }
}

# --- Proxy services ----------------------------------------------------------

locals {
  proxy_services = {
    egress-proxy  = { port = 3128, target_group = aws_lb_target_group.egress.arn, sg = aws_security_group.egress_proxy.id }
    preview-proxy = { port = 8080, target_group = aws_lb_target_group.preview.arn, sg = aws_security_group.preview_proxy.id }
  }
}

resource "aws_ecs_service" "proxy" {
  #checkov:skip=CKV_AWS_333:The proxies reach the internet (registries, GitHub, the ECS API) without a NAT gateway; their security groups accept traffic only from their load balancers (decision 0041)
  for_each = local.proxy_services

  name                              = each.key
  cluster                           = aws_ecs_cluster.this.id
  task_definition                   = aws_ecs_task_definition.proxy[each.key].arn
  desired_count                     = 1
  launch_type                       = "FARGATE"
  platform_version                  = "LATEST"
  health_check_grace_period_seconds = 60
  enable_execute_command            = false
  propagate_tags                    = "SERVICE"

  network_configuration {
    subnets          = local.sandbox_public_subnets
    security_groups  = [each.value.sg]
    assign_public_ip = true
  }

  deployment_circuit_breaker {
    enable   = true
    rollback = true
  }

  load_balancer {
    target_group_arn = each.value.target_group
    container_name   = each.key
    container_port   = each.value.port
  }

  depends_on = [aws_lb_listener.egress, aws_lb_listener.preview, aws_route53_resolver_firewall_rule_group_association.sandbox]
}
