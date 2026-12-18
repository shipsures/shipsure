variable "environment" {
  description = "Environment this account hosts: dev or staging."
  type        = string

  validation {
    condition     = contains(["dev", "staging"], var.environment)
    error_message = "Deploy roles exist for dev and staging only (production arrives in Phase 4)."
  }
}

variable "trusted_principal_arn" {
  description = "The management account's CI deploy role for this environment; the only principal that can assume this role."
  type        = string
}
