# The role CI uses to create, update and destroy an environment's platform
# layers (decision 0025), and the boundary that caps every role it creates.
# Since decision 0029 both environments share one account, so the role is
# assumed straight from GitHub's OIDC token and names everything after its
# environment; it may not change resources tagged for another environment.
#
# Two limits stop the deploy role from escalating its own access (TM-034):
# - It can create IAM roles only under the path /shipsure-runtime/, and only
#   with the runtime boundary attached. The boundary allows what the services
#   need at run time (pull images, write logs, read this environment's
#   secrets, use its queues and bucket) and nothing else, whatever policy is
#   attached to the role.
# - It cannot change itself, the boundary, the read-only plan role or the
#   network built by the bootstrap, and cannot read secret values other than
#   this environment's own platform secrets (docs/BRIEF.md §5 Secrets).

data "aws_caller_identity" "current" {}
data "aws_partition" "current" {}
data "aws_region" "current" {}

locals {
  account   = data.aws_caller_identity.current.account_id
  partition = data.aws_partition.current.partition
  region    = data.aws_region.current.region
  env       = var.environment
  prefix    = "shipsure-${var.environment}"

  runtime_role_path = "/shipsure-runtime/${var.environment}/"
  runtime_roles_arn = "arn:${local.partition}:iam::${local.account}:role${local.runtime_role_path}*"
  boundary_name     = "shipsure-${var.environment}-runtime-boundary"
  boundary_arn      = "arn:${local.partition}:iam::${local.account}:policy/${local.boundary_name}"
  deploy_role_name  = "shipsure-ci-deploy-${var.environment}"
  # The models of decision 0033, as the runtime module's `models` (0045).
  allowed_models = ["qwen.qwen3-coder-480b-a35b-v1:0", "mistral.devstral-2-123b", "deepseek.v3.2"]
}

# --- Boundary for runtime roles (ECS tasks and task execution) -------------

