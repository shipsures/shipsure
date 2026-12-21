#!/usr/bin/env bash
# M1.0 spike (throwaway, in the approved Phase 1 plan): AgentCore Runtime in
# VPC network mode. A throwaway VPC with private subnets (no internet route),
# one small squid egress proxy with an allow-list in a public subnet, and a
# runtime whose container probes what it can reach. Deleted the same day.
# Needs the owner's admin sign-in (AWS_PROFILE=shipsure-demo) and crane.
#   run.sh up | resume | probe | down
set -euo pipefail
cd "$(dirname "$0")"
export AWS_REGION=eu-north-1
NAME=shipsure_spike_vpc
REPO=shipsure-spike-agentcore-vpc
ROLE=shipsure-spike-agentcore-vpc
STATE="${SPIKE_STATE:?set SPIKE_STATE to a file outside the repository}"
TAGS='{Key=environment,Value=spike},{Key=owner,Value=shipsure-platform}'
ACCOUNT="$(aws sts get-caller-identity --query Account --output text)"
REGISTRY="${ACCOUNT}.dkr.ecr.${AWS_REGION}.amazonaws.com"
mask() { sed -E 's/[0-9]{12}/<id>/g'; }
save() { echo "$1=$2" >> "$STATE"; }
load() { [ -f "$STATE" ] && . "$STATE" || true; }
tagspec() { echo "ResourceType=$1,Tags=[{Key=Name,Value=shipsure-spike-vpc},${TAGS}]"; }
runtime_id() {
  aws bedrock-agentcore-control list-agent-runtimes \
    --query "agentRuntimes[?agentRuntimeName=='${NAME}'].agentRuntimeId | [0]" --output text
}

image() {
  aws ecr create-repository --repository-name "$REPO" --image-tag-mutability IMMUTABLE \
    --tags Key=environment,Value=spike Key=owner,Value=shipsure-platform > /dev/null
  aws ecr get-login-password | crane auth login "$REGISTRY" -u AWS --password-stdin > /dev/null
  crane copy --platform linux/arm64 public.ecr.aws/docker/library/python:3.13-slim "${REGISTRY}/${REPO}:base"
  mkdir -p layer/app && cp app.py layer/app/app.py
  tar -C layer -cf layer.tar app
  crane append -b "${REGISTRY}/${REPO}:base" -f layer.tar -t "${REGISTRY}/${REPO}:app" > /dev/null
  DIGEST="$(crane mutate "${REGISTRY}/${REPO}:app" --entrypoint python3,/app/app.py \
    --exposed-ports 8080 -t "${REGISTRY}/${REPO}:v1" | sed 's/.*@//')"
  rm -rf layer layer.tar
  save DIGEST "$DIGEST"
  echo "image pushed"
}

network() {
  VPC="$(aws ec2 create-vpc --cidr-block 10.99.0.0/16 --tag-specifications "$(tagspec vpc)" --query Vpc.VpcId --output text)"
  save VPC "$VPC"
  aws ec2 modify-vpc-attribute --vpc-id "$VPC" --enable-dns-hostnames
  sub() { aws ec2 create-subnet --vpc-id "$VPC" --cidr-block "$1" --availability-zone-id "$2" \
    --tag-specifications "$(tagspec subnet)" --query Subnet.SubnetId --output text; }
  PUB="$(sub 10.99.0.0/24 eun1-az1)"; save PUB "$PUB"
  PRIV1="$(sub 10.99.1.0/24 eun1-az1)"; save PRIV1 "$PRIV1"
  PRIV2="$(sub 10.99.2.0/24 eun1-az2)"; save PRIV2 "$PRIV2"
  IGW="$(aws ec2 create-internet-gateway --tag-specifications "$(tagspec internet-gateway)" --query InternetGateway.InternetGatewayId --output text)"
  save IGW "$IGW"
  aws ec2 attach-internet-gateway --internet-gateway-id "$IGW" --vpc-id "$VPC"
  RT="$(aws ec2 create-route-table --vpc-id "$VPC" --tag-specifications "$(tagspec route-table)" --query RouteTable.RouteTableId --output text)"
  save RT "$RT"
  aws ec2 create-route --route-table-id "$RT" --destination-cidr-block 0.0.0.0/0 --gateway-id "$IGW" > /dev/null
  aws ec2 associate-route-table --route-table-id "$RT" --subnet-id "$PUB" > /dev/null
  # Private subnets keep the VPC's main route table: local routes only.
  SG_PROXY="$(aws ec2 create-security-group --vpc-id "$VPC" --group-name shipsure-spike-vpc-proxy \
    --description "spike egress proxy" --tag-specifications "$(tagspec security-group)" --query GroupId --output text)"
  save SG_PROXY "$SG_PROXY"
  SG_BOX="$(aws ec2 create-security-group --vpc-id "$VPC" --group-name shipsure-spike-vpc-sandbox \
    --description "spike sandbox" --tag-specifications "$(tagspec security-group)" --query GroupId --output text)"
  save SG_BOX "$SG_BOX"
  # Sandbox: no ingress; egress only to the proxy on 3128.
  aws ec2 revoke-security-group-egress --group-id "$SG_BOX" --ip-permissions 'IpProtocol=-1,IpRanges=[{CidrIp=0.0.0.0/0}]' > /dev/null
  aws ec2 authorize-security-group-egress --group-id "$SG_BOX" \
    --ip-permissions "IpProtocol=tcp,FromPort=3128,ToPort=3128,UserIdGroupPairs=[{GroupId=${SG_PROXY}}]" > /dev/null
  # Proxy: ingress 3128 from the sandbox group only; egress 80/443 to the internet.
  aws ec2 authorize-security-group-ingress --group-id "$SG_PROXY" \
    --ip-permissions "IpProtocol=tcp,FromPort=3128,ToPort=3128,UserIdGroupPairs=[{GroupId=${SG_BOX}}]" > /dev/null
  aws ec2 revoke-security-group-egress --group-id "$SG_PROXY" --ip-permissions 'IpProtocol=-1,IpRanges=[{CidrIp=0.0.0.0/0}]' > /dev/null
  aws ec2 authorize-security-group-egress --group-id "$SG_PROXY" \
    --ip-permissions 'IpProtocol=tcp,FromPort=443,ToPort=443,IpRanges=[{CidrIp=0.0.0.0/0}]' 'IpProtocol=tcp,FromPort=80,ToPort=80,IpRanges=[{CidrIp=0.0.0.0/0}]' > /dev/null
  echo "network created"
}

