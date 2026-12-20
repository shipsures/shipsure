# Spike S3: one customer app's stack, applied and destroyed by the worker
# role (not the owner). Its own state per app (decision: one state per
# customer app). Plan section 13: a task per app, a security group only the
# load balancer may reach, a task role limited to the app's prefix and
# secrets path, a secret, a route on the shared load balancer.
terraform {
  required_providers {
    aws = { source = "hashicorp/aws", version = "= 6.75.0" }
  }
}

variable "app_id" { type = string } # spike-app-<n>
variable "priority" { type = number }
variable "base" {
  type = object({
    vpc_id = string, subnets = list(string), alb_sg = string, listener_arn = string, cluster = string,
    bucket = string, execution_role_arn = string, worker_role_arn = string, log_group = string
  })
}

provider "aws" {
  region = "eu-north-1"
  assume_role {
    role_arn     = var.base.worker_role_arn
    session_name = "spike-worker-${var.app_id}"
    tags         = { "spike-app" = var.app_id }
  }
  default_tags {
    tags = { environment = "spike", owner = "shipsure-platform", spike = "s3", "spike-app" = var.app_id }
  }
}

data "aws_caller_identity" "current" {}

resource "aws_security_group" "app" {
  name        = var.app_id
  description = "Only the load balancer may reach ${var.app_id}"
  vpc_id      = var.base.vpc_id
}

resource "aws_vpc_security_group_ingress_rule" "from_alb" {
  security_group_id            = aws_security_group.app.id
  ip_protocol                  = "tcp"
  from_port                    = 80
  to_port                      = 80
  referenced_security_group_id = var.base.alb_sg
}

resource "aws_vpc_security_group_egress_rule" "https_out" {
  security_group_id = aws_security_group.app.id
  ip_protocol       = "tcp"
  from_port         = 443
  to_port           = 443
  cidr_ipv4         = "0.0.0.0/0"
}

resource "aws_lb_target_group" "app" {
  name        = var.app_id
  port        = 80
  protocol    = "HTTP"
  target_type = "ip"
  vpc_id      = var.base.vpc_id
  health_check {
    path     = "/"
    interval = 10
  }
  deregistration_delay = 5
}

resource "aws_lb_listener_rule" "app" {
  listener_arn = var.base.listener_arn
  priority     = var.priority
  action {
    type             = "forward"
    target_group_arn = aws_lb_target_group.app.arn
  }
  condition {
    path_pattern { values = ["/${var.app_id}", "/${var.app_id}/*"] }
  }
}

resource "aws_iam_role" "task" {
  name = var.app_id
  path = "/spike-apps/"
  assume_role_policy = jsonencode({
    Version   = "2012-10-17"
    Statement = [{ Effect = "Allow", Principal = { Service = "ecs-tasks.amazonaws.com" }, Action = "sts:AssumeRole" }]
  })
}

resource "aws_iam_role_policy" "task" {
  name = "own-resources-only"
  role = aws_iam_role.task.id
  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [
      { Effect = "Allow", Action = ["s3:GetObject", "s3:PutObject", "s3:DeleteObject"],
      Resource = "arn:aws:s3:::${var.base.bucket}/${var.app_id}/*" },
      { Effect = "Allow", Action = "secretsmanager:GetSecretValue", Resource = aws_secretsmanager_secret.app.arn },
    ]
  })
}

resource "aws_secretsmanager_secret" "app" {
  name                    = "spike-apps/${var.app_id}/config"
  recovery_window_in_days = 0
}

resource "aws_ecs_task_definition" "app" {
  family                   = var.app_id
  requires_compatibilities = ["FARGATE"]
  network_mode             = "awsvpc"
  cpu                      = 256
  memory                   = 512
  execution_role_arn       = var.base.execution_role_arn
  task_role_arn            = aws_iam_role.task.arn
  runtime_platform {
    operating_system_family = "LINUX"
    cpu_architecture        = "ARM64"
  }
  container_definitions = jsonencode([{
    name         = "app"
    image        = "public.ecr.aws/nginx/nginx:stable-alpine"
    essential    = true
    portMappings = [{ containerPort = 80, protocol = "tcp" }]
    logConfiguration = { logDriver = "awslogs", options = {
      awslogs-group = var.base.log_group, awslogs-region = "eu-north-1", awslogs-stream-prefix = var.app_id
    } }
  }])
}

resource "aws_ecs_service" "app" {
  name            = var.app_id
  cluster         = var.base.cluster
  task_definition = aws_ecs_task_definition.app.arn
  desired_count   = 1
  launch_type     = "FARGATE"
  network_configuration {
    subnets          = var.base.subnets
    security_groups  = [aws_security_group.app.id]
    assign_public_ip = true # spike only: pulls the image without a NAT gateway
  }
  load_balancer {
    target_group_arn = aws_lb_target_group.app.arn
    container_name   = "app"
    container_port   = 80
  }
  wait_for_steady_state = true
  depends_on            = [aws_lb_listener_rule.app]
}