data "aws_iam_policy_document" "runtime_boundary" {
  #checkov:skip=CKV_AWS_111:Only ecr:GetAuthorizationToken, X-Ray writes and namespaced metrics use "*"; AWS offers no resource-level permissions for them
  #checkov:skip=CKV_AWS_356:Same: those actions cannot be scoped to resources
  # ECR authorisation tokens and X-Ray writes have no resource-level
  # permissions; every other statement names its resources.
  statement {
    sid       = "EcrTokenAndTraces"
    actions   = ["ecr:GetAuthorizationToken", "xray:PutTraceSegments", "xray:PutTelemetryRecords"]
    resources = ["*"]
  }

  statement {
    sid = "PullPlatformImages"
    actions = [
      "ecr:BatchCheckLayerAvailability",
      "ecr:BatchGetImage",
      "ecr:GetDownloadUrlForLayer",
    ]
    # Images live in the dev registry and are promoted by digest.
    resources = ["arn:${local.partition}:ecr:${local.region}:*:repository/shipsure-*"]
  }

  statement {
    sid       = "WriteThisEnvironmentsLogs"
    actions   = ["logs:CreateLogStream", "logs:PutLogEvents"]
    resources = ["arn:${local.partition}:logs:${local.region}:${local.account}:log-group:/shipsure/${local.env}/*:*"]
  }

  statement {
    sid       = "WritePlatformMetrics"
    actions   = ["cloudwatch:PutMetricData"]
    resources = ["*"]
    condition {
      test     = "StringLike"
      variable = "cloudwatch:namespace"
      values   = ["Shipsure/*"]
    }
  }

  # The CloudWatch OTLP metrics endpoint (decision 0031) authorises
  # PutMetricData against the account's metrics dataset, not a namespace.
  statement {
    sid       = "WriteOtlpMetrics"
    actions   = ["cloudwatch:PutMetricData"]
    resources = ["arn:${local.partition}:cloudwatch:${local.region}:${local.account}:dataset/*"]
  }

  statement {
    sid       = "ReadThisEnvironmentsSecrets"
    actions   = ["secretsmanager:GetSecretValue"]
    resources = ["arn:${local.partition}:secretsmanager:${local.region}:${local.account}:secret:${local.prefix}-*"]
  }

  statement {
    sid       = "DecryptThisEnvironmentsData"
    actions   = ["kms:Decrypt", "kms:GenerateDataKey"]
    resources = ["arn:${local.partition}:kms:${local.region}:${local.account}:key/*"]
    condition {
      test     = "StringEquals"
      variable = "aws:ResourceTag/environment"
      values   = [local.env]
    }
  }

  statement {
    sid = "UseThisEnvironmentsQueues"
    actions = [
      "sqs:SendMessage",
      "sqs:ReceiveMessage",
      "sqs:DeleteMessage",
      "sqs:ChangeMessageVisibility",
      "sqs:GetQueueAttributes",
      "sqs:GetQueueUrl",
    ]
    resources = ["arn:${local.partition}:sqs:${local.region}:${local.account}:${local.prefix}-*"]
  }

  # The API checks platform admins and creates tester accounts in this
  # environment's user pool (decision 0037).
  statement {
    sid = "TesterAccountsInThisEnvironmentsPool"
    actions = [
      "cognito-idp:AdminCreateUser",
      "cognito-idp:AdminGetUser",
      "cognito-idp:AdminListGroupsForUser",
    ]
    resources = ["arn:${local.partition}:cognito-idp:${local.region}:${local.account}:userpool/*"]
    condition {
      test     = "StringEquals"
      variable = "aws:ResourceTag/environment"
      values   = [local.env]
    }
  }

  # Builder sandboxes (decision 0041): the worker starts and stops tasks in
  # this environment's sandbox cluster from the sandbox task definition and
  # passes only the sandbox execution role (sandboxes have no task role);
  # the preview proxy finds a session's task. Nothing else in ECS.
  statement {
    sid       = "StartThisEnvironmentsSandboxes"
    actions   = ["ecs:RunTask"]
    resources = ["arn:${local.partition}:ecs:${local.region}:${local.account}:task-definition/${local.prefix}-sandbox:*"]
    condition {
      test     = "ArnEquals"
      variable = "ecs:cluster"
      values   = ["arn:${local.partition}:ecs:${local.region}:${local.account}:cluster/${local.prefix}-sandbox"]
    }
  }

  statement {
    sid     = "ManageThisEnvironmentsSandboxTasks"
    actions = ["ecs:StopTask", "ecs:DescribeTasks", "ecs:TagResource"]
    resources = [
      "arn:${local.partition}:ecs:${local.region}:${local.account}:task/${local.prefix}-sandbox/*",
    ]
  }

  statement {
    sid       = "ListThisEnvironmentsSandboxTasks"
    actions   = ["ecs:ListTasks"]
    resources = ["arn:${local.partition}:ecs:${local.region}:${local.account}:container-instance/${local.prefix}-sandbox/*"]
    condition {
      test     = "ArnEquals"
      variable = "ecs:cluster"
      values   = ["arn:${local.partition}:ecs:${local.region}:${local.account}:cluster/${local.prefix}-sandbox"]
    }
  }

  statement {
    sid       = "PassTheSandboxExecutionRole"
    actions   = ["iam:PassRole"]
    resources = ["arn:${local.partition}:iam::${local.account}:role${local.runtime_role_path}${local.prefix}-sandbox-execution"]
    condition {
      test     = "StringEquals"
      variable = "iam:PassedToService"
      values   = ["ecs-tasks.amazonaws.com"]
    }
  }

  # The model proxy calls the allowed models in this region and nothing
  # else (decision 0045 §1). The deploy checks with the policy simulator
  # that another model or region is denied.
  statement {
    sid       = "CallTheAllowedModels"
    actions   = ["bedrock:InvokeModel", "bedrock:InvokeModelWithResponseStream"]
    resources = [for m in local.allowed_models : "arn:${local.partition}:bedrock:${local.region}::foundation-model/${m}"]
  }

  statement {
    sid       = "UseThisEnvironmentsBucket"
    actions   = ["s3:GetObject", "s3:PutObject", "s3:DeleteObject", "s3:ListBucket"]
    resources = ["arn:${local.partition}:s3:::${local.prefix}-*", "arn:${local.partition}:s3:::${local.prefix}-*/*"]
  }
}

