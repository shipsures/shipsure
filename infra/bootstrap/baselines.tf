# Account baseline: S3 Block Public Access, default EBS encryption, IMDSv2,
# AWS Config recording to the log bucket (decision 0029: one account).
# Temporary environments churn network interfaces; not recording them keeps
# Config costs inside the budget. Recording is daily, not continuous
# (decision 0042): continuous recording of temporary environments cost
# USD 11.93 in three days of December 2026.

module "baseline" {
  source = "../modules/account-baseline"

  config_bucket_name            = aws_s3_bucket.logs.id
  config_exclude_resource_types = ["AWS::EC2::NetworkInterface"]
  config_recording_frequency    = "DAILY"

  depends_on = [aws_s3_bucket_policy.logs, aws_kms_key.state]
}

# AWS Config managed rules that stand in for Security Hub's checks on the
# Free plan (decision 0029). The Phase 0 gate needs every one compliant.
locals {
  config_rules = {
    root-mfa                   = "ROOT_ACCOUNT_MFA_ENABLED"
    root-no-access-key         = "IAM_ROOT_ACCESS_KEY_CHECK"
    s3-account-public-block    = "S3_ACCOUNT_LEVEL_PUBLIC_ACCESS_BLOCKS_PERIODIC"
    rds-encrypted              = "RDS_STORAGE_ENCRYPTED"
    rds-not-public             = "RDS_INSTANCE_PUBLIC_ACCESS_CHECK"
    cloudtrail-multi-region    = "MULTI_REGION_CLOUD_TRAIL_ENABLED"
    cloudtrail-file-validation = "CLOUD_TRAIL_LOG_FILE_VALIDATION_ENABLED"
    ebs-encryption-by-default  = "EC2_EBS_ENCRYPTION_BY_DEFAULT"
    no-open-ssh                = "INCOMING_SSH_DISABLED"
  }
}

resource "aws_config_config_rule" "managed" {
  for_each = local.config_rules

  name = "shipsure-${each.key}"

  source {
    owner             = "AWS"
    source_identifier = each.value
  }

  depends_on = [module.baseline]
}
