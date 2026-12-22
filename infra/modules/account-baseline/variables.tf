variable "config_bucket_name" {
  description = "Bucket that receives AWS Config snapshots and history."
  type        = string
}

variable "config_exclude_resource_types" {
  description = "Resource types not recorded by AWS Config. Used in temporary-environment accounts to keep recording costs low (decision 0013). Empty records everything."
  type        = list(string)
  default     = []
}

variable "config_recording_frequency" {
  description = "AWS Config recording frequency: CONTINUOUS or DAILY (decision 0042)."
  type        = string
  default     = "CONTINUOUS"

  validation {
    condition     = contains(["CONTINUOUS", "DAILY"], var.config_recording_frequency)
    error_message = "CONTINUOUS or DAILY."
  }
}
