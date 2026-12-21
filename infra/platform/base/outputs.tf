output "kms_key_arn" {
  description = "The environment's KMS key."
  value       = module.base.kms_key_arn
}

output "queue_url" {
  description = "Job queue URL."
  value       = module.base.queue_url
}

output "queue_arn" {
  description = "Job queue ARN."
  value       = module.base.queue_arn
}

output "bucket_name" {
  description = "Object bucket."
  value       = module.base.bucket_name
}

output "user_pool_id" {
  description = "Cognito user pool id."
  value       = module.base.user_pool_id
}

output "user_pool_issuer" {
  description = "OIDC issuer."
  value       = module.base.user_pool_issuer
}

output "cognito_domain" {
  description = "Cognito sign-in base URL."
  value       = module.base.cognito_domain
}

output "image_repository_urls" {
  description = "ECR repositories (dev)."
  value       = module.base.image_repository_urls
}

output "github_secret_arns" {
  description = "GitHub App secrets by name (github-app, github-webhook)."
  value       = module.base.github_secret_arns
}
