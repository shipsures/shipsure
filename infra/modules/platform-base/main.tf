# The always-on part of an environment (decision 0025, "base" layer): one
# KMS key, the job queue and its dead-letter queue, the object bucket, the
# Cognito user pool and, in dev only, the image repositories. Free or
# nearly free while idle (the KMS key is about USD 1 per month). The costly
# "runtime" layer is created and destroyed around it.

data "aws_caller_identity" "current" {}
data "aws_partition" "current" {}
data "aws_region" "current" {}

locals {
  account   = data.aws_caller_identity.current.account_id
  partition = data.aws_partition.current.partition
  region    = data.aws_region.current.region
  prefix    = "shipsure-${var.environment}"
  services  = ["api", "worker", "web", "collector", "egress-proxy", "preview-proxy", "model-proxy", "sandbox"]
}

# --- KMS --------------------------------------------------------------------

data "aws_iam_policy_document" "key" {
  #checkov:skip=CKV_AWS_109:Key policy: "*" is this key; the account root delegates to IAM, and the runtime boundary limits use by tag
  #checkov:skip=CKV_AWS_111:Key policy: "*" is this key
  #checkov:skip=CKV_AWS_356:Key policy: "*" is this key
  statement {
    sid       = "AccountRootDelegatesToIam"
    actions   = ["kms:*"]
    resources = ["*"]
    principals {
      type        = "AWS"
      identifiers = ["arn:${local.partition}:iam::${local.account}:root"]
    }
  }

  statement {
    sid       = "CloudWatchLogs"
    actions   = ["kms:Encrypt", "kms:Decrypt", "kms:ReEncrypt*", "kms:GenerateDataKey*", "kms:Describe*"]
    resources = ["*"]
    principals {
      type        = "Service"
      identifiers = ["logs.${local.region}.amazonaws.com"]
    }
    condition {
      test     = "ArnLike"
      variable = "kms:EncryptionContext:aws:logs:arn"
      values   = ["arn:${local.partition}:logs:${local.region}:${local.account}:log-group:/shipsure/${var.environment}/*"]
    }
  }
}

resource "aws_kms_key" "this" {
  description             = "${local.prefix}: queues, bucket, database, secrets and logs"
  enable_key_rotation     = true
  deletion_window_in_days = 7
  policy                  = data.aws_iam_policy_document.key.json
}

resource "aws_kms_alias" "this" {
  name          = "alias/${local.prefix}"
  target_key_id = aws_kms_key.this.key_id
}

# --- Queue and dead-letter queue -------------------------------------------

resource "aws_sqs_queue" "jobs_dlq" {
  name                              = "${local.prefix}-jobs-dlq"
  kms_master_key_id                 = aws_kms_key.this.arn
  kms_data_key_reuse_period_seconds = 3600
  message_retention_seconds         = 1209600 # 14 days, the maximum
}

resource "aws_sqs_queue" "jobs" {
  name                              = "${local.prefix}-jobs"
  kms_master_key_id                 = aws_kms_key.this.arn
  kms_data_key_reuse_period_seconds = 3600
  visibility_timeout_seconds        = 60
  receive_wait_time_seconds         = 20
  message_retention_seconds         = 345600 # 4 days
  redrive_policy = jsonencode({
    deadLetterTargetArn = aws_sqs_queue.jobs_dlq.arn
    maxReceiveCount     = 5
  })
}

data "aws_iam_policy_document" "queue_tls" {
  for_each = { jobs = aws_sqs_queue.jobs.arn, jobs_dlq = aws_sqs_queue.jobs_dlq.arn }

  statement {
    sid       = "DenyInsecureTransport"
    effect    = "Deny"
    actions   = ["sqs:*"]
    resources = [each.value]
    principals {
      type        = "*"
      identifiers = ["*"]
    }
    condition {
      test     = "Bool"
      variable = "aws:SecureTransport"
      values   = ["false"]
    }
  }
}

