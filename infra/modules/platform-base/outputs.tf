output "kms_key_arn" {
  description = "The environment's KMS key."
  value       = aws_kms_key.this.arn
}

output "queue_url" {
  description = "Job queue URL."
  value       = aws_sqs_queue.jobs.url
}

output "queue_arn" {
  description = "Job queue ARN."
  value       = aws_sqs_queue.jobs.arn
}

output "bucket_name" {
  description = "Object bucket."
  value       = aws_s3_bucket.objects.id
}

output "user_pool_id" {
  description = "Cognito user pool id."
  value       = aws_cognito_user_pool.this.id
}

output "user_pool_issuer" {
  description = "OIDC issuer of the user pool."
  value       = "https://cognito-idp.${local.region}.amazonaws.com/${aws_cognito_user_pool.this.id}"
}

output "cognito_domain" {
  description = "Cognito sign-in base URL."
  value       = "https://${aws_cognito_user_pool_domain.this.domain}.auth.${local.region}.amazoncognito.com"
}

output "image_repository_urls" {
  description = "ECR repository URLs by service (dev only)."
  value       = { for k, r in aws_ecr_repository.service : k => r.repository_url }
}

output "admin_setup_client_id" {
  description = "App client for scripts/admin-mfa.sh (owner only; cannot call the API)."
  value       = aws_cognito_user_pool_client.admin_setup.id
}

output "github_secret_arns" {
  description = "GitHub App secrets by name (github-app, github-webhook)."
  value       = { for k, v in aws_secretsmanager_secret.github : k => v.arn }
}
