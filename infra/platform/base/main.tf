# Base layer of a platform environment (decision 0025). Apply with:
#   tofu init -backend-config=../backend.<env>.hcl   (git-ignored, see README)
#   tofu apply -var-file=<env>.auto.tfvars             (git-ignored)

provider "aws" {
  region              = var.region
  allowed_account_ids = [var.account_id]

  dynamic "assume_role" {
    for_each = var.deploy_role_arn == "" ? [] : [var.deploy_role_arn]
    content {
      role_arn     = assume_role.value
      session_name = "opentofu-platform-base"
    }
  }

  default_tags {
    tags = {
      environment  = var.environment
      owner        = "shipsure-platform"
      "managed-by" = "opentofu"
      stack        = "platform-base"
      repository   = var.github_repository
    }
  }
}

module "base" {
  source = "../../modules/platform-base"

  environment            = var.environment
  cognito_domain_prefix  = var.cognito_domain_prefix
  image_registry         = var.image_registry
  image_pull_account_ids = var.image_pull_account_ids
}
