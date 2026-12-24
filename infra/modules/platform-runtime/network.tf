# Network pieces that exist only while the runtime runs (decision 0025): one
# NAT gateway (the API calls Cognito's token and key endpoints, which have no
# PrivateLink endpoint), interface endpoints for AWS services, and security
# groups that allow only the named flows (docs/BRIEF.md §5 Network).

data "aws_region" "current" {}

data "aws_vpc" "this" {
  tags = { Name = "shipsure-${var.environment}" }
}

data "aws_subnets" "tier" {
  for_each = toset(["public", "private", "data"])
  filter {
    name   = "vpc-id"
    values = [data.aws_vpc.this.id]
  }
  tags = { tier = each.key }
}

data "aws_route_table" "private" {
  vpc_id = data.aws_vpc.this.id
  tags   = { Name = "shipsure-${var.environment}-private" }
}

data "aws_ec2_managed_prefix_list" "cloudfront" {
  name = "com.amazonaws.global.cloudfront.origin-facing"
}

locals {
  prefix          = "shipsure-${var.environment}"
  region          = data.aws_region.current.region
  public_subnets  = sort(data.aws_subnets.tier["public"].ids)
  private_subnets = sort(data.aws_subnets.tier["private"].ids)
  data_subnets    = sort(data.aws_subnets.tier["data"].ids)
}

resource "aws_eip" "nat" {
  domain = "vpc"
  tags   = { Name = "${local.prefix}-nat" }
}

resource "aws_nat_gateway" "this" {
  allocation_id = aws_eip.nat.id
  subnet_id     = local.public_subnets[0]
  tags          = { Name = "${local.prefix}-nat" }
}

resource "aws_route" "private_egress" {
  route_table_id         = data.aws_route_table.private.id
  destination_cidr_block = "0.0.0.0/0"
  nat_gateway_id         = aws_nat_gateway.this.id
}

# --- Security groups ---------------------------------------------------------

resource "aws_security_group" "alb" {
  name        = "${local.prefix}-alb"
  description = "Internal load balancer: HTTP from the CloudFront VPC origin and from the web tasks"
  vpc_id      = data.aws_vpc.this.id
}

resource "aws_security_group" "web" {
  name        = "${local.prefix}-web"
  description = "web tasks"
  vpc_id      = data.aws_vpc.this.id
}

resource "aws_security_group" "api" {
  name        = "${local.prefix}-api"
  description = "api tasks"
  vpc_id      = data.aws_vpc.this.id
}

resource "aws_security_group" "worker" {
  name        = "${local.prefix}-worker"
  description = "worker and migration tasks"
  vpc_id      = data.aws_vpc.this.id
}

resource "aws_security_group" "model_proxy" {
  name        = "${local.prefix}-model-proxy"
  description = "model proxy tasks (decision 0045)"
  vpc_id      = data.aws_vpc.this.id
}

resource "aws_security_group" "db" {
  name        = "${local.prefix}-db"
  description = "PostgreSQL: only from the api, worker and model proxy tasks"
  vpc_id      = data.aws_vpc.this.id
}

resource "aws_security_group" "endpoints" {
  name        = "${local.prefix}-endpoints"
  description = "Interface VPC endpoints: HTTPS from the tasks"
  vpc_id      = data.aws_vpc.this.id
}

locals {
  task_sgs = {
    web         = aws_security_group.web.id
    api         = aws_security_group.api.id
    worker      = aws_security_group.worker.id
    model-proxy = aws_security_group.model_proxy.id
  }
  db_clients = {
    api         = aws_security_group.api.id
    worker      = aws_security_group.worker.id
    model-proxy = aws_security_group.model_proxy.id
  }
}

resource "aws_vpc_security_group_ingress_rule" "alb_from_cloudfront" {
  #checkov:skip=CKV_AWS_260:Source is CloudFront's origin-facing prefix list, not 0.0.0.0/0
  security_group_id = aws_security_group.alb.id
  description       = "CloudFront VPC origin (decision 0026: HTTP inside the VPC until the domain exists)"
  ip_protocol       = "tcp"
  from_port         = 80
  to_port           = 80
  prefix_list_id    = data.aws_ec2_managed_prefix_list.cloudfront.id
}

resource "aws_vpc_security_group_ingress_rule" "alb_from_web" {
  #checkov:skip=CKV_AWS_260:Source is the web tasks' security group, not 0.0.0.0/0
  security_group_id            = aws_security_group.alb.id
  description                  = "web server calls the API through the load balancer"
  ip_protocol                  = "tcp"
  from_port                    = 80
  to_port                      = 80
  referenced_security_group_id = aws_security_group.web.id
}

resource "aws_vpc_security_group_egress_rule" "alb_to_targets" {
  for_each = {
    web         = { sg = aws_security_group.web.id, port = 3000 }
    api         = { sg = aws_security_group.api.id, port = 8080 }
    model-proxy = { sg = aws_security_group.model_proxy.id, port = 8080 }
    # The internal listener: the worker's git-token route (decision 0045 §3).
    worker = { sg = aws_security_group.worker.id, port = 8081 }
  }

  security_group_id            = aws_security_group.alb.id
  description                  = "to ${each.key} tasks"
  ip_protocol                  = "tcp"
  from_port                    = each.value.port
  to_port                      = each.value.port
  referenced_security_group_id = each.value.sg
}

