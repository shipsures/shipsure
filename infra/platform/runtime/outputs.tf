output "public_url" {
  description = "Where users reach this environment."
  value       = module.runtime.public_url
}

output "cluster" {
  description = "ECS cluster."
  value       = module.runtime.cluster
}

output "migrate_task_definition" {
  description = "One-off migration task definition."
  value       = module.runtime.migrate_task_definition
}

output "github_check_task_definition" {
  description = "One-off check against the real apps organisation (M1.5)."
  value       = module.runtime.github_check_task_definition
}

output "migrate_network" {
  description = "Network for the migration task."
  value       = module.runtime.migrate_network
}

output "services" {
  description = "ECS services."
  value       = module.runtime.services
}

output "expires_at" {
  description = "When the reaper destroys this runtime (decision 0025)."
  value       = var.expires_at
}

output "user_pool_id" {
  description = "Cognito user pool for the deploy check's test user."
  value       = module.runtime.user_pool_id
}
