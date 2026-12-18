terraform {
  required_version = "~> 1.13.0"

  required_providers {
    aws = {
      source  = "hashicorp/aws"
      version = "6.75.0"
    }
  }

  # Partial configuration: bucket, key and KMS key come from a git-ignored
  # backend.hcl (see README.md). The first apply uses local state.
  backend "s3" {}
}
