output "role_arn" {
  description = "Deploy role ARN."
  value       = aws_iam_role.deploy.arn
}

output "boundary_arn" {
  description = "Permissions boundary every runtime role must carry."
  value       = aws_iam_policy.runtime_boundary.arn
}
