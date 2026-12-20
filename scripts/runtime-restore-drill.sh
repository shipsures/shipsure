#!/usr/bin/env bash
# Restore drill (M0.8: "a restore from an RDS backup has been run once in
# dev"; a backup counts only after a restore from it has been run). Three
# steps, so the workflow can renew its one-hour credentials between them:
#
#   restore  wait until the automated backups reach the time the drill
#            started (so the copy holds everything the deploy checks wrote),
#            then restore a new instance to the latest restorable time with
#            the source's subnet group, security group, parameter group, CA
#            and instance class, and wait until it is available
#   check    run `shipsure-worker restore-check` against the copy, as the
#            migration task with DB_HOST pointing at it: every migration
#            present, and the queue round trip's handled message there
#   delete   delete the copy and wait until it is gone (no-op if absent);
#            the workflow runs it even when an earlier step failed
#
# Usage: scripts/runtime-restore-drill.sh restore|check|delete <environment> [tofu-outputs.json]
# Needs credentials for the environment's deploy role.
set -euo pipefail

step="${1:?usage: runtime-restore-drill.sh restore|check|delete <environment> [outputs.json]}"
environment="${2:?environment}"
source_db="shipsure-${environment}"
copy="shipsure-${environment}-restore-drill"

exists() {
  aws rds describe-db-instances --db-instance-identifier "$copy" > /dev/null 2>&1
}

case "$step" in
  restore)
    if exists; then
      echo "${copy} already exists; run the delete step first" >&2
      exit 1
    fi
    # The Free plan refused a third database instance on 2026-12-19
    # (InstanceQuotaExceeded with dev and staging running), so the copy needs
    # the other environment's database to be gone.
    others="$(aws rds describe-db-instances \
      --query "DBInstances[?DBInstanceIdentifier!='${source_db}'].DBInstanceIdentifier" --output text)"
    if [ -n "$others" ]; then
      echo "another database is running (${others}); the Free plan allows no third instance." >&2
      echo "Run the drill when only ${source_db} exists (after the other environment is destroyed)." >&2
      exit 1
    fi
    started="$(date -u +%s)"
    read -r subnet_group parameter_group security_group ca instance_class < <(
      aws rds describe-db-instances --db-instance-identifier "$source_db" --query \
        'DBInstances[0].[DBSubnetGroup.DBSubnetGroupName, DBParameterGroups[0].DBParameterGroupName, VpcSecurityGroups[0].VpcSecurityGroupId, CACertificateIdentifier, DBInstanceClass]' \
        --output text
    )
    echo "waiting for the automated backups to reach the start of the drill"
    latest=None
    for _ in $(seq 1 40); do
      latest="$(aws rds describe-db-instances --db-instance-identifier "$source_db" \
        --query 'DBInstances[0].LatestRestorableTime' --output text)"
      if [ "$latest" != "None" ] && [ "$(date -u -d "$latest" +%s)" -ge "$started" ]; then
        break
      fi
      sleep 30
    done
    if [ "$latest" = "None" ] || [ "$(date -u -d "$latest" +%s)" -lt "$started" ]; then
      echo "the backups did not reach the start of the drill within 20 minutes" >&2
      exit 1
    fi
    echo "latest restorable time: ${latest}"
    aws rds restore-db-instance-to-point-in-time \
      --source-db-instance-identifier "$source_db" \
      --target-db-instance-identifier "$copy" \
      --use-latest-restorable-time \
      --db-instance-class "$instance_class" \
      --db-subnet-group-name "$subnet_group" \
      --db-parameter-group-name "$parameter_group" \
      --vpc-security-group-ids "$security_group" \
      --ca-certificate-identifier "$ca" \
      --no-publicly-accessible --no-multi-az --no-deletion-protection \
      --backup-retention-period 0 \
      --tags "Key=environment,Value=${environment}" "Key=owner,Value=shipsure-platform" "Key=purpose,Value=restore-drill" \
      > /dev/null
    echo "restoring ${copy} to ${latest} (10 to 20 minutes)"
    # Each wait gives up after 30 minutes.
    aws rds wait db-instance-available --db-instance-identifier "$copy"
    echo "copy available after $((($(date -u +%s) - started) / 60)) minutes"
    ;;

  check)
    outputs="${3:?the check step needs the tofu outputs}"
    cluster="$(jq -r .cluster.value "$outputs")"
    task_definition="$(jq -r .migrate_task_definition.value "$outputs")"
    network="$(jq -c '{awsvpcConfiguration: {subnets: .migrate_network.value.subnets, securityGroups: .migrate_network.value.security_groups, assignPublicIp: "DISABLED"}}' "$outputs")"
    endpoint="$(aws rds describe-db-instances --db-instance-identifier "$copy" \
      --query 'DBInstances[0].Endpoint.Address' --output text)"
    overrides="$(jq -cn --arg host "$endpoint" \
      '{containerOverrides: [{name: "migrate", command: ["restore-check"], environment: [{name: "DB_HOST", value: $host}]}]}')"
    task="$(aws ecs run-task --cluster "$cluster" --task-definition "$task_definition" \
      --launch-type FARGATE --network-configuration "$network" --overrides "$overrides" \
      --started-by restore-drill --query 'tasks[0].taskArn' --output text)"
    if [ -z "$task" ] || [ "$task" = "None" ]; then
      echo "the restore check task did not start" >&2
      exit 1
    fi
    aws ecs wait tasks-stopped --cluster "$cluster" --tasks "$task"
    read -r code reason < <(aws ecs describe-tasks --cluster "$cluster" --tasks "$task" \
      --query 'tasks[0].[containers[0].exitCode, stoppedReason]' --output text)
    bash "$(dirname "$0")/task-log.sh" "$cluster" "$task" 20 | grep -E 'restored copy|restore check' || true
    if [ "$code" != "0" ]; then
      echo "restore check failed: exit ${code} (${reason})" >&2
      exit 1
    fi
    echo "restore drill passed: the point-in-time copy holds every migration and the deploy's data"
    ;;

  delete)
    if ! exists; then
      echo "no restored copy to delete"
      exit 0
    fi
    aws rds delete-db-instance --db-instance-identifier "$copy" \
      --skip-final-snapshot --delete-automated-backups > /dev/null 2>&1 || true
    aws rds wait db-instance-deleted --db-instance-identifier "$copy"
    echo "restored copy deleted"
    ;;

  *)
    echo "unknown step: ${step}" >&2
    exit 2
    ;;
esac
