#!/usr/bin/env bash
# Phase 0 threat "origin reached around CloudFront and WAF" (TM-038): the
# load balancer is internal (CloudFront reaches it through a VPC origin), its
# name resolves only to private addresses, and a request to it from the
# internet (this runner) does not connect. Run in the deploy job.
# Usage: scripts/check-alb-internal.sh <environment>
set -euo pipefail

name="shipsure-${1:?environment}"
read -r scheme dns < <(aws elbv2 describe-load-balancers --names "$name" \
  --query 'LoadBalancers[0].[Scheme, DNSName]' --output text)
if [ "$scheme" != "internal" ]; then
  echo "FAIL  load balancer scheme is ${scheme}, not internal"
  exit 1
fi
echo "ok    load balancer is internal"

addresses="$(getent ahostsv4 "$dns" | awk '{print $1}' | sort -u)"
for ip in $addresses; do
  case "$ip" in
    10.* | 192.168.* | 172.1[6-9].* | 172.2[0-9].* | 172.3[01].*) ;;
    *)
      echo "FAIL  load balancer resolves to a public address"
      exit 1
      ;;
  esac
done
echo "ok    its name resolves only to private addresses"

if curl -s -o /dev/null --max-time 5 "http://${dns}/healthz"; then
  echo "FAIL  the load balancer answered a request from the internet"
  exit 1
fi
echo "ok    a direct request from the internet does not connect"
