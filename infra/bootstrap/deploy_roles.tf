# Deploy roles for the dev and staging platform layers (decisions 0025,
# 0029). GitHub Actions assumes shipsure-ci-deploy-<env> straight from its
# OIDC token, only from the GitHub environment of the same name. Each role
# reads and writes only its environment's state and carries the CI
# boundary. Production has no deploy role until Phase 4.

module "deploy_role" {
  source   = "../modules/deploy-role"
  for_each = var.environments

  environment       = each.key
  oidc_provider_arn = aws_iam_openid_connect_provider.github.arn
  oidc_subject      = "${var.github_oidc_subject_prefix}:environment:${each.key}"
  state_bucket_arn  = aws_s3_bucket.state.arn
  state_kms_key_arn = aws_kms_key.state.arn
  ci_boundary_arn   = aws_iam_policy.ci_boundary.arn
}
