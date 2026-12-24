# Copy to <env>.tfvars (git-ignored). Placeholders only.
environment = "staging"
account_id  = "111111111111"
base_state = {
  bucket = "shipsure-tfstate-111111111111"
  key    = "platform/staging/base/terraform.tfstate"
  region = "eu-north-1"
}
images = {
  api           = "111111111111.dkr.ecr.eu-north-1.amazonaws.com/shipsure-api@sha256:0000000000000000000000000000000000000000000000000000000000000000"
  worker        = "111111111111.dkr.ecr.eu-north-1.amazonaws.com/shipsure-worker@sha256:0000000000000000000000000000000000000000000000000000000000000000"
  web           = "111111111111.dkr.ecr.eu-north-1.amazonaws.com/shipsure-web@sha256:0000000000000000000000000000000000000000000000000000000000000000"
  collector     = "111111111111.dkr.ecr.eu-north-1.amazonaws.com/shipsure-collector@sha256:0000000000000000000000000000000000000000000000000000000000000000"
  egress_proxy  = "111111111111.dkr.ecr.eu-north-1.amazonaws.com/shipsure-egress-proxy@sha256:0000000000000000000000000000000000000000000000000000000000000000"
  preview_proxy = "111111111111.dkr.ecr.eu-north-1.amazonaws.com/shipsure-preview-proxy@sha256:0000000000000000000000000000000000000000000000000000000000000000"
  model_proxy   = "111111111111.dkr.ecr.eu-north-1.amazonaws.com/shipsure-model-proxy@sha256:0000000000000000000000000000000000000000000000000000000000000000"
  sandbox       = "111111111111.dkr.ecr.eu-north-1.amazonaws.com/shipsure-sandbox@sha256:0000000000000000000000000000000000000000000000000000000000000000"
}
expires_at = "2026-12-19T12:00:00Z"
