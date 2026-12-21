#!/usr/bin/env bash
# Make an existing user a platform admin with an authenticator app
# (decision 0037). The owner runs it on their own machine with their AWS
# sign-in:
#   mise exec -- env AWS_PROFILE=shipsure-demo scripts/admin-mfa.sh <staging|dev> <email>
# The user must already have signed in once through the web sign-in page
# (so their password is permanent). Steps: sign in with their password via
# the admin-setup client, register an authenticator app, check one code,
# make the app their preferred second factor, then add them to `admins`.
# Every later sign-in asks for the code. Nothing is written to disk; the
# setup key is shown once, for the authenticator app.
set -euo pipefail

env_name="${1:?environment (staging or dev)}"
email="${2:?the admin's email address}"
case "$env_name" in staging | dev) ;; *) echo "staging or dev" >&2; exit 2 ;; esac

pool="$(aws cognito-idp list-user-pools --max-results 60 \
  --query "UserPools[?Name=='shipsure-${env_name}'].Id | [0]" --output text)"
[ "$pool" != "None" ] && [ -n "$pool" ] || { echo "no user pool shipsure-${env_name}" >&2; exit 1; }
client="$(aws cognito-idp list-user-pool-clients --user-pool-id "$pool" --max-results 60 \
  --query "UserPoolClients[?ClientName=='shipsure-${env_name}-admin-setup'].ClientId | [0]" --output text)"
[ "$client" != "None" ] && [ -n "$client" ] || { echo "no admin-setup client; apply platform-base first" >&2; exit 1; }

read -r -s -p "Password for ${email}: " password
echo
auth="$(aws cognito-idp admin-initiate-auth --user-pool-id "$pool" --client-id "$client" \
  --auth-flow ADMIN_USER_PASSWORD_AUTH \
  --auth-parameters "USERNAME=${email},PASSWORD=${password}" --output json)"
unset password
challenge="$(jq -r '.ChallengeName // empty' <<< "$auth")"
if [ -n "$challenge" ]; then
  echo "Sign-in asked for ${challenge}. If an authenticator app is already set up, nothing to do;" >&2
  echo "otherwise sign in once on the web page first to set a permanent password." >&2
  exit 1
fi
access="$(jq -r '.AuthenticationResult.AccessToken' <<< "$auth")"
unset auth

secret="$(aws cognito-idp associate-software-token --access-token "$access" --query SecretCode --output text)"
echo
echo "Add this key to your authenticator app (account: Shipsure ${env_name}, time-based):"
echo "  ${secret}"
echo "or open: otpauth://totp/Shipsure%20${env_name}:${email}?secret=${secret}&issuer=Shipsure"
unset secret
echo
read -r -p "Six-digit code from the app: " code
status="$(aws cognito-idp verify-software-token --access-token "$access" --user-code "$code" \
  --friendly-device-name "authenticator" --query Status --output text)"
[ "$status" = "SUCCESS" ] || { echo "code not accepted (${status})" >&2; exit 1; }
aws cognito-idp set-user-mfa-preference --access-token "$access" \
  --software-token-mfa-settings Enabled=true,PreferredMfa=true
aws cognito-idp global-sign-out --access-token "$access" > /dev/null || true
unset access

aws cognito-idp admin-add-user-to-group --user-pool-id "$pool" --username "$email" --group-name admins
echo "${email} is a platform admin in ${env_name}; every sign-in now asks for the code."
