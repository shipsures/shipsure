# The sandbox VPC (decisions 0034 and 0041): one per environment, apart from
# the platform VPC, with no peering and no route to it. Builder sandboxes run
# in the `sandbox` subnets, which have no route out at all: they reach
# package registries and GitHub only through the egress proxy, and AWS only
# through the endpoints created with the runtime. The `public` subnets hold
# the egress proxy, the preview proxy and the preview load balancer. Free
# while empty.

data "aws_region" "current" {}

locals {
  az_count = length(var.azs)
  prefix   = "shipsure-${var.name}-sandbox"
}

resource "aws_vpc" "this" {
  #checkov:skip=CKV2_AWS_11:No VPC flow logs while on the Free plan (cost, decision 0023); DNS Firewall and the egress proxy log every name and connection a sandbox asks for
  cidr_block           = var.cidr_block
  enable_dns_support   = true
  enable_dns_hostnames = true

  tags = { environment = var.name, Name = local.prefix }
}

# Adopt the VPC's default security group and remove all its rules.
resource "aws_default_security_group" "this" {
  vpc_id = aws_vpc.this.id
  tags   = { environment = var.name, Name = "${local.prefix}-default-unused" }
}

resource "aws_internet_gateway" "this" {
  vpc_id = aws_vpc.this.id
  tags   = { environment = var.name, Name = local.prefix }
}

resource "aws_subnet" "public" {
  count = local.az_count

  vpc_id                  = aws_vpc.this.id
  availability_zone       = var.azs[count.index]
  cidr_block              = cidrsubnet(var.cidr_block, 8, count.index)
  map_public_ip_on_launch = false

  tags = { environment = var.name, Name = "${local.prefix}-public-${var.azs[count.index]}", tier = "sandbox-public" }
}

resource "aws_subnet" "sandbox" {
  count = local.az_count

  vpc_id            = aws_vpc.this.id
  availability_zone = var.azs[count.index]
  cidr_block        = cidrsubnet(var.cidr_block, 4, 1 + count.index)

  tags = { environment = var.name, Name = "${local.prefix}-tasks-${var.azs[count.index]}", tier = "sandbox" }
}

resource "aws_route_table" "public" {
  vpc_id = aws_vpc.this.id
  tags   = { environment = var.name, Name = "${local.prefix}-public" }
}

resource "aws_route" "public_internet" {
  route_table_id         = aws_route_table.public.id
  destination_cidr_block = "0.0.0.0/0"
  gateway_id             = aws_internet_gateway.this.id
}

resource "aws_route_table_association" "public" {
  count = local.az_count

  subnet_id      = aws_subnet.public[count.index].id
  route_table_id = aws_route_table.public.id
}

# Sandbox subnets: local routes and the S3 gateway endpoint (image layers)
# only. No internet, no NAT, no peering.
resource "aws_route_table" "sandbox" {
  vpc_id = aws_vpc.this.id
  tags   = { environment = var.name, Name = "${local.prefix}-tasks" }
}

resource "aws_route_table_association" "sandbox" {
  count = local.az_count

  subnet_id      = aws_subnet.sandbox[count.index].id
  route_table_id = aws_route_table.sandbox.id
}

resource "aws_vpc_endpoint" "s3" {
  vpc_id            = aws_vpc.this.id
  service_name      = "com.amazonaws.${data.aws_region.current.region}.s3"
  vpc_endpoint_type = "Gateway"
  route_table_ids   = [aws_route_table.sandbox.id]

  tags = { environment = var.name, Name = "${local.prefix}-s3" }
}
