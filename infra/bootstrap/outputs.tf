# Outputs contain account ids inside ARNs, so they are marked sensitive and
# never printed in CI logs of this public repository (decision 0016).

output "state_bucket" {
  description = "State bucket name, for backend.hcl."
  value       = aws_s3_bucket.state.id
  sensitive   = true
}

output "state_kms_key_arn" {
  description = "State KMS key, for backend.hcl."
  value       = aws_kms_key.state.arn
  sensitive   = true
}

output "ci_role_arns" {
  description = "Roles for GitHub Actions (stored as Actions variables in M0.7)."
  value = {
    plan  = aws_iam_role.ci_plan.arn
    apply = aws_iam_role.ci_apply.arn
  }
  sensitive = true
}

output "network" {
  description = "VPC and subnet ids per environment."
  value = {
    dev     = module.network_dev
    staging = module.network_staging
  }
  sensitive = true
}

output "ci_deploy_role_arns" {
  description = "CI deploy roles in the management account, by environment (GitHub secret AWS_CI_DEPLOY_ROLE_ARN in each GitHub environment)."
  value       = { for env, role in aws_iam_role.ci_deploy : env => role.arn }
}
