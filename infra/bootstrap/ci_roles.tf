# GitHub Actions reaches AWS only through OIDC (docs/BRIEF.md §5; threat
# TM-031): no stored keys. In the one account (decision 0029):
# - shipsure-ci-plan-readonly: read-only plans from pull requests and main
#   (drift detection), for bootstrap and the platform layers;
# - shipsure-ci-bootstrap-apply: applies this stack, only from the protected
#   GitHub environment "aws-bootstrap", which needs the owner's approval;
# - shipsure-ci-deploy-<env>: deploy_roles.tf.
# Every CI role except bootstrap apply carries the CI boundary.

locals {
  github_oidc_host = "token.actions.githubusercontent.com"
}

resource "aws_iam_openid_connect_provider" "github" {
  url            = "https://${local.github_oidc_host}"
  client_id_list = ["sts.amazonaws.com"]
}

data "aws_iam_policy_document" "ci_plan_trust" {
  statement {
    actions = ["sts:AssumeRoleWithWebIdentity"]
    principals {
      type        = "Federated"
      identifiers = [aws_iam_openid_connect_provider.github.arn]
    }
    condition {
      test     = "StringEquals"
      variable = "${local.github_oidc_host}:aud"
      values   = ["sts.amazonaws.com"]
    }
    condition {
      test     = "StringEquals"
      variable = "${local.github_oidc_host}:sub"
      values = [
        "${var.github_oidc_subject_prefix}:pull_request",
        "${var.github_oidc_subject_prefix}:ref:refs/heads/main",
      ]
    }
  }
}

resource "aws_iam_role" "ci_plan" {
  name                 = "shipsure-ci-plan-readonly"
  description          = "Read-only OpenTofu plans from CI (bootstrap and platform layers)."
  assume_role_policy   = data.aws_iam_policy_document.ci_plan_trust.json
  max_session_duration = 3600
  permissions_boundary = aws_iam_policy.ci_boundary.arn
}

resource "aws_iam_role_policy_attachment" "ci_plan_readonly" {
  role       = aws_iam_role.ci_plan.name
  policy_arn = "arn:${local.partition}:iam::aws:policy/ReadOnlyAccess"
}

data "aws_iam_policy_document" "ci_plan" {
  statement {
    sid       = "ReadState"
    actions   = ["s3:GetObject", "s3:ListBucket"]
    resources = [aws_s3_bucket.state.arn, "${aws_s3_bucket.state.arn}/*"]
  }

  statement {
    sid       = "StateKey"
    actions   = ["kms:Decrypt"]
    resources = [aws_kms_key.state.arn]
  }

  # Plans read configuration, never data or secrets. The state is the one
  # exception above; it is encrypted and holds configuration.
  statement {
    sid    = "DenyDataAndSecretReads"
    effect = "Deny"
    actions = [
      "secretsmanager:GetSecretValue",
      "secretsmanager:BatchGetSecretValue",
      "ssm:GetParameter",
      "ssm:GetParameters",
      "ssm:GetParametersByPath",
    ]
    resources = ["*"]
  }

  statement {
    sid           = "DenyObjectReadsOutsideTheState"
    effect        = "Deny"
    actions       = ["s3:GetObject", "s3:GetObjectVersion"]
    not_resources = ["${aws_s3_bucket.state.arn}/*"]
  }
}

resource "aws_iam_role_policy" "ci_plan" {
  name   = "state-read-no-data"
  role   = aws_iam_role.ci_plan.id
  policy = data.aws_iam_policy_document.ci_plan.json
}

data "aws_iam_policy_document" "ci_apply_trust" {
  statement {
    actions = ["sts:AssumeRoleWithWebIdentity"]
    principals {
      type        = "Federated"
      identifiers = [aws_iam_openid_connect_provider.github.arn]
    }
    condition {
      test     = "StringEquals"
      variable = "${local.github_oidc_host}:aud"
      values   = ["sts.amazonaws.com"]
    }
    condition {
      test     = "StringEquals"
      variable = "${local.github_oidc_host}:sub"
      values   = ["${var.github_oidc_subject_prefix}:environment:aws-bootstrap"]
    }
  }
}

resource "aws_iam_role" "ci_apply" {
  name                 = "shipsure-ci-bootstrap-apply"
  description          = "Applies infra/bootstrap from the protected GitHub environment aws-bootstrap only."
  assume_role_policy   = data.aws_iam_policy_document.ci_apply_trust.json
  max_session_duration = 3600
}

# Bootstrap manages IAM, the boundary and the trail, so the apply role is
# broad by necessity; the GitHub environment's required reviewer (the owner)
# is the control.
resource "aws_iam_role_policy_attachment" "ci_apply_admin" {
  #checkov:skip=CKV_AWS_274:Bootstrap manages IAM, the CI boundary and the trail; only the protected aws-bootstrap environment (owner review) can assume it (decisions 0023, 0029)
  role       = aws_iam_role.ci_apply.name
  policy_arn = "arn:${local.partition}:iam::aws:policy/AdministratorAccess"
}

# --- The owner's read-only role -------------------------------------------
# The owner signs in to the AWS-managed AccountFullAccessRole (decision
# 0029) and uses this role for day-to-day reading.

data "aws_iam_policy_document" "readonly_trust" {
  statement {
    actions = ["sts:AssumeRole", "sts:SetSourceIdentity"]
    principals {
      type        = "AWS"
      identifiers = ["arn:${local.partition}:iam::${local.account}:root"]
    }
    condition {
      test     = "ArnEquals"
      variable = "aws:PrincipalArn"
      values   = [local.owner_role_arn]
    }
  }
}

resource "aws_iam_role" "readonly" {
  name                 = "shipsure-readonly"
  description          = "Day-to-day read-only access for the owner, assumed from AccountFullAccessRole (decision 0029)."
  assume_role_policy   = data.aws_iam_policy_document.readonly_trust.json
  max_session_duration = 43200
}

resource "aws_iam_role_policy_attachment" "readonly" {
  role       = aws_iam_role.readonly.name
  policy_arn = "arn:${local.partition}:iam::aws:policy/ReadOnlyAccess"
}

data "aws_iam_policy_document" "readonly_no_secrets" {
  statement {
    sid    = "NoSecretValues"
    effect = "Deny"
    actions = [
      "secretsmanager:GetSecretValue",
      "secretsmanager:BatchGetSecretValue",
      "ssm:GetParameter",
      "ssm:GetParameters",
      "ssm:GetParametersByPath",
    ]
    resources = ["*"]
  }
}

resource "aws_iam_role_policy" "readonly_no_secrets" {
  name   = "no-secret-values"
  role   = aws_iam_role.readonly.id
  policy = data.aws_iam_policy_document.readonly_no_secrets.json
}
