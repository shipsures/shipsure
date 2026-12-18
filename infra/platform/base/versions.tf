terraform {
  required_version = "~> 1.13.0"

  required_providers {
    aws = {
      source  = "hashicorp/aws"
      version = "6.75.0"
    }
  }

  # Partial configuration: one state per environment,
  # key platform/<env>/base/terraform.tfstate (see ../README.md).
  backend "s3" {}
}
