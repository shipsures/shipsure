# Copy to backend.<env>-<layer>.hcl (git-ignored), for example backend.staging-base.hcl.
bucket       = "shipsure-tfstate-111111111111"
key          = "platform/staging/base/terraform.tfstate"
region       = "eu-north-1"
encrypt      = true
kms_key_id   = "arn:aws:kms:eu-north-1:111111111111:key/00000000-0000-0000-0000-000000000000"
use_lockfile = true
