variable "name" {
  description = "Environment name, for example dev or staging."
  type        = string
}

variable "cidr_block" {
  description = "VPC CIDR, a /16."
  type        = string
}

variable "az_count" {
  description = "Number of availability zones. The ALB needs at least two."
  type        = number
  default     = 2
}
