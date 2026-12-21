# One VPC per platform environment, both in the one account (decision 0029).
# Free while empty; endpoints and services come with each temporary
# environment.

module "network" {
  source   = "../modules/network"
  for_each = var.environments

  name       = each.key
  cidr_block = each.value.cidr_block
  azs        = ["${var.region}a", "${var.region}b"]
}

# One sandbox VPC per environment, apart from the platform VPC (decision
# 0041). Builder sandboxes have no route out of it.
module "sandbox_network" {
  source   = "../modules/sandbox-network"
  for_each = var.environments

  name       = each.key
  cidr_block = each.value.sandbox_cidr_block
  azs        = ["${var.region}a", "${var.region}b"]
}