resource "aws_iam_policy" "runtime_boundary" {
  name        = local.boundary_name
  description = "Permissions boundary for every role the deploy role creates (${local.env})."
  policy      = data.aws_iam_policy_document.runtime_boundary.json
}

# --- Deploy role ------------------------------------------------------------

data "aws_iam_policy_document" "trust" {
  statement {
    actions = ["sts:AssumeRoleWithWebIdentity"]
    principals {
      type        = "Federated"
      identifiers = [var.oidc_provider_arn]
    }
    condition {
      test     = "StringEquals"
      variable = "token.actions.githubusercontent.com:aud"
      values   = ["sts.amazonaws.com"]
    }
    condition {
      test     = "StringEquals"
      variable = "token.actions.githubusercontent.com:sub"
      values   = [var.oidc_subject]
    }
  }
}

resource "aws_iam_role" "deploy" {
  name                 = local.deploy_role_name
  description          = "Creates, updates and destroys the ${local.env} platform layers from CI (decision 0025)."
  assume_role_policy   = data.aws_iam_policy_document.trust.json
  max_session_duration = 3600
  permissions_boundary = var.ci_boundary_arn
}

data "aws_iam_policy_document" "deploy" {
  #checkov:skip=CKV_AWS_107:No credentials are exposed; iam:Get*/List* are reads needed to plan IAM resources
  #checkov:skip=CKV_AWS_108:s3:GetObject is limited to this environment's buckets
  #checkov:skip=CKV_AWS_109:Permission changes are limited to roles under /shipsure-runtime/ that carry the runtime boundary
  #checkov:skip=CKV_AWS_110:Escalation is blocked by the required boundary and the deny statements below
  #checkov:skip=CKV_AWS_111:Write actions on managed services are needed to create and destroy the platform layers; the CI boundary (region, guardrails) and the deny statements limit them
  #checkov:skip=CKV_AWS_356:Managed-service resources get generated ids, so their ARNs are not known in advance
  #checkov:skip=CKV2_AWS_40:Full access to the listed managed services is the purpose of this role; IAM is limited separately

  statement {
    sid = "ManagePlatformServices"
    actions = [
      "ec2:*",
      "elasticloadbalancing:*",
      "ecs:*",
      "ecr:*",
      "rds:*",
      "logs:*",
      "cloudwatch:*",
      "cloudfront:*",
      "wafv2:*",
      "cognito-idp:*",
      "sqs:*",
      "kms:*",
      "secretsmanager:*",
      "route53resolver:*",
      "tag:GetResources",
    ]
    resources = ["*"]
  }

  statement {
    sid       = "ThisEnvironmentsState"
    actions   = ["s3:GetObject", "s3:PutObject", "s3:DeleteObject"]
    resources = ["${var.state_bucket_arn}/platform/${local.env}/*"]
  }

  statement {
    sid       = "ListThisEnvironmentsState"
    actions   = ["s3:ListBucket"]
    resources = [var.state_bucket_arn]
    condition {
      test     = "StringLike"
      variable = "s3:prefix"
      values   = ["platform/${local.env}/*"]
    }
  }

  statement {
    sid       = "StateKey"
    actions   = ["kms:Decrypt", "kms:Encrypt", "kms:GenerateDataKey"]
    resources = [var.state_kms_key_arn]
  }

  statement {
    sid       = "ManageThisEnvironmentsBuckets"
    actions   = ["s3:*"]
    resources = ["arn:${local.partition}:s3:::${local.prefix}-*", "arn:${local.partition}:s3:::${local.prefix}-*/*"]
  }

  # Access Analyzer policy validation of the planned IAM policies (decision
  # 0029); a read that stores nothing.
  statement {
    sid       = "ValidatePlannedPolicies"
    actions   = ["access-analyzer:ValidatePolicy"]
    resources = ["*"]
  }

  statement {
    sid       = "ReadIam"
    actions   = ["iam:Get*", "iam:List*"]
    resources = ["*"]
  }

  # The deploy check proves with IAM's policy simulator that only the
  # worker role can read the GitHub App key (M1.5; TM-048). Read-only, and
  # only for this environment's runtime roles.
  statement {
    sid       = "SimulateRuntimeRoles"
    actions   = ["iam:SimulatePrincipalPolicy"]
    resources = [local.runtime_roles_arn]
  }

  statement {
    sid = "CreateRuntimeRolesOnlyWithBoundary"
    actions = [
      "iam:CreateRole",
      "iam:PutRolePolicy",
      "iam:AttachRolePolicy",
      "iam:PutRolePermissionsBoundary",
    ]
    resources = [local.runtime_roles_arn]
    condition {
      test     = "StringEquals"
      variable = "iam:PermissionsBoundary"
      values   = [local.boundary_arn]
    }
  }

  statement {
    sid = "ManageRuntimeRoles"
    actions = [
      "iam:DeleteRole",
      "iam:DeleteRolePolicy",
      "iam:DetachRolePolicy",
      "iam:TagRole",
      "iam:UntagRole",
      "iam:UpdateRole",
      "iam:UpdateRoleDescription",
      "iam:UpdateAssumeRolePolicy",
    ]
    resources = [local.runtime_roles_arn]
  }

  statement {
    sid       = "PassRuntimeRolesToEcs"
    actions   = ["iam:PassRole"]
    resources = [local.runtime_roles_arn]
    condition {
      test     = "StringEquals"
      variable = "iam:PassedToService"
      values   = ["ecs-tasks.amazonaws.com"]
    }
  }

  statement {
    sid       = "ServiceLinkedRoles"
    actions   = ["iam:CreateServiceLinkedRole"]
    resources = ["*"]
    condition {
      test     = "StringEquals"
      variable = "iam:AWSServiceName"
      values = [
        "ecs.amazonaws.com",
        "elasticloadbalancing.amazonaws.com",
        "rds.amazonaws.com",
        "vpcorigin.cloudfront.amazonaws.com",
      ]
    }
  }

  # --- Guards ---------------------------------------------------------------

  # The deploy role writes secrets but never reads them (docs/BRIEF.md §5),
  # with one exception: the platform's own secrets for this environment
  # (database passwords, Cognito client secret). OpenTofu creates them and
  # reads them back on refresh, and their values are already in the
  # environment's encrypted state, which this role can read anyway.
  statement {
    sid           = "NeverReadOtherSecretValues"
    effect        = "Deny"
    actions       = ["secretsmanager:GetSecretValue", "secretsmanager:BatchGetSecretValue"]
    not_resources = ["arn:${local.partition}:secretsmanager:${local.region}:${local.account}:secret:${local.prefix}-*"]
  }

  statement {
    sid    = "NeverChangeTheGuardrails"
    effect = "Deny"
    actions = [
      "iam:CreatePolicyVersion",
      "iam:DeletePolicy",
      "iam:DeletePolicyVersion",
      "iam:SetDefaultPolicyVersion",
      "iam:AttachRolePolicy",
      "iam:DetachRolePolicy",
      "iam:PutRolePolicy",
      "iam:DeleteRolePolicy",
      "iam:UpdateAssumeRolePolicy",
      "iam:DeleteRole",
      "iam:DeleteRolePermissionsBoundary",
      "iam:PutRolePermissionsBoundary",
    ]
    resources = [
      "arn:${local.partition}:iam::${local.account}:policy/shipsure-*-runtime-boundary",
      "arn:${local.partition}:iam::${local.account}:policy/shipsure-ci-*",
      "arn:${local.partition}:iam::${local.account}:role/shipsure-ci-*",
      "arn:${local.partition}:iam::${local.account}:role/shipsure-readonly",
    ]
  }

  statement {
    sid    = "NeverChangeTheBootstrapNetwork"
    effect = "Deny"
    actions = [
      "ec2:CreateVpc",
      "ec2:DeleteVpc",
      "ec2:ModifyVpcAttribute",
      "ec2:CreateSubnet",
      "ec2:DeleteSubnet",
      "ec2:ModifySubnetAttribute",
      "ec2:DeleteInternetGateway",
      "ec2:DetachInternetGateway",
      "ec2:AttachInternetGateway",
      "ec2:DeleteRouteTable",
      "ec2:DisassociateRouteTable",
      "ec2:ReplaceRouteTableAssociation",
      "ec2:CreateVpcPeeringConnection",
      "ec2:AcceptVpcPeeringConnection",
      "ec2:CreateFlowLogs",
      "ec2:DeleteFlowLogs",
    ]
    resources = ["*"]
  }

  statement {
    sid    = "NoServersOrRemoteAccess"
    effect = "Deny"
    actions = [
      "ec2:RunInstances",
      "ec2:CreateKeyPair",
      "ec2:ImportKeyPair",
      "ec2:CreateClientVpnEndpoint",
      "ec2:CreateVpnConnection",
      "ec2:CreateTransitGateway",
      "ecs:ExecuteCommand",
    ]
    resources = ["*"]
  }
}

