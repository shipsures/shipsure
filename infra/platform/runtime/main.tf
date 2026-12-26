# Runtime layer of a platform environment (decision 0025): created for a run,
# then destroyed. Every resource carries an `expires-at` tag the reaper reads.

locals {
  tags = {
    environment  = var.environment
    owner        = "shipsure-platform"
    "managed-by" = "opentofu"
    stack        = "platform-runtime"
    repository   = var.github_repository
    "expires-at" = var.expires_at
  }
}

provider "aws" {
  region              = var.region
  allowed_account_ids = [var.account_id]

  dynamic "assume_role" {
    for_each = var.deploy_role_arn == "" ? [] : [var.deploy_role_arn]
    content {
      role_arn     = assume_role.value
      session_name = "opentofu-platform-runtime"
    }
  }

  default_tags {
    tags = local.tags
  }
}

data "terraform_remote_state" "base" {
  backend = "s3"
  config = {
    bucket = var.base_state.bucket
    key    = var.base_state.key
    region = var.base_state.region
  }
}

module "runtime" {
  source = "../../modules/platform-runtime"

  environment       = var.environment
  images            = var.images
  github_repository = var.github_repository
  agent_model       = var.agent_model
  base = {
    kms_key_arn      = data.terraform_remote_state.base.outputs.kms_key_arn
    queue_url        = data.terraform_remote_state.base.outputs.queue_url
    queue_arn        = data.terraform_remote_state.base.outputs.queue_arn
    bucket_name      = data.terraform_remote_state.base.outputs.bucket_name
    user_pool_id     = data.terraform_remote_state.base.outputs.user_pool_id
    user_pool_issuer = data.terraform_remote_state.base.outputs.user_pool_issuer
    cognito_domain   = data.terraform_remote_state.base.outputs.cognito_domain
    # Absent until the base layer with M1.5 has been applied.
    github_secret_arns = try(data.terraform_remote_state.base.outputs.github_secret_arns, {})
  }
}