resource "aws_sqs_queue_policy" "tls" {
  for_each  = { jobs = aws_sqs_queue.jobs.id, jobs_dlq = aws_sqs_queue.jobs_dlq.id }
  queue_url = each.value
  policy    = data.aws_iam_policy_document.queue_tls[each.key].json
}

# --- Object bucket ------------------------------------------------------------

resource "aws_s3_bucket" "objects" {
  #checkov:skip=CKV_AWS_18:Access logging to the log archive is added with the observability baseline (M0.9); the organisation trail records management events
  #checkov:skip=CKV_AWS_144:No cross-region replication for dev and staging (decision 0025)
  #checkov:skip=CKV2_AWS_62:No consumer for bucket event notifications yet
  bucket        = "${local.prefix}-objects-${local.account}"
  force_destroy = true # dev and staging hold test data only
}

resource "aws_s3_bucket_ownership_controls" "objects" {
  bucket = aws_s3_bucket.objects.id
  rule {
    object_ownership = "BucketOwnerEnforced"
  }
}

resource "aws_s3_bucket_public_access_block" "objects" {
  bucket                  = aws_s3_bucket.objects.id
  block_public_acls       = true
  block_public_policy     = true
  ignore_public_acls      = true
  restrict_public_buckets = true
}

resource "aws_s3_bucket_versioning" "objects" {
  bucket = aws_s3_bucket.objects.id
  versioning_configuration {
    status = "Enabled"
  }
}

resource "aws_s3_bucket_server_side_encryption_configuration" "objects" {
  bucket = aws_s3_bucket.objects.id
  rule {
    apply_server_side_encryption_by_default {
      sse_algorithm     = "aws:kms"
      kms_master_key_id = aws_kms_key.this.arn
    }
    bucket_key_enabled = true
  }
}

resource "aws_s3_bucket_lifecycle_configuration" "objects" {
  bucket = aws_s3_bucket.objects.id
  rule {
    id     = "expire-test-data"
    status = "Enabled"
    filter {}
    expiration {
      days = 30
    }
    noncurrent_version_expiration {
      noncurrent_days = 7
    }
    abort_incomplete_multipart_upload {
      days_after_initiation = 1
    }
  }
}

data "aws_iam_policy_document" "objects_tls" {
  statement {
    sid       = "DenyInsecureTransport"
    effect    = "Deny"
    actions   = ["s3:*"]
    resources = [aws_s3_bucket.objects.arn, "${aws_s3_bucket.objects.arn}/*"]
    principals {
      type        = "*"
      identifiers = ["*"]
    }
    condition {
      test     = "Bool"
      variable = "aws:SecureTransport"
      values   = ["false"]
    }
  }
}

resource "aws_s3_bucket_policy" "objects" {
  bucket = aws_s3_bucket.objects.id
  policy = data.aws_iam_policy_document.objects_tls.json
}

# --- Cognito user pool -------------------------------------------------------

resource "aws_cognito_user_pool" "this" {
  name                = local.prefix
  deletion_protection = "INACTIVE" # dev and staging hold test users only
  mfa_configuration   = "OPTIONAL"
  username_attributes = ["email"]

  admin_create_user_config {
    allow_admin_create_user_only = true # no self sign-up in dev and staging
  }

  password_policy {
    minimum_length                   = 14
    require_lowercase                = true
    require_uppercase                = true
    require_numbers                  = true
    require_symbols                  = true
    temporary_password_validity_days = 3
  }

  software_token_mfa_configuration {
    enabled = true
  }

  account_recovery_setting {
    recovery_mechanism {
      name     = "verified_email"
      priority = 1
    }
  }
}

# Platform admins (decision 0037). The API lets a member of this group use
# the admin routes only with an authenticator app set up. Members are added
# by the owner (docs/runbooks/platform-admins.md), never by code.
resource "aws_cognito_user_group" "admins" {
  name         = "admins"
  user_pool_id = aws_cognito_user_pool.this.id
  description  = "Platform admins; admin routes also need an authenticator app"
}

