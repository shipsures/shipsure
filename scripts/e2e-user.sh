#!/usr/bin/env bash
# Create or delete the deploy check's Cognito test user (dev and staging only;
# no email is sent). Usage:
#   scripts/e2e-user.sh create <user-pool-id>   # writes E2E_EMAIL/E2E_PASSWORD to $GITHUB_ENV
#   scripts/e2e-user.sh delete <user-pool-id>
# The password is random per run and masked in the log.
set -euo pipefail

action="${1:?create or delete}"
pool="${2:?user pool id}"
email="deploy-check-${GITHUB_RUN_ID:?}-${GITHUB_RUN_ATTEMPT:-1}@example.com"

case "$action" in
  create)
    password="$(python3 -I -c 'import secrets,string; a=string.ascii_letters+string.digits; print("".join(secrets.choice(a) for _ in range(28)) + "aZ9!")')"
    echo "::add-mask::${password}"
    aws cognito-idp admin-create-user --user-pool-id "$pool" --username "$email" \
      --user-attributes Name=email,Value="$email" Name=email_verified,Value=true \
      --message-action SUPPRESS > /dev/null
    aws cognito-idp admin-set-user-password --user-pool-id "$pool" --username "$email" \
      --password "$password" --permanent
    { echo "E2E_EMAIL=${email}"; echo "E2E_PASSWORD=${password}"; } >> "$GITHUB_ENV"
    echo "test user created"
    ;;
  delete)
    aws cognito-idp admin-delete-user --user-pool-id "$pool" --username "$email" 2> /dev/null \
      && echo "test user deleted" || echo "no test user to delete"
    ;;
  *)
    echo "create or delete" >&2
    exit 2
    ;;
esac
