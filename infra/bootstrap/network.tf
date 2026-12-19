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
