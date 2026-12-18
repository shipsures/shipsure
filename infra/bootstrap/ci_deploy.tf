# Deploy roles for the dev and staging platform layers (decision 0025).
#
# GitHub Actions → (OIDC, only from the GitHub environment named after the
# environment) → shipsure-ci-deploy-<env> in the management account, which
# can read and write only that environment's state and assume one role:
# shipsure-ci-deploy in that environment's account (infra/modules/deploy-role).
# Production has no deploy role until Phase 4.

locals {
  deploy_environments = {
    dev     = var.account_ids.cp_dev
    staging = var.account_ids.cp_staging
  }
}

data "aws_iam_policy_document" "ci_deploy_trust" {
  for_each = local.deploy_environments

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
      values   = ["${var.github_oidc_subject_prefix}:environment:${each.key}"]
    }
  }
}

resource "aws_iam_role" "ci_deploy" {
  for_each = local.deploy_environments

  name                 = "shipsure-ci-deploy-${each.key}"
  description          = "Deploys the ${each.key} platform layers from the GitHub environment ${each.key} only."
  assume_role_policy   = data.aws_iam_policy_document.ci_deploy_trust[each.key].json
  max_session_duration = 3600
}

data "aws_iam_policy_document" "ci_deploy" {
  for_each = local.deploy_environments

  statement {
    sid       = "ThisEnvironmentsState"
    actions   = ["s3:GetObject", "s3:PutObject", "s3:DeleteObject"]
    resources = ["${aws_s3_bucket.state.arn}/platform/${each.key}/*"]
  }

  statement {
    sid       = "ListThisEnvironmentsState"
    actions   = ["s3:ListBucket"]
    resources = [aws_s3_bucket.state.arn]
    condition {
      test     = "StringLike"
      variable = "s3:prefix"
      values   = ["platform/${each.key}/*"]
    }
  }

  statement {
    sid       = "StateKey"
    actions   = ["kms:Decrypt", "kms:Encrypt", "kms:GenerateDataKey"]
    resources = [aws_kms_key.state.arn]
  }

  statement {
    sid       = "AssumeTheEnvironmentsDeployRole"
    actions   = ["sts:AssumeRole", "sts:TagSession"]
    resources = ["arn:aws:iam::${each.value}:role/shipsure-ci-deploy"]
  }
}

resource "aws_iam_role_policy" "ci_deploy" {
  for_each = local.deploy_environments

  name   = "state-and-environment-role"
  role   = aws_iam_role.ci_deploy[each.key].id
  policy = data.aws_iam_policy_document.ci_deploy[each.key].json
}

module "deploy_role_dev" {
  source    = "../modules/deploy-role"
  providers = { aws = aws.cp_dev }

  environment           = "dev"
  trusted_principal_arn = aws_iam_role.ci_deploy["dev"].arn
}

module "deploy_role_staging" {
  source    = "../modules/deploy-role"
  providers = { aws = aws.cp_staging }

  environment           = "staging"
  trusted_principal_arn = aws_iam_role.ci_deploy["staging"].arn
}