# Used only by scripts/admin-mfa.sh, run by the owner with their own AWS
# sign-in, to set up an authenticator app for a platform admin (managed
# login offers no setup while MFA is optional). No OAuth, no hosted pages,
# five-minute tokens. The API accepts only the web client's tokens, so a
# token from this client cannot call it.
resource "aws_cognito_user_pool_client" "admin_setup" {
  name                          = "${local.prefix}-admin-setup"
  user_pool_id                  = aws_cognito_user_pool.this.id
  generate_secret               = false
  explicit_auth_flows           = ["ALLOW_ADMIN_USER_PASSWORD_AUTH", "ALLOW_REFRESH_TOKEN_AUTH"]
  prevent_user_existence_errors = "ENABLED"
  enable_token_revocation       = true
  access_token_validity         = 5
  id_token_validity             = 5
  refresh_token_validity        = 60

  token_validity_units {
    access_token  = "minutes"
    id_token      = "minutes"
    refresh_token = "minutes"
  }
}

resource "aws_cognito_user_pool_domain" "this" {
  domain                = var.cognito_domain_prefix
  user_pool_id          = aws_cognito_user_pool.this.id
  managed_login_version = 2
}

# --- Image repositories (dev only) ------------------------------------------

resource "aws_ecr_repository" "service" {
  #checkov:skip=CKV_AWS_136:AES-256 (ECR default) so staging can pull across accounts without a shared KMS key; images hold no secrets
  for_each = var.image_registry ? toset(local.services) : toset([])

  name                 = "shipsure-${each.key}"
  image_tag_mutability = "IMMUTABLE"
  force_delete         = false

  image_scanning_configuration {
    scan_on_push = true
  }

  encryption_configuration {
    encryption_type = "AES256"
  }
}

resource "aws_ecr_lifecycle_policy" "service" {
  for_each   = aws_ecr_repository.service
  repository = each.value.name
  policy = jsonencode({
    rules = [{
      rulePriority = 1
      description  = "Keep the 30 most recent images"
      selection    = { tagStatus = "any", countType = "imageCountMoreThan", countNumber = 30 }
      action       = { type = "expire" }
    }]
  })
}

data "aws_iam_policy_document" "pull" {
  count = var.image_registry && length(var.image_pull_account_ids) > 0 ? 1 : 0

  statement {
    sid = "PullFromOtherEnvironments"
    actions = [
      "ecr:BatchCheckLayerAvailability",
      "ecr:BatchGetImage",
      "ecr:GetDownloadUrlForLayer",
    ]
    principals {
      type        = "AWS"
      identifiers = [for id in var.image_pull_account_ids : "arn:${local.partition}:iam::${id}:root"]
    }
  }
}

resource "aws_ecr_repository_policy" "pull" {
  for_each   = length(data.aws_iam_policy_document.pull) > 0 ? aws_ecr_repository.service : {}
  repository = each.value.name
  policy     = data.aws_iam_policy_document.pull[0].json
}

# --- GitHub App (M1.5, decision 0040) ----------------------------------------

# Values are stored by the owner (docs/runbooks/github-app.md), never by
# code; they outlive each temporary runtime.
#   github-app: {"app_id", "installation_id", "private_key"}. Read at run
#     time by the worker's task role only.
#   github-webhook: the App's webhook secret. Read at run time by the API's
#     task role only.
resource "aws_secretsmanager_secret" "github" {
  #checkov:skip=CKV2_AWS_57:A GitHub App key cannot be rotated by Secrets Manager; the owner rotates it in GitHub (runbook)
  for_each = toset(["github-app", "github-webhook"])

  name                    = "${local.prefix}-${each.key}"
  description             = "GitHub App ${each.key == "github-app" ? "credentials (worker only)" : "webhook secret (API only)"}"
  kms_key_id              = aws_kms_key.this.arn
  recovery_window_in_days = 7
}
