variable "environment" {
  description = "dev or staging."
  type        = string

  validation {
    condition     = contains(["dev", "staging"], var.environment)
    error_message = "Platform layers exist for dev and staging only until Phase 4."
  }
}

variable "cognito_domain_prefix" {
  description = "Prefix of the Cognito sign-in domain (<prefix>.auth.<region>.amazoncognito.com). Public and globally unique in the region; never contains an account id."
  type        = string

  validation {
    condition     = can(regex("^[a-z0-9-]{3,63}$", var.cognito_domain_prefix)) && !can(regex("[0-9]{12}", var.cognito_domain_prefix))
    error_message = "Lower-case letters, digits and hyphens, 3–63 characters, and no account id."
  }
}

variable "image_registry" {
  description = "Create the ECR repositories here (cp-dev only; staging pulls the same digests)."
  type        = bool
  default     = false
}

variable "image_pull_account_ids" {
  description = "Other accounts allowed to pull images (staging's account, from git-ignored settings)."
  type        = list(string)
  default     = []
}
