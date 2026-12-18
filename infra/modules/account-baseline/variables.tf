variable "config_bucket_name" {
  description = "Log-archive bucket that receives AWS Config snapshots and history."
  type        = string
}

variable "config_exclude_resource_types" {
  description = "Resource types not recorded by AWS Config. Used in temporary-environment accounts to keep recording costs low (decision 0013). Empty records everything."
  type        = list(string)
  default     = []
}

variable "create_ci_plan_role" {
  description = "Create a read-only role for CI plans in this account."
  type        = bool
  default     = false
}

variable "ci_plan_role_trusted_principal_arn" {
  description = "Principal (the management account's CI plan role) allowed to assume the CI plan role. Required when create_ci_plan_role is true."
  type        = string
  default     = null
}

variable "ci_plan_role_name" {
  description = "Name of the CI plan role in this account."
  type        = string
  default     = "shipsure-ci-plan-readonly"
}
