# Management account: credentials from the environment (SSO profile
# shipsure-mgmt-admin locally, OIDC role in CI). Member accounts are reached
# by assuming var.member_role_name. allowed_account_ids stops a run against
# any other AWS account on the machine.

provider "aws" {
  region              = var.region
  allowed_account_ids = [var.account_ids.management]

  default_tags {
    tags = merge(local.base_tags, { environment = "shared" })
  }
}

provider "aws" {
  alias               = "log_archive"
  region              = var.region
  allowed_account_ids = [var.account_ids.log_archive]

  assume_role {
    role_arn     = local.member_role_arn.log_archive
    session_name = "opentofu-bootstrap"
  }

  default_tags {
    tags = merge(local.base_tags, { environment = "shared" })
  }
}

provider "aws" {
  alias               = "security"
  region              = var.region
  allowed_account_ids = [var.account_ids.security]

  assume_role {
    role_arn     = local.member_role_arn.security
    session_name = "opentofu-bootstrap"
  }

  default_tags {
    tags = merge(local.base_tags, { environment = "shared" })
  }
}

provider "aws" {
  alias               = "cp_dev"
  region              = var.region
  allowed_account_ids = [var.account_ids.cp_dev]

  assume_role {
    role_arn     = local.member_role_arn.cp_dev
    session_name = "opentofu-bootstrap"
  }

  default_tags {
    tags = merge(local.base_tags, { environment = "dev" })
  }
}

provider "aws" {
  alias               = "cp_staging"
  region              = var.region
  allowed_account_ids = [var.account_ids.cp_staging]

  assume_role {
    role_arn     = local.member_role_arn.cp_staging
    session_name = "opentofu-bootstrap"
  }

  default_tags {
    tags = merge(local.base_tags, { environment = "staging" })
  }
}
