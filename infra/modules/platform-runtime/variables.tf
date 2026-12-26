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
    # Decision 0045.
    model_proxy = string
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

# --- The model proxy (decision 0045) -----------------------------------------
# Prices are standard on-demand prices in eu-north-1, USD per million tokens
# (AWS Price List API, 2026-12-24); the deploy checks them against the API.

variable "models" {
  description = "Models the model proxy may call, by Bedrock model id, with their prices."
  type = map(object({
    input_usd_per_million  = string
    output_usd_per_million = string
  }))
  default = {
    "qwen.qwen3-coder-480b-a35b-v1:0" = { input_usd_per_million = "0.45", output_usd_per_million = "1.80" }
    "mistral.devstral-2-123b"         = { input_usd_per_million = "0.48", output_usd_per_million = "2.40" }
    "deepseek.v3.2"                   = { input_usd_per_million = "0.74", output_usd_per_million = "2.22" }
  }
}

variable "agent_model" {
  description = "The model the alias `agent` maps to (M1.9 chooses it in its own note)."
  type        = string
  default     = "qwen.qwen3-coder-480b-a35b-v1:0"
  # A caller passing null gets the default (the root layer does unless the
  # evaluation suite sets a model).
  nullable = false

  validation {
    condition     = contains(["qwen.qwen3-coder-480b-a35b-v1:0", "mistral.devstral-2-123b", "deepseek.v3.2"], var.agent_model)
    error_message = "The agent model must be one of the allowed models."
  }
}

variable "model_budgets" {
  description = "Spend limits in USD (decision 0045 §6). The platform limit is the hard monthly cap (decision 0033)."
  type = object({
    session_usd   = string
    workspace_usd = string
    platform_usd  = string
  })
  default = {
    session_usd   = "1.00"
    workspace_usd = "2.00"
    platform_usd  = "5.00"
  }
}
