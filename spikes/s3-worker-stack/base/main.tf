# Spike S3 (throwaway, owner-approved 2026-12-20): the shared pieces a
# per-app stack plugs into, in a throwaway VPC. Applied once with the owner's
# admin sign-in; destroyed at the end. Public subnets only (no NAT cost).
terraform {
  required_providers {
    aws = { source = "hashicorp/aws", version = "= 6.75.0" }
  }
}

provider "aws" {
  region = "eu-north-1"
  default_tags {
    tags = { environment = "spike", owner = "shipsure-platform", spike = "s3" }
  }
}

data "aws_caller_identity" "current" {}
data "aws_availability_zones" "az" {}

resource "aws_vpc" "this" {
  cidr_block           = "10.99.0.0/16"
  enable_dns_hostnames = true
  tags                 = { Name = "shipsure-spike-s3" }
}

resource "aws_internet_gateway" "this" {
  vpc_id = aws_vpc.this.id
}

resource "aws_subnet" "public" {
  count                   = 2
  vpc_id                  = aws_vpc.this.id
  cidr_block              = "10.99.${count.index}.0/24"
  availability_zone       = data.aws_availability_zones.az.names[count.index]
  map_public_ip_on_launch = false
}

resource "aws_route_table" "public" {
  vpc_id = aws_vpc.this.id
  route {
    cidr_block = "0.0.0.0/0"
    gateway_id = aws_internet_gateway.this.id
  }
}

resource "aws_route_table_association" "public" {
  count          = 2
  subnet_id      = aws_subnet.public[count.index].id
  route_table_id = aws_route_table.public.id
}

resource "aws_security_group" "alb" {
  name   = "shipsure-spike-s3-alb"
  vpc_id = aws_vpc.this.id
}

resource "aws_vpc_security_group_ingress_rule" "alb_http" {
  security_group_id = aws_security_group.alb.id
  ip_protocol       = "tcp"
  from_port         = 80
  to_port           = 80
  cidr_ipv4         = "0.0.0.0/0"
}

resource "aws_vpc_security_group_egress_rule" "alb_to_vpc" {
  security_group_id = aws_security_group.alb.id
  ip_protocol       = "tcp"
  from_port         = 80
  to_port           = 80
  cidr_ipv4         = aws_vpc.this.cidr_block
}

resource "aws_lb" "this" {
  name               = "shipsure-spike-s3"
  load_balancer_type = "application"
  security_groups    = [aws_security_group.alb.id]
  subnets            = aws_subnet.public[*].id
}

resource "aws_lb_listener" "http" {
  load_balancer_arn = aws_lb.this.arn
  port              = 80
  protocol          = "HTTP"
  default_action {
    type = "fixed-response"
    fixed_response {
      content_type = "text/plain"
      message_body = "no app"
      status_code  = "404"
    }
  }
}

resource "aws_ecs_cluster" "this" {
  name = "shipsure-spike-s3"
}

resource "aws_s3_bucket" "apps" {
  bucket        = "shipsure-spike-s3-apps-${data.aws_caller_identity.current.account_id}"
  force_destroy = true
}

resource "aws_iam_role" "execution" {
  name = "shipsure-spike-s3-execution"
  assume_role_policy = jsonencode({
    Version   = "2012-10-17"
    Statement = [{ Effect = "Allow", Principal = { Service = "ecs-tasks.amazonaws.com" }, Action = "sts:AssumeRole" }]
  })
}

resource "aws_iam_role_policy_attachment" "execution" {
  role       = aws_iam_role.execution.name
  policy_arn = "arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy"
}

resource "aws_cloudwatch_log_group" "apps" {
  name              = "/shipsure/spike-s3/apps"
  retention_in_days = 1
}

# The "worker": may manage only resources named spike-app-* (decision 0029's
# naming discipline, here as the credential-scoping question S3 asks).
resource "aws_iam_role" "worker" {
  name = "shipsure-spike-s3-worker"
  assume_role_policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{ Effect = "Allow", Principal = { AWS = "arn:aws:iam::${data.aws_caller_identity.current.account_id}:root" }, Action = ["sts:AssumeRole", "sts:TagSession"],
    Condition = { ArnLike = { "aws:PrincipalArn" = "arn:aws:iam::${data.aws_caller_identity.current.account_id}:role/*AccountFullAccessRole" } } }]
  })
}

locals {
  acct   = data.aws_caller_identity.current.account_id
  region = "eu-north-1"
}

# Each worker session is tagged with one app id (spike-app); the policy lets
# it create and change only resources carrying that same tag or name.
locals {
  app = "$${aws:PrincipalTag/spike-app}"
}