proxy() {
  load
  AMI="$(aws ssm get-parameter --name /aws/service/ami-amazon-linux-latest/al2023-ami-kernel-default-arm64 --query Parameter.Value --output text)"
  cat > userdata.sh <<'EOF'
#!/bin/bash
set -e
dnf install -y squid
cat > /etc/squid/squid.conf <<'CONF'
http_port 3128
acl sandbox src 10.99.1.0/24 10.99.2.0/24
acl SSL_ports port 443
acl CONNECT method CONNECT
acl private_dst dst 10.0.0.0/8 172.16.0.0/12 192.168.0.0/16 169.254.0.0/16 127.0.0.0/8 100.64.0.0/10
acl allowed dstdomain .pypi.org .pythonhosted.org .github.com .githubusercontent.com registry.npmjs.org .crates.io
http_access deny !sandbox
http_access deny CONNECT !SSL_ports
http_access deny private_dst
http_access allow allowed
http_access deny all
cache deny all
CONF
systemctl enable --now squid
EOF
  INSTANCE="$(aws ec2 run-instances --image-id "$AMI" --instance-type t4g.micro --subnet-id "$PUB" \
    --security-group-ids "$SG_PROXY" --associate-public-ip-address \
    --metadata-options HttpTokens=required,HttpEndpoint=enabled \
    --user-data file://userdata.sh --tag-specifications "$(tagspec instance)" \
    --query 'Instances[0].InstanceId' --output text)"
  rm -f userdata.sh
  save INSTANCE "$INSTANCE"
  aws ec2 wait instance-running --instance-ids "$INSTANCE"
  PROXY_IP="$(aws ec2 describe-instances --instance-ids "$INSTANCE" --query 'Reservations[0].Instances[0].PrivateIpAddress' --output text)"
  save PROXY_IP "$PROXY_IP"
  echo "proxy running at ${PROXY_IP}"
}

runtime() {
  load
  aws iam create-role --role-name "$ROLE" --assume-role-policy-document "$(cat <<JSON
{"Version":"2012-10-17","Statement":[{"Effect":"Allow","Principal":{"Service":"bedrock-agentcore.amazonaws.com"},
"Action":"sts:AssumeRole","Condition":{"StringEquals":{"aws:SourceAccount":"${ACCOUNT}"}}}]}
JSON
)" --tags Key=environment,Value=spike > /dev/null
  aws iam put-role-policy --role-name "$ROLE" --policy-name pull-and-log --policy-document "$(cat <<JSON
{"Version":"2012-10-17","Statement":[
 {"Sid":"Token","Effect":"Allow","Action":"ecr:GetAuthorizationToken","Resource":"*"},
 {"Sid":"Pull","Effect":"Allow","Action":["ecr:BatchGetImage","ecr:GetDownloadUrlForLayer"],"Resource":"arn:aws:ecr:${AWS_REGION}:${ACCOUNT}:repository/${REPO}"},
 {"Sid":"Logs","Effect":"Allow","Action":["logs:CreateLogGroup","logs:CreateLogStream","logs:PutLogEvents","logs:DescribeLogStreams"],
  "Resource":"arn:aws:logs:${AWS_REGION}:${ACCOUNT}:log-group:/aws/bedrock-agentcore/runtimes/*"}]}
