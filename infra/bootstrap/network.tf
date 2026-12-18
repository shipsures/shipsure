# One VPC per control-plane environment (docs/BRIEF.md §5 Network).
# Free while empty; endpoints and services come with each temporary
# environment in M0.8.

module "network_dev" {
  source    = "../modules/network"
  providers = { aws = aws.cp_dev }

  name       = "dev"
  cidr_block = "10.10.0.0/16"
  azs        = ["${var.region}a", "${var.region}b"]
}

module "network_staging" {
  source    = "../modules/network"
  providers = { aws = aws.cp_staging }

  name       = "staging"
  cidr_block = "10.20.0.0/16"
  azs        = ["${var.region}a", "${var.region}b"]
}
