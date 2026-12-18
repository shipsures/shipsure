locals {
  # Member account names, checked against the organisation before any change.
  member_account_names = {
    log_archive = "shipsure-log-archive"
    security    = "shipsure-security"
    cp_dev      = "shipsure-cp-dev"
    cp_staging  = "shipsure-cp-staging"
  }

  member_role_arn = {
    for k, id in var.account_ids : k => "arn:aws:iam::${id}:role/${var.member_role_name}"
  }

  base_tags = {
    owner        = "shipsure-platform"
    "managed-by" = "opentofu"
    stack        = "bootstrap"
    repository   = var.github_repository
  }

  org_trail_name    = "shipsure-org-trail"
  org_trail_arn     = "arn:aws:cloudtrail:${var.region}:${var.account_ids.management}:trail/${local.org_trail_name}"
  state_bucket_name = "shipsure-tfstate-${var.account_ids.management}"
  log_bucket_name   = "shipsure-logs-${var.account_ids.log_archive}"
  all_account_ids   = values(var.account_ids)

  # The role that applies infrastructure in member accounts. SCPs exempt it
  # from the security-baseline protections so code can manage them.
  exempt_role_name = "OrganizationAccountAccessRole"
}