resource "aws_iam_role_policy" "deploy" {
  name   = "platform-layers"
  role   = aws_iam_role.deploy.id
  policy = data.aws_iam_policy_document.deploy.json
}

# --- Isolation between environments (managed policies) ----------------------
#
# One account holds both environments and the shared foundations. The role
# may not change or delete anything tagged for another environment or as
# shared. A deny on aws:ResourceTag only works for actions whose resources
# support that key, so the actions are listed explicitly
# (isolation_actions.tf, generated from AWS's Service Authorization
# Reference by scripts/tag-checkable-actions.py). IAM Access Analyzer
# reported the earlier wildcards (2026-12-20): for many matched actions the
# deny silently never applied. Resources without the tag are not covered;
# the names the role may create (shipsure-<environment>-...) and the CI
# boundary limit those (decision 0029). Managed policies, because the lists
# do not fit in the role's 10,240-character inline policy budget.

data "aws_iam_policy_document" "isolation" {
  for_each = local.isolation_actions

  statement {
    sid     = "NeverTouchAnotherEnvironment"
    effect  = "Deny"
    actions = each.value
    # The state key is shared and must stay usable for the state.
    not_resources = [var.state_kms_key_arn]
    condition {
      test     = "Null"
      variable = "aws:ResourceTag/environment"
      values   = ["false"]
    }
    condition {
      test     = "StringNotEquals"
      variable = "aws:ResourceTag/environment"
      values   = [local.env]
    }
  }
}

resource "aws_iam_policy" "isolation" {
  for_each = local.isolation_actions

  name        = "${local.deploy_role_name}-isolation-${replace(each.key, "_", "-")}"
  description = "Deny ${local.env}'s deploy role any change to resources tagged for another environment (decision 0029)."
  policy      = data.aws_iam_policy_document.isolation[each.key].json
}

resource "aws_iam_role_policy_attachment" "isolation" {
  for_each = aws_iam_policy.isolation

  role       = aws_iam_role.deploy.name
  policy_arn = each.value.arn
}
