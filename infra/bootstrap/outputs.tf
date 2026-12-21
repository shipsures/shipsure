# Outputs contain the account id inside ARNs, so they are marked sensitive
# and never printed in CI logs of this public repository (decision 0016).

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
  description = "Roles for GitHub Actions: AWS_CI_PLAN_ROLE_ARN, AWS_CI_APPLY_ROLE_ARN, and AWS_CI_DEPLOY_ROLE_ARN per GitHub environment."
  value = {
    plan   = aws_iam_role.ci_plan.arn
    apply  = aws_iam_role.ci_apply.arn
    deploy = { for env, r in module.deploy_role : env => r.role_arn }
  }
  sensitive = true
}

output "readonly_role_arn" {
  description = "The owner's day-to-day read-only role."
  value       = aws_iam_role.readonly.arn
  sensitive   = true
}

output "network" {
  description = "VPC and subnet ids per environment."
  value       = module.network
  sensitive   = true
}

output "sandbox_network" {
  description = "Sandbox VPC and subnet ids per environment (decision 0041)."
  value       = module.sandbox_network
  sensitive   = true
}
