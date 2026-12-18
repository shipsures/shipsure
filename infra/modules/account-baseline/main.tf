# Per-account security baseline (docs/BRIEF.md §5): account-level S3 Block
# Public Access, default EBS encryption, IMDSv2 by default, AWS Config
# recording to the log archive, and an optional read-only role for CI plans.

data "aws_caller_identity" "this" {}

resource "aws_s3_account_public_access_block" "this" {
  block_public_acls       = true
  block_public_policy     = true
  ignore_public_acls      = true
  restrict_public_buckets = true
}

resource "aws_ebs_encryption_by_default" "this" {
  enabled = true
}

resource "aws_ec2_instance_metadata_defaults" "this" {
  http_tokens                 = "required"
  http_put_response_hop_limit = 2
}

# --- AWS Config ---------------------------------------------------------

resource "aws_iam_service_linked_role" "config" {
  aws_service_name = "config.amazonaws.com"
}

resource "aws_config_configuration_recorder" "this" {
  #checkov:skip=CKV2_AWS_48:cp-dev and cp-staging exclude network interfaces to keep recording costs in budget (decision 0013); other accounts record everything
  name     = "default"
  role_arn = aws_iam_service_linked_role.config.arn

  recording_group {
    all_supported                 = length(var.config_exclude_resource_types) == 0
    include_global_resource_types = length(var.config_exclude_resource_types) == 0

    dynamic "exclusion_by_resource_types" {
      for_each = length(var.config_exclude_resource_types) > 0 ? [1] : []
      content {
        resource_types = var.config_exclude_resource_types
      }
    }

    recording_strategy {
      use_only = length(var.config_exclude_resource_types) > 0 ? "EXCLUSION_BY_RESOURCE_TYPES" : "ALL_SUPPORTED_RESOURCE_TYPES"
    }
  }
}

resource "aws_config_delivery_channel" "this" {
  name           = "default"
  s3_bucket_name = var.config_bucket_name

  snapshot_delivery_properties {
    delivery_frequency = "TwentyFour_Hours"
  }

  depends_on = [aws_config_configuration_recorder.this]
}

resource "aws_config_configuration_recorder_status" "this" {
  name       = aws_config_configuration_recorder.this.name
  is_enabled = true

  depends_on = [aws_config_delivery_channel.this]
}

# --- Read-only role for CI plans ---------------------------------------

data "aws_iam_policy_document" "ci_plan_trust" {
  count = var.create_ci_plan_role ? 1 : 0

  statement {
    actions = ["sts:AssumeRole", "sts:TagSession"]
    principals {
      type        = "AWS"
      identifiers = [var.ci_plan_role_trusted_principal_arn]
    }
  }
}

# Plans need to read configuration, never data or secrets.
data "aws_iam_policy_document" "ci_plan_deny_data" {
  statement {
    sid    = "DenyDataAndSecretReads"
    effect = "Deny"
    actions = [
      "s3:GetObject",
      "s3:GetObjectVersion",
      "secretsmanager:GetSecretValue",
      "ssm:GetParameter",
      "ssm:GetParameters",
      "ssm:GetParametersByPath",
      "kms:Decrypt",
    ]
    resources = ["*"]
  }
}

resource "aws_iam_role" "ci_plan" {
  count = var.create_ci_plan_role ? 1 : 0

  name                 = var.ci_plan_role_name
  description          = "Read-only role assumed by the CI plan role in the management account."
  assume_role_policy   = data.aws_iam_policy_document.ci_plan_trust[0].json
  max_session_duration = 3600
}

resource "aws_iam_role_policy_attachment" "ci_plan_readonly" {
  count = var.create_ci_plan_role ? 1 : 0

  role       = aws_iam_role.ci_plan[0].name
  policy_arn = "arn:aws:iam::aws:policy/ReadOnlyAccess"
}

resource "aws_iam_role_policy" "ci_plan_deny_data" {
  count = var.create_ci_plan_role ? 1 : 0

  name   = "deny-data-and-secret-reads"
  role   = aws_iam_role.ci_plan[0].id
  policy = data.aws_iam_policy_document.ci_plan_deny_data.json
}
