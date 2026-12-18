data "aws_organizations_organization" "current" {}

data "aws_organizations_organizational_units" "root" {
  parent_id = data.aws_organizations_organization.current.roots[0].id
}

data "aws_organizations_policies_for_target" "root_scps" {
  target_id = data.aws_organizations_organization.current.roots[0].id
  filter    = "SERVICE_CONTROL_POLICY"
}

data "aws_organizations_policy" "root_scps" {
  for_each  = toset(data.aws_organizations_policies_for_target.root_scps.ids)
  policy_id = each.value
}

locals {
  org_id  = data.aws_organizations_organization.current.id
  root_id = data.aws_organizations_organization.current.roots[0].id
  ou      = { for ou in data.aws_organizations_organizational_units.root.children : ou.name => ou }

  existing_deny_leave_policy_id = one([
    for id, p in data.aws_organizations_policy.root_scps : id if p.name == "DenyLeaveAndCloseAccount"
  ])
}

# Refuse to plan if the account ids do not match the organisation (protects
# against a wrong tfvars file pointing changes at the wrong accounts).
check "accounts_match_organisation" {
  assert {
    condition     = data.aws_organizations_organization.current.master_account_id == var.account_ids.management
    error_message = "account_ids.management is not this organisation's management account."
  }

  assert {
    condition = alltrue([
      for k, name in local.member_account_names : anytrue([
        for a in data.aws_organizations_organization.current.accounts :
        a.id == var.account_ids[k] && a.name == name && a.status == "ACTIVE"
      ])
    ])
    error_message = "A member account id does not match its expected name, or the account is not ACTIVE."
  }
}

check "organisational_units_exist" {
  assert {
    condition     = alltrue([for name in ["Security", "Platform", "Workloads"] : contains(keys(local.ou), name)])
    error_message = "Expected OUs Security, Platform and Workloads under Root (docs/runbooks/aws-bootstrap.md Step 7)."
  }
}
