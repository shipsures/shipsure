# One AWS account (decision 0029). Credentials come from the environment:
# `aws login` locally (profile shipsure-demo, AWS-managed
# AccountFullAccessRole) or an OIDC role in CI. allowed_account_ids stops a
# run against any other AWS account on the machine.

provider "aws" {
  region              = var.region
  allowed_account_ids = [var.account_id]

  default_tags {
    tags = merge(local.base_tags, { environment = "shared" })
  }
}
