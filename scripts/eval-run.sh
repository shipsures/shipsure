#!/usr/bin/env bash
# One model's evaluation run (decision 0047), in the deploy workflow's eval
# job, from infra/platform/runtime with the deploy role assumed:
#   switch  <model>             point the model proxy at <model> (tofu apply)
#                               and wait until its service is stable
#   suite   <model> <out.json>  run the suite through the builder
#   collect <model> <out.json>  add tokens and cost per case from the model
#                               proxy's logs, store the results in S3 and
#                               print a summary table
# The model is changed by configuration only, as the product does it.
set -euo pipefail

action="${1:?switch, suite or collect}"
model="${2:?model id}"
outputs="outputs.json"

case "$action" in
  switch)
    if ! tofu apply -input=false -no-color -auto-approve -var "agent_model=${model}" > eval-apply.log 2>&1; then
      grep -A6 '^Error' eval-apply.log | sed -E 's/[0-9]{12}/<id>/g'
      exit 1
    fi
    grep -E '^Apply complete' eval-apply.log
    tofu output -json > "$outputs"
    got="$(jq -r .models.value.agent "$outputs")"
    [ "$got" = "$model" ] || { echo "the proxy's model is ${got}, want ${model}" >&2; exit 1; }
    cluster="$(jq -r .cluster.value "$outputs")"
    service="$(jq -r '.services.value[] | select(endswith("model-proxy"))' "$outputs")"
    aws ecs wait services-stable --cluster "$cluster" --services "$service"
    echo "model proxy now uses ${model}"
    ;;
  suite)
    out="${3:?results file}"
    export E2E_BASE_URL EVAL_MODEL="$model" EVAL_OUT="$out"
    E2E_BASE_URL="$(jq -r .public_url.value "$outputs")"
    # The suite's failures are results, not a broken run: the job goes on
    # to collect and store them.
    (cd ../../.. && pnpm --filter @shipsure/web eval) || echo "the suite reported failures"
    [ -s "$out" ] || { echo "the suite wrote no results" >&2; exit 1; }
    ;;
  collect)
    out="${3:?results file}"
    environment="${ENVIRONMENT:?}"
    since=$(( ($(date +%s) - 6 * 3600) * 1000 ))
    aws logs filter-log-events --log-group-name "/shipsure/${environment}/model-proxy" \
      --start-time "$since" --filter-pattern '"model usage recorded"' --output json > usage.json
    python3 -I ../../../scripts/eval-results.py "$out" usage.json > summary.md
    bucket="$(jq -r .eval_results_bucket.value "$outputs")"
    key="eval/${EVAL_RUN:?}/${model//[^a-zA-Z0-9.-]/_}.json"
    aws s3 cp --only-show-errors "$out" "s3://${bucket}/${key}"
    { cat summary.md; echo; echo "Stored as \`${key}\` in the base environment's object bucket."; } \
      | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
    ;;
  *)
    echo "unknown action ${action}" >&2
    exit 2
    ;;
esac
