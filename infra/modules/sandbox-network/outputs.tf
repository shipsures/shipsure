output "vpc_id" {
  description = "Sandbox VPC id."
  value       = aws_vpc.this.id
}

output "public_subnet_ids" {
  description = "Subnets for the proxies and the preview load balancer."
  value       = aws_subnet.public[*].id
}

output "sandbox_subnet_ids" {
  description = "Subnets for sandbox tasks: no route out."
  value       = aws_subnet.sandbox[*].id
}