resource "aws_vpc_security_group_ingress_rule" "web_from_alb" {
  security_group_id            = aws_security_group.web.id
  description                  = "from the load balancer"
  ip_protocol                  = "tcp"
  from_port                    = 3000
  to_port                      = 3000
  referenced_security_group_id = aws_security_group.alb.id
}

resource "aws_vpc_security_group_ingress_rule" "api_from_alb" {
  security_group_id            = aws_security_group.api.id
  description                  = "from the load balancer"
  ip_protocol                  = "tcp"
  from_port                    = 8080
  to_port                      = 8080
  referenced_security_group_id = aws_security_group.alb.id
}

resource "aws_vpc_security_group_ingress_rule" "model_proxy_from_alb" {
  security_group_id            = aws_security_group.model_proxy.id
  description                  = "from the load balancer"
  ip_protocol                  = "tcp"
  from_port                    = 8080
  to_port                      = 8080
  referenced_security_group_id = aws_security_group.alb.id
}

# The model proxy asks the worker for sandboxes' git tokens through the load
# balancer's internal listener, which CloudFront never reaches (its VPC
# origin uses port 80 only) and only the model proxy may (decision 0045 §3).
resource "aws_vpc_security_group_ingress_rule" "alb_internal_from_model_proxy" {
  #checkov:skip=CKV_AWS_260:Source is the model proxy's security group, not 0.0.0.0/0
  security_group_id            = aws_security_group.alb.id
  description                  = "model proxy to the worker internal listener (git tokens)"
  ip_protocol                  = "tcp"
  from_port                    = 8081
  to_port                      = 8081
  referenced_security_group_id = aws_security_group.model_proxy.id
}

resource "aws_vpc_security_group_egress_rule" "model_proxy_to_alb_internal" {
  security_group_id            = aws_security_group.model_proxy.id
  description                  = "the worker internal listener (git tokens)"
  ip_protocol                  = "tcp"
  from_port                    = 8081
  to_port                      = 8081
  referenced_security_group_id = aws_security_group.alb.id
}

resource "aws_vpc_security_group_ingress_rule" "worker_from_alb" {
  security_group_id            = aws_security_group.worker.id
  description                  = "the internal listener (git tokens) and its health checks"
  ip_protocol                  = "tcp"
  from_port                    = 8081
  to_port                      = 8081
  referenced_security_group_id = aws_security_group.alb.id
}

resource "aws_vpc_security_group_egress_rule" "web_to_alb" {
  security_group_id            = aws_security_group.web.id
  description                  = "server-side API calls through the load balancer"
  ip_protocol                  = "tcp"
  from_port                    = 80
  to_port                      = 80
  referenced_security_group_id = aws_security_group.alb.id
}

resource "aws_vpc_security_group_egress_rule" "tasks_https" {
  for_each = local.task_sgs

  security_group_id = each.value
  description       = "HTTPS to AWS endpoints and Cognito (NAT)"
  ip_protocol       = "tcp"
  from_port         = 443
  to_port           = 443
  cidr_ipv4         = "0.0.0.0/0"
}

resource "aws_vpc_security_group_egress_rule" "tasks_to_db" {
  for_each = local.db_clients

  security_group_id            = each.value
  description                  = "PostgreSQL"
  ip_protocol                  = "tcp"
  from_port                    = 5432
  to_port                      = 5432
  referenced_security_group_id = aws_security_group.db.id
}

resource "aws_vpc_security_group_ingress_rule" "db_from_tasks" {
  for_each = local.db_clients

  security_group_id            = aws_security_group.db.id
  description                  = "from ${each.key} tasks"
  ip_protocol                  = "tcp"
  from_port                    = 5432
  to_port                      = 5432
  referenced_security_group_id = each.value
}

resource "aws_vpc_security_group_ingress_rule" "endpoints_from_tasks" {
  for_each = local.task_sgs

  security_group_id            = aws_security_group.endpoints.id
  description                  = "from ${each.key} tasks"
  ip_protocol                  = "tcp"
  from_port                    = 443
  to_port                      = 443
  referenced_security_group_id = each.value
}

# --- Interface endpoints (one AZ to save cost, decision 0025) ---------------

resource "aws_vpc_endpoint" "interface" {
  for_each = toset(["ecr.api", "ecr.dkr", "logs", "secretsmanager", "sqs", "xray", "monitoring", "bedrock-runtime"])

  vpc_id              = data.aws_vpc.this.id
  service_name        = "com.amazonaws.${local.region}.${each.key}"
  vpc_endpoint_type   = "Interface"
  subnet_ids          = [local.private_subnets[0]]
  security_group_ids  = [aws_security_group.endpoints.id]
  private_dns_enabled = true
  tags                = { Name = "${local.prefix}-${each.key}" }
}
