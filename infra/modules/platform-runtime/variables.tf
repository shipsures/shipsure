variable "environment" {
  description = "dev or staging."
  type        = string

  validation {
    condition     = contains(["dev", "staging"], var.environment)
    error_message = "Runtime layers exist for dev and staging only until Phase 4."
  }
}

variable "images" {
  description = "Image references by service, pinned by digest (repository@sha256:...)."
  type = object({
    api       = string
    worker    = string
    web       = string
    collector = string
    # Decision 0041.
    egress_proxy  = string
    preview_proxy = string
    sandbox       = string
  })

  validation {
    condition     = alltrue([for i in values(var.images) : can(regex("@sha256:[0-9a-f]{64}$", i))])
    error_message = "Every image must be pinned by digest (build once, promote the same digest)."
  }
}

variable "base" {
  description = "Outputs of the environment's base layer."
  type = object({
    kms_key_arn      = string
    queue_url        = string
    queue_arn        = string
    bucket_name      = string
    user_pool_id     = string
    user_pool_issuer = string
    cognito_domain   = string
    # github-app and github-webhook (M1.5); empty before the base layer has them.
    github_secret_arns = map(string)
  })
}

variable "github_org" {
  description = "GitHub organisation that holds the app repositories (decision 0033)."
  type        = string
  default     = "shipsures-apps"
}

variable "db_instance_class" {
  description = "RDS instance class (decision 0025: the smallest Graviton class)."
  type        = string
  default     = "db.t4g.micro"
}

variable "postgres_version" {
  description = "RDS PostgreSQL engine version."
  type        = string
  default     = "18.7"
}

variable "github_repository" {
  description = "Repository whose docs/runbooks the alarms link to (public, decision 0016)."
  type        = string
  default     = "shipsures/shipsure"
}
