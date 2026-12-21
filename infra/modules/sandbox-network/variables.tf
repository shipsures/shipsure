variable "name" {
  description = "Environment name, for example dev or staging."
  type        = string
}

variable "cidr_block" {
  description = "Sandbox VPC CIDR, a /16 that does not overlap the platform VPC."
  type        = string
}

variable "azs" {
  description = "Availability zones, pinned explicitly. The preview load balancer needs at least two."
  type        = list(string)

  validation {
    condition     = length(var.azs) >= 2
    error_message = "At least two availability zones are required for the load balancer."
  }
}
