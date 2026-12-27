# Per-account security baseline (docs/BRIEF.md §5): account-level S3 Block
# Public Access, default EBS encryption, IMDSv2 by default, AWS Config
# recording to the log bucket.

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
  #checkov:skip=CKV2_AWS_48:Resource types that only temporary environments create are not recorded, to keep recording costs in budget (decisions 0013, 0029, 0049)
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

  # CONTINUOUS records every change; DAILY records each changed resource at
  # most once a day (decision 0042).
  recording_mode {
    recording_frequency = var.config_recording_frequency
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
