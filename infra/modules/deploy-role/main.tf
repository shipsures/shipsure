# The role CI uses to create, update and destroy an environment's platform
# layers (decision 0025), and the boundary that caps every role it creates.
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

  runtime_role_path = "/shipsure-runtime/"
  runtime_roles_arn = "arn:${local.partition}:iam::${local.account}:role${local.runtime_role_path}*"
  boundary_name     = "shipsure-runtime-boundary"
  boundary_arn      = "arn:${local.partition}:iam::${local.account}:policy/${local.boundary_name}"
  deploy_role_name  = "shipsure-ci-deploy"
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
    # Images live in cp-dev and are promoted by digest; each repository's
    # policy says which accounts may pull.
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
    actions = ["sts:AssumeRole", "sts:TagSession"]
    principals {
      type        = "AWS"
      identifiers = [var.trusted_principal_arn]
    }
  }
}

resource "aws_iam_role" "deploy" {
  name                 = local.deploy_role_name
  description          = "Creates, updates and destroys the ${local.env} platform layers from CI (decision 0025)."
  assume_role_policy   = data.aws_iam_policy_document.trust.json
  max_session_duration = 3600
}

data "aws_iam_policy_document" "deploy" {
  #checkov:skip=CKV_AWS_107:No credentials are exposed; iam:Get*/List* are reads needed to plan IAM resources
  #checkov:skip=CKV_AWS_108:s3:GetObject is limited to this environment's buckets
  #checkov:skip=CKV_AWS_109:Permission changes are limited to roles under /shipsure-runtime/ that carry the runtime boundary
  #checkov:skip=CKV_AWS_110:Escalation is blocked by the required boundary and the deny statements below
  #checkov:skip=CKV_AWS_111:Write actions on managed services are needed to create and destroy the platform layers; the SCP region guardrail and the deny statements limit them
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
      "tag:GetResources",
    ]
    resources = ["*"]
  }

  statement {
    sid       = "ManageThisEnvironmentsBuckets"
    actions   = ["s3:*"]
    resources = ["arn:${local.partition}:s3:::${local.prefix}-*", "arn:${local.partition}:s3:::${local.prefix}-*/*"]
  }

  statement {
    sid       = "ReadIam"
    actions   = ["iam:Get*", "iam:List*"]
    resources = ["*"]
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
      local.boundary_arn,
      "arn:${local.partition}:iam::${local.account}:role/${local.deploy_role_name}",
      "arn:${local.partition}:iam::${local.account}:role/shipsure-ci-plan-readonly",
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
