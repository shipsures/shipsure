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
  value       = concat([for s in aws_ecs_service.this : s.name], [for s in aws_ecs_service.proxy : s.name])
}

output "user_pool_id" {
  description = "The environment's Cognito user pool (for the deploy check's test user)."
  value       = var.base.user_pool_id
}

output "preview_url" {
  description = "The preview proxy's own address (decision 0041)."
  value       = local.preview_origin
}

output "sandbox_check" {
  description = "The deploy's sandbox check (decision 0041): task definition, cluster and network."
  value = {
    task_definition = aws_ecs_task_definition.sandbox_check.arn
    cluster         = aws_ecs_cluster.sandbox.name
    subnets         = local.sandbox_subnets
    security_groups = [aws_security_group.sandbox.id]
  }
}

output "model_url" {
  description = "The model proxy's own address (decision 0045)."
  value       = "https://${local.model_host}"
}

output "models" {
  description = "The models the model proxy may call, with their prices, and the agent's model (decision 0045)."
  value = {
    allowed = var.models
    agent   = var.agent_model
  }
}
