# Account baseline in every account: S3 Block Public Access, default EBS
# encryption, IMDSv2, AWS Config to the log archive, and (members) a
# read-only role for CI plans.

locals {
  # Temporary environments churn network interfaces; not recording them keeps
  # Config costs inside the budget (decision 0013).
  churn_exclusions = ["AWS::EC2::NetworkInterface"]
}

module "baseline_management" {
  source = "../modules/account-baseline"

  config_bucket_name = aws_s3_bucket.logs.id

  depends_on = [aws_s3_bucket_policy.logs, aws_kms_key.logs]
}

module "baseline_log_archive" {
  source    = "../modules/account-baseline"
  providers = { aws = aws.log_archive }

  config_bucket_name                 = aws_s3_bucket.logs.id
  create_ci_plan_role                = true
  ci_plan_role_trusted_principal_arn = aws_iam_role.ci_plan.arn

  depends_on = [aws_s3_bucket_policy.logs, aws_kms_key.logs]
}

module "baseline_security" {
  source    = "../modules/account-baseline"
  providers = { aws = aws.security }

  config_bucket_name                 = aws_s3_bucket.logs.id
  create_ci_plan_role                = true
  ci_plan_role_trusted_principal_arn = aws_iam_role.ci_plan.arn

  depends_on = [aws_s3_bucket_policy.logs, aws_kms_key.logs]
}

module "baseline_cp_dev" {
  source    = "../modules/account-baseline"
  providers = { aws = aws.cp_dev }

  config_bucket_name                 = aws_s3_bucket.logs.id
  config_exclude_resource_types      = local.churn_exclusions
  create_ci_plan_role                = true
  ci_plan_role_trusted_principal_arn = aws_iam_role.ci_plan.arn

  depends_on = [aws_s3_bucket_policy.logs, aws_kms_key.logs]
}

module "baseline_cp_staging" {
  source    = "../modules/account-baseline"
  providers = { aws = aws.cp_staging }

  config_bucket_name                 = aws_s3_bucket.logs.id
  config_exclude_resource_types      = local.churn_exclusions
  create_ci_plan_role                = true
  ci_plan_role_trusted_principal_arn = aws_iam_role.ci_plan.arn

  depends_on = [aws_s3_bucket_policy.logs, aws_kms_key.logs]
}
