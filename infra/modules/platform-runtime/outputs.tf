output "public_url" {
  description = "Where users reach this environment (decision 0026)."
  value       = local.public_origin
}

output "cluster" {
  description = "ECS cluster name."
  value       = aws_ecs_cluster.this.name
}

output "migrate_task_definition" {
  description = "Task definition for the one-off migration task."
  value       = aws_ecs_task_definition.this["migrate"].arn
}

output "github_check_task_definition" {
  description = "One-off check against the real apps organisation (M1.5)."
  value       = aws_ecs_task_definition.this["github-check"].arn
}

output "migrate_network" {
  description = "Subnets and security group for the migration task."
  value = {
    subnets         = local.private_subnets
    security_groups = [aws_security_group.worker.id]
  }
}

output "services" {
  description = "ECS service names."
  value       = [for s in aws_ecs_service.this : s.name]
}

output "user_pool_id" {
  description = "The environment's Cognito user pool (for the deploy check's test user)."
  value       = var.base.user_pool_id
}
