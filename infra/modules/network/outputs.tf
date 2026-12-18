output "vpc_id" {
  description = "VPC id."
  value       = aws_vpc.this.id
}

output "public_subnet_ids" {
  description = "Subnets for the load balancer only."
  value       = aws_subnet.public[*].id
}

output "private_subnet_ids" {
  description = "Subnets for services."
  value       = aws_subnet.private[*].id
}

output "data_subnet_ids" {
  description = "Subnets for databases."
  value       = aws_subnet.data[*].id
}

output "private_route_table_id" {
  description = "Route table for private and data subnets (for gateway endpoints)."
  value       = aws_route_table.private.id
}
