#!/usr/bin/env bash
# Create or delete the deploy check's Cognito test users (dev and staging
# only; no email is sent), and check that nobody can sign themselves up.
# Usage:
#   scripts/e2e-user.sh create <user-pool-id>   # writes E2E_EMAIL/E2E_PASSWORD and
#                                               # E2E_EMAIL_2/E2E_PASSWORD_2 to $GITHUB_ENV
#   scripts/e2e-user.sh delete <user-pool-id>
# Two testers, as an admin would invite them: the first creates a workspace
# and invites the second (M1.2). Passwords are random per run and masked.
set -euo pipefail

action="${1:?create or delete}"
pool="${2:?user pool id}"
run="${GITHUB_RUN_ID:?}-${GITHUB_RUN_ATTEMPT:-1}"
emails=("deploy-check-${run}@example.com" "deploy-check-${run}-second@example.com")

case "$action" in
  create)
    # TM-047: self sign-up is off; only admins create accounts.
    admin_only="$(aws cognito-idp describe-user-pool --user-pool-id "$pool" \
      --query 'UserPool.AdminCreateUserConfig.AllowAdminCreateUserOnly' --output text)"
    if [ "$admin_only" != "True" ]; then
      echo "self sign-up is allowed in the user pool (expected admin-only)" >&2
      exit 1
    fi
    echo "self sign-up is off"
    for i in 0 1; do
      email="${emails[$i]}"
      password="$(python3 -I -c 'import secrets,string; a=string.ascii_letters+string.digits; print("".join(secrets.choice(a) for _ in range(28)) + "aZ9!")')"
      echo "::add-mask::${password}"
      aws cognito-idp admin-create-user --user-pool-id "$pool" --username "$email" \
        --user-attributes Name=email,Value="$email" Name=email_verified,Value=true \
        --message-action SUPPRESS > /dev/null
      aws cognito-idp admin-set-user-password --user-pool-id "$pool" --username "$email" \
        --password "$password" --permanent
      suffix=""
      [ "$i" = 1 ] && suffix="_2"
      { echo "E2E_EMAIL${suffix}=${email}"; echo "E2E_PASSWORD${suffix}=${password}"; } >> "$GITHUB_ENV"
    done
    echo "test users created"
    ;;
  delete)
    for email in "${emails[@]}"; do
      aws cognito-idp admin-delete-user --user-pool-id "$pool" --username "$email" 2> /dev/null \
        && echo "test user deleted" || echo "no test user to delete"
    done
    ;;
  *)
    echo "create or delete" >&2
    exit 2
    ;;
esac
