variable "region" {
  description = "The platform's only region (decision 0014)."
  type        = string
  default     = "eu-north-1"

  validation {
    condition     = var.region == "eu-north-1"
    error_message = "Shipsure runs in eu-north-1 only (decision 0014). Changing it needs a decision note."
  }
}

variable "account_ids" {
  description = "Account ids by role. Kept in a git-ignored tfvars file or CI variables, never committed (decision 0016)."
  type = object({
    management  = string
    log_archive = string
    security    = string
    cp_dev      = string
    cp_staging  = string
  })

  validation {
    condition     = alltrue([for id in values(var.account_ids) : can(regex("^[0-9]{12}$", id))])
    error_message = "Every account id must be 12 digits."
  }
}

variable "alert_email" {
  description = "Owner's alert address for budgets, anomalies and security findings (ALERT_EMAIL)."
  type        = string
  sensitive   = true

  validation {
    condition     = can(regex("^[^@\\s]+@[^@\\s]+\\.[^@\\s]+$", var.alert_email))
    error_message = "alert_email must be an email address."
  }
}

variable "member_role_name" {
  description = "Role assumed in member accounts. OrganizationAccountAccessRole for applies; shipsure-ci-plan-readonly for CI plans."
  type        = string
  default     = "OrganizationAccountAccessRole"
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

variable "monthly_budget_usd" {
  description = "Organisation development budget (decision 0013)."
  type        = number
  default     = 60
}

variable "account_budgets_usd" {
  description = "Per-account monthly budgets, for early warnings by account."
  type        = map(number)
  default = {
    management  = 5
    log_archive = 5
    security    = 15
    cp_dev      = 25
    cp_staging  = 25
  }
}

variable "anomaly_monitor_arn" {
  description = "ARN of the AWS-created Default-Services-Monitor, imported into code."
  type        = string
}

variable "anomaly_subscription_arn" {
  description = "ARN of the AWS-created Default-Services-Subscription, imported into code."
  type        = string
}

variable "anomaly_alert_threshold_usd" {
  description = "Email when an anomaly's total impact reaches this amount."
  type        = number
  default     = 5
}
