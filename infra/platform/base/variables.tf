variable "environment" {
  description = "dev or staging."
  type        = string
}

variable "region" {
  description = "AWS region (decision 0014)."
  type        = string
  default     = "eu-north-1"
}

variable "account_id" {
  description = "The environment's account id (git-ignored tfvars or CI secret; never committed, decision 0016)."
  type        = string

  validation {
    condition     = can(regex("^[0-9]{12}$", var.account_id))
    error_message = "A 12-digit account id."
  }
}

variable "deploy_role_arn" {
  description = "Role to assume in the environment's account (CI). Empty when the caller is already in that account (local admin SSO profile)."
  type        = string
  default     = ""
}

variable "cognito_domain_prefix" {
  description = "Cognito sign-in domain prefix (public; see the module)."
  type        = string
}

variable "image_registry" {
  description = "Hold the ECR repositories (dev)."
  type        = bool
  default     = false
}

variable "image_pull_account_ids" {
  description = "Accounts allowed to pull images (dev: staging's account)."
  type        = list(string)
  default     = []
}

variable "github_repository" {
  description = "Repository that manages this stack (tag)."
  type        = string
  default     = "shipsures/shipsure"
}
