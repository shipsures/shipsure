# One VPC per environment (docs/BRIEF.md §5 Network, decision 0013):
# public subnets only for the load balancer, private subnets for services,
# isolated subnets for databases. No NAT gateway: private workloads reach
# AWS services through VPC endpoints, created with each temporary
# environment (M0.8). The S3 gateway endpoint is free and always present.

data "aws_region" "current" {}

locals {
  azs      = var.azs
  az_count = length(var.azs)
}

resource "aws_vpc" "this" {
  #checkov:skip=CKV2_AWS_11:No VPC flow logs in Phase 0 (cost, decision 0023); GuardDuty analyses flow logs independently
  cidr_block           = var.cidr_block
  enable_dns_support   = true
  enable_dns_hostnames = true

  tags = { environment = var.name, Name = "shipsure-${var.name}" }
}

# Adopt the VPC's default security group and remove all its rules.
resource "aws_default_security_group" "this" {
  vpc_id = aws_vpc.this.id
  tags   = { environment = var.name, Name = "shipsure-${var.name}-default-unused" }
}

resource "aws_internet_gateway" "this" {
  vpc_id = aws_vpc.this.id
  tags   = { environment = var.name, Name = "shipsure-${var.name}" }
}

resource "aws_subnet" "public" {
  count = local.az_count

  vpc_id                  = aws_vpc.this.id
  availability_zone       = local.azs[count.index]
  cidr_block              = cidrsubnet(var.cidr_block, 8, count.index)
  map_public_ip_on_launch = false

  tags = { environment = var.name, Name = "shipsure-${var.name}-public-${local.azs[count.index]}", tier = "public" }
}

resource "aws_subnet" "private" {
  count = local.az_count

  vpc_id            = aws_vpc.this.id
  availability_zone = local.azs[count.index]
  cidr_block        = cidrsubnet(var.cidr_block, 8, 10 + count.index)

  tags = { environment = var.name, Name = "shipsure-${var.name}-private-${local.azs[count.index]}", tier = "private" }
}

resource "aws_subnet" "data" {
  count = local.az_count

  vpc_id            = aws_vpc.this.id
  availability_zone = local.azs[count.index]
  cidr_block        = cidrsubnet(var.cidr_block, 8, 20 + count.index)

  tags = { environment = var.name, Name = "shipsure-${var.name}-data-${local.azs[count.index]}", tier = "data" }
}

resource "aws_route_table" "public" {
  vpc_id = aws_vpc.this.id
  tags   = { environment = var.name, Name = "shipsure-${var.name}-public" }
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

# Private and data subnets have no route to the internet.
resource "aws_route_table" "private" {
  vpc_id = aws_vpc.this.id
  tags   = { environment = var.name, Name = "shipsure-${var.name}-private" }
}

resource "aws_route_table_association" "private" {
  count = local.az_count

  subnet_id      = aws_subnet.private[count.index].id
  route_table_id = aws_route_table.private.id
}

resource "aws_route_table_association" "data" {
  count = local.az_count

  subnet_id      = aws_subnet.data[count.index].id
  route_table_id = aws_route_table.private.id
}

resource "aws_vpc_endpoint" "s3" {
  vpc_id            = aws_vpc.this.id
  service_name      = "com.amazonaws.${data.aws_region.current.region}.s3"
  vpc_endpoint_type = "Gateway"
  route_table_ids   = [aws_route_table.private.id]

  tags = { environment = var.name, Name = "shipsure-${var.name}-s3" }
}
