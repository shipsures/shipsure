data "aws_caller_identity" "current" {}
data "aws_partition" "current" {}

locals {
  account   = var.account_id
  partition = data.aws_partition.current.partition

  base_tags = {
    owner        = "shipsure-platform"
    "managed-by" = "opentofu"
    stack        = "bootstrap"
    repository   = var.github_repository
  }

  trail_name        = "shipsure-trail"
  trail_arn         = "arn:${local.partition}:cloudtrail:${var.region}:${local.account}:trail/${local.trail_name}"
  state_bucket_name = "shipsure-tfstate-${local.account}"
  log_bucket_name   = "shipsure-logs-${local.account}"

  owner_role_arn = "arn:${local.partition}:iam::${local.account}:role${var.owner_role_path}${var.owner_role_name}"

  # Roles CI uses. Alerts on IAM changes ignore these; everything else is
  # a person or an unknown caller.
  ci_role_prefix = "shipsure-ci-"

  ci_boundary_name = "shipsure-ci-boundary"
  ci_boundary_arn  = "arn:${local.partition}:iam::${local.account}:policy/${local.ci_boundary_name}"
}

check "right_account" {
  assert {
    condition     = data.aws_caller_identity.current.account_id == var.account_id
    error_message = "The credentials belong to another account than account_id."
  }
}