resource "aws_iam_role_policy" "worker" {
  name = "one-app-per-session"
  role = aws_iam_role.worker.id
  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [
      { Sid = "Read", Effect = "Allow", Resource = "*",
        Action = ["ec2:Describe*", "elasticloadbalancing:Describe*", "ecs:Describe*", "ecs:List*", "iam:Get*", "iam:List*",
      "secretsmanager:DescribeSecret", "secretsmanager:GetResourcePolicy", "logs:Describe*", "sts:GetCallerIdentity"] },
      { Sid    = "SgCreateTagged", Effect = "Allow", Resource = "arn:aws:ec2:${local.region}:${local.acct}:security-group/*",
        Action = ["ec2:CreateSecurityGroup", "ec2:CreateTags"],
      Condition = { StringEquals = { "aws:RequestTag/spike-app" = local.app } } },
      { Sid = "SgCreateInVpc", Effect = "Allow", Action = "ec2:CreateSecurityGroup",
      Resource = "arn:aws:ec2:${local.region}:${local.acct}:vpc/${aws_vpc.this.id}" },
      # Changing rules touches two resources: the group (must carry this
      # session's app tag) and the rule (created with that tag, or carrying it).
      { Sid      = "SgManageOwn", Effect = "Allow",
        Resource = "arn:aws:ec2:${local.region}:${local.acct}:security-group/*",
        Action = ["ec2:DeleteSecurityGroup", "ec2:AuthorizeSecurityGroupIngress", "ec2:AuthorizeSecurityGroupEgress",
        "ec2:RevokeSecurityGroupIngress", "ec2:RevokeSecurityGroupEgress", "ec2:ModifySecurityGroupRules"],
      Condition = { StringEquals = { "aws:ResourceTag/spike-app" = local.app } } },
      { Sid      = "NewSgRulesTagged", Effect = "Allow",
        Resource = "arn:aws:ec2:${local.region}:${local.acct}:security-group-rule/*",
        Action   = ["ec2:AuthorizeSecurityGroupIngress", "ec2:AuthorizeSecurityGroupEgress"],
      Condition = { StringEquals = { "aws:RequestTag/spike-app" = local.app } } },
      { Sid      = "OwnSgRules", Effect = "Allow",
        Resource = "arn:aws:ec2:${local.region}:${local.acct}:security-group-rule/*",
        Action   = ["ec2:RevokeSecurityGroupIngress", "ec2:RevokeSecurityGroupEgress", "ec2:ModifySecurityGroupRules"],
      Condition = { StringEquals = { "aws:ResourceTag/spike-app" = local.app } } },
      { Sid      = "SgRulesTagged", Effect = "Allow", Action = "ec2:CreateTags",
        Resource = "arn:aws:ec2:${local.region}:${local.acct}:security-group-rule/*",
      Condition = { StringEquals = { "aws:RequestTag/spike-app" = local.app } } },
      { Sid = "OwnTargetGroup", Effect = "Allow",
        Action = ["elasticloadbalancing:CreateTargetGroup", "elasticloadbalancing:DeleteTargetGroup", "elasticloadbalancing:ModifyTargetGroup*",
        "elasticloadbalancing:AddTags", "elasticloadbalancing:RegisterTargets", "elasticloadbalancing:DeregisterTargets"],
      Resource = "arn:aws:elasticloadbalancing:${local.region}:${local.acct}:targetgroup/${local.app}/*" },
      { Sid    = "RulesOnTheSharedListener", Effect = "Allow",
        Action = ["elasticloadbalancing:CreateRule", "elasticloadbalancing:AddTags"], Resource = aws_lb_listener.http.arn,
      Condition = { StringEquals = { "aws:RequestTag/spike-app" = local.app } } },
      { Sid      = "OwnRules", Effect = "Allow",
        Action   = ["elasticloadbalancing:DeleteRule", "elasticloadbalancing:ModifyRule", "elasticloadbalancing:AddTags"],
        Resource = "arn:aws:elasticloadbalancing:${local.region}:${local.acct}:listener-rule/app/shipsure-spike-s3/*",
      Condition = { StringEquals = { "aws:ResourceTag/spike-app" = local.app } } },
      { Sid    = "OwnService", Effect = "Allow",
        Action = ["ecs:CreateService", "ecs:UpdateService", "ecs:DeleteService", "ecs:TagResource"],
      Resource = "arn:aws:ecs:${local.region}:${local.acct}:service/${aws_ecs_cluster.this.name}/${local.app}" },
      { Sid    = "TaskDefinitions", Effect = "Allow",
        Action = ["ecs:RegisterTaskDefinition", "ecs:DeregisterTaskDefinition", "ecs:TagResource"], Resource = "*",
      Condition = { StringEquals = { "aws:RequestedRegion" = local.region } } },
      { Sid    = "OwnTaskRole", Effect = "Allow",
        Action = ["iam:CreateRole", "iam:DeleteRole", "iam:PutRolePolicy", "iam:DeleteRolePolicy", "iam:TagRole"],
      Resource = "arn:aws:iam::${local.acct}:role/spike-apps/${local.app}" },
      { Sid      = "PassOwnRoles", Effect = "Allow", Action = "iam:PassRole",
        Resource = ["arn:aws:iam::${local.acct}:role/spike-apps/${local.app}", aws_iam_role.execution.arn],
      Condition = { StringEquals = { "iam:PassedToService" = "ecs-tasks.amazonaws.com" } } },
      { Sid    = "OwnSecrets", Effect = "Allow",
        Action = ["secretsmanager:CreateSecret", "secretsmanager:DeleteSecret", "secretsmanager:TagResource", "secretsmanager:PutSecretValue"],
      Resource = "arn:aws:secretsmanager:${local.region}:${local.acct}:secret:spike-apps/${local.app}/*" },
    ]
  })
}

output "vpc_id" { value = aws_vpc.this.id }
output "subnets" { value = aws_subnet.public[*].id }
output "alb_sg" { value = aws_security_group.alb.id }
output "alb_dns" { value = aws_lb.this.dns_name }
output "listener_arn" { value = aws_lb_listener.http.arn }
output "cluster" { value = aws_ecs_cluster.this.name }
output "bucket" { value = aws_s3_bucket.apps.bucket }
output "execution_role_arn" { value = aws_iam_role.execution.arn }
output "worker_role_arn" { value = aws_iam_role.worker.arn }
output "log_group" { value = aws_cloudwatch_log_group.apps.name }