JSON
)"
  sleep 15 # IAM propagation
  started="$(date +%s)"
  aws bedrock-agentcore-control create-agent-runtime --agent-runtime-name "$NAME" \
    --agent-runtime-artifact "{\"containerConfiguration\":{\"containerUri\":\"${REGISTRY}/${REPO}@${DIGEST}\"}}" \
    --role-arn "arn:aws:iam::${ACCOUNT}:role/${ROLE}" \
    --network-configuration "{\"networkMode\":\"VPC\",\"networkModeConfig\":{\"securityGroups\":[\"${SG_BOX}\"],\"subnets\":[\"${PRIV1}\",\"${PRIV2}\"]}}" \
    --environment-variables "PROXY_HOST=${PROXY_IP},PROXY_PORT=3128" \
    --tags environment=spike,owner=shipsure-platform > /dev/null
  id="$(runtime_id)"
  status=""
  for _ in $(seq 1 90); do
    status="$(aws bedrock-agentcore-control get-agent-runtime --agent-runtime-id "$id" --query status --output text)"
    [ "$status" = READY ] && break
    case "$status" in *FAILED*) echo "runtime ${status}"; aws bedrock-agentcore-control get-agent-runtime --agent-runtime-id "$id" --query failureReason --output text; exit 1 ;; esac
    sleep 5
  done
  echo "runtime ${status} after $(( $(date +%s) - started )) s"
}

up() { : > "$STATE"; image; network; proxy; runtime; }
resume() { proxy; runtime; }

probe() {
  id="$(runtime_id)"
  arn="$(aws bedrock-agentcore-control get-agent-runtime --agent-runtime-id "$id" --query agentRuntimeArn --output text)"
  session="spike-vpc-session-$(python3 -c 'import uuid;print(uuid.uuid4().hex)')"
  t0="$(python3 -c 'import time;print(time.time())')"
  aws bedrock-agentcore invoke-agent-runtime --agent-runtime-arn "$arn" --runtime-session-id "$session" \
    --content-type application/json --payload "$(printf '{"prompt":"probe"}' | base64)" out.json > /dev/null
  t1="$(python3 -c 'import time;print(time.time())')"
  echo "first call in a new session: $(python3 -c "print(round(($t1-$t0)*1000))") ms"
  python3 -m json.tool out.json
  rm -f out.json
}

down() {
  load
  id="$(runtime_id)"
  if [ -n "$id" ] && [ "$id" != None ]; then
    aws bedrock-agentcore-control delete-agent-runtime --agent-runtime-id "$id" > /dev/null
    for _ in $(seq 1 90); do [ "$(runtime_id)" = None ] && break; sleep 5; done
    echo "runtime deleted"
  fi
  aws iam delete-role-policy --role-name "$ROLE" --policy-name pull-and-log 2> /dev/null || true
  aws iam delete-role --role-name "$ROLE" 2> /dev/null && echo "role deleted" || true
  aws ecr delete-repository --repository-name "$REPO" --force > /dev/null 2>&1 && echo "repository deleted" || true
  if [ -n "${INSTANCE:-}" ]; then
    aws ec2 terminate-instances --instance-ids "$INSTANCE" > /dev/null
    aws ec2 wait instance-terminated --instance-ids "$INSTANCE" && echo "proxy terminated"
  fi
  if [ -n "${VPC:-}" ]; then
    # AgentCore's network interfaces can take minutes to be released.
    for _ in $(seq 1 60); do
      n="$(aws ec2 describe-network-interfaces --filters Name=vpc-id,Values="$VPC" --query 'length(NetworkInterfaces)' --output text)"
      [ "$n" = 0 ] && break
      sleep 10
    done
    for sg in ${SG_BOX:-} ${SG_PROXY:-}; do
      aws ec2 revoke-security-group-ingress --group-id "$sg" --ip-permissions "$(aws ec2 describe-security-groups --group-ids "$sg" --query 'SecurityGroups[0].IpPermissions' --output json)" > /dev/null 2>&1 || true
      aws ec2 revoke-security-group-egress --group-id "$sg" --ip-permissions "$(aws ec2 describe-security-groups --group-ids "$sg" --query 'SecurityGroups[0].IpPermissionsEgress' --output json)" > /dev/null 2>&1 || true
    done
    for sg in ${SG_BOX:-} ${SG_PROXY:-}; do aws ec2 delete-security-group --group-id "$sg"; done
    for s in ${PUB:-} ${PRIV1:-} ${PRIV2:-}; do aws ec2 delete-subnet --subnet-id "$s"; done
    aws ec2 delete-route-table --route-table-id "$RT"
    aws ec2 detach-internet-gateway --internet-gateway-id "$IGW" --vpc-id "$VPC"
    aws ec2 delete-internet-gateway --internet-gateway-id "$IGW"
    aws ec2 delete-vpc --vpc-id "$VPC" && echo "network deleted"
  fi
  for g in $(aws logs describe-log-groups --log-group-name-prefix /aws/bedrock-agentcore/runtimes/ \
    --query "logGroups[?contains(logGroupName, '${NAME}')].logGroupName" --output text); do
    aws logs delete-log-group --log-group-name "$g" && echo "log group deleted"
  done
}

"${1:?up|resume|probe|down}" 2>&1 | mask
