variable "name" {
  description = "Environment name, for example dev or staging."
  type        = string
}

variable "cidr_block" {
  description = "VPC CIDR, a /16."
  type        = string
}

variable "azs" {
  description = "Availability zones, pinned explicitly. The ALB needs at least two."
  type        = list(string)

  validation {
    condition     = length(var.azs) >= 2
    error_message = "At least two availability zones are required for the load balancer."
  }
}
