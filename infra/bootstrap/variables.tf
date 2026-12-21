variable "region" {
  description = "The platform's only region (decision 0014)."
  type        = string
  default     = "eu-north-1"

  validation {
    condition     = var.region == "eu-north-1"
    error_message = "Shipsure runs in eu-north-1 only (decision 0014). Changing it needs a decision note."
  }
}

variable "account_id" {
  description = "The one AWS account (decision 0029). Kept in a git-ignored tfvars file or CI secret, never committed (decision 0016)."
  type        = string

  validation {
    condition     = can(regex("^[0-9]{12}$", var.account_id))
    error_message = "The account id must be 12 digits."
  }
}

variable "alert_email" {
  description = "Owner's alert address for budgets, anomalies and security alerts (ALERT_EMAIL)."
  type        = string
  sensitive   = true

  validation {
    condition     = can(regex("^[^@\\s]+@[^@\\s]+\\.[^@\\s]+$", var.alert_email))
    error_message = "alert_email must be an email address."
  }
}

variable "owner_role_name" {
  description = "The AWS-managed role the owner signs in to (decision 0029). It may assume shipsure-readonly."
  type        = string
  default     = "AccountFullAccessRole"
}

variable "owner_role_path" {
  description = "Path of the AWS-managed owner role."
  type        = string
  default     = "/managed/"
}

variable "github_repository" {
  description = "Repository allowed to use the CI roles."
  type        = string
  default     = "shipsures/shipsure"
}

variable "github_oidc_subject_prefix" {
  description = "Prefix of GitHub's OIDC subject claim for this repository. The repository uses immutable subjects, which include the owner and repository ids (public identifiers), so a deleted and re-created repository with the same name cannot assume these roles. Read with: gh api repos/shipsures/shipsure/actions/oidc/customization/sub"
  type        = string
  default     = "repo:shipsures@370726331/shipsure@1502058015"
}

variable "environments" {
  description = "Platform environments in this account, each with its own deploy role, platform VPC and sandbox VPC (decisions 0029, 0041)."
  type        = map(object({ cidr_block = string, sandbox_cidr_block = string }))
  default = {
    dev     = { cidr_block = "10.10.0.0/16", sandbox_cidr_block = "10.110.0.0/16" }
    staging = { cidr_block = "10.20.0.0/16", sandbox_cidr_block = "10.120.0.0/16" }
  }
}

variable "monthly_budget_usd" {
  description = "Monthly budget of actual usage, credits not counted (decision 0029: about USD 15 while on the Free plan)."
  type        = number
  default     = 15
}

variable "anomaly_alert_threshold_usd" {
  description = "Email when an anomaly's total impact reaches this amount."
  type        = number
  default     = 3
}
