variable "environment" {
  description = "Environment this role deploys: dev or staging."
  type        = string

  validation {
    condition     = contains(["dev", "staging"], var.environment)
    error_message = "Deploy roles exist for dev and staging only (production arrives in Phase 4)."
  }
}

variable "oidc_provider_arn" {
  description = "GitHub's OIDC provider in this account."
  type        = string
}

variable "oidc_subject" {
  description = "The only GitHub OIDC subject allowed to assume the role: the GitHub environment named after var.environment."
  type        = string
}

variable "state_bucket_arn" {
  description = "State bucket; the role reads and writes only platform/<environment>/ in it."
  type        = string
}

variable "state_kms_key_arn" {
  description = "Key that encrypts the state."
  type        = string
}

variable "ci_boundary_arn" {
  description = "The CI permissions boundary (decision 0029), attached to the deploy role."
  type        = string
}
