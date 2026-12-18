output "config_recorder_name" {
  description = "Name of the AWS Config recorder."
  value       = aws_config_configuration_recorder.this.name
}

output "ci_plan_role_arn" {
  description = "ARN of the CI plan role, if created."
  value       = try(aws_iam_role.ci_plan[0].arn, null)
}
