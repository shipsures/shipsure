# Without an organisation there are no service control policies (decision
# 0029). This permissions boundary takes their place on every CI role except
# the bootstrap apply role, which manages the boundary itself and can only be
# used from the protected aws-bootstrap environment (owner review).
#
# The boundary allows nothing by itself; a role can still do only what its
# own policy allows. It caps that: no IAM users or keys, no organisation,
# Control Tower or account changes (they would end the Free plan credits),
# no stopping the trail or Config, no weakening the state and log buckets,
# no changing the guardrails, and no regional work outside eu-north-1
# (AWS's own organisation enforces the same, decision 0030).

resource "aws_iam_policy" "ci_boundary" {
  name        = local.ci_boundary_name
  description = "Permissions boundary for every CI role except bootstrap apply (decision 0029)."
  policy = templatefile("${path.module}/policies/ci-boundary.json.tftpl", {
    partition     = local.partition
    account       = local.account
    region        = var.region
    boundary_name = local.ci_boundary_name
    state_bucket  = local.state_bucket_name
    log_bucket    = local.log_bucket_name
  })
}
