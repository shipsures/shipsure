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
  description = "The environment's account id (git-ignored tfvars or CI secret; decision 0016)."
  type        = string

  validation {
    condition     = can(regex("^[0-9]{12}$", var.account_id))
    error_message = "A 12-digit account id."
  }
}

variable "deploy_role_arn" {
  description = "Role to assume in the environment's account (CI). Empty when the caller is already in that account."
  type        = string
  default     = ""
}

variable "base_state" {
  description = "Where the base layer's state is (bucket, key, region), to read its outputs."
  type = object({
    bucket = string
    key    = string
    region = string
  })
}

variable "images" {
  description = "Image references by service, pinned by digest."
  type = object({
    api       = string
    worker    = string
    web       = string
    collector = string
    # Decision 0041.
    egress_proxy  = string
    preview_proxy = string
    model_proxy   = string
    sandbox       = string
  })
}

variable "expires_at" {
  description = "UTC time (RFC 3339) after which the reaper destroys this runtime (decision 0025)."
  type        = string

  validation {
    condition     = can(formatdate("YYYY", var.expires_at))
    error_message = "An RFC 3339 timestamp, for example 2026-12-19T12:00:00Z."
  }
}

variable "github_repository" {
  description = "Repository that manages this stack (tag)."
  type        = string
  default     = "shipsures/shipsure"
}

variable "agent_model" {
  description = "The model the alias `agent` maps to. Null keeps the module's default; the evaluation suite sets it per run (decision 0047)."
  type        = string
  default     = null
}
