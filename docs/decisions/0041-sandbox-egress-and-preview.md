# 0041. Sandboxes, the egress proxy and the preview proxy (M1.6)

- Status: Accepted (PR #63, merged by the owner 2026-12-21)
- Date: 2026-12-21
- Deciders: owner
- Builds on: 0034 (sandboxes as Fargate tasks), 0040 (app repositories), 0033 (testers only)
- Amends:
  - `AGENTS.md` §5: `apps/` gains `egress-proxy/`, `preview-proxy/` and `sandbox/`;
  - the deploy role's IAM scope: adds `route53resolver:*`;
  - the runtime boundary: adds the sandbox statements;
  - the bootstrap network: adds one sandbox VPC per environment.

## Context

M1.6 starts one sandbox per builder session, lets it reach only package registries and GitHub, and shows its preview to the person building, and to no one else. Decision 0034 fixed the runtime: one Fargate task per session, with no task role, in a VPC of its own.

The deploy role may not create VPCs or subnets ("NeverChangeTheBootstrapNetwork"), so the sandbox VPC comes from the bootstrap, like the platform VPC.

The Route 53 Resolver DNS Firewall is not named in AWS's Free plan service list. A test on 2026-12-21 created a domain list and deleted it again, so it works on this account.

## Decision

### 1. Network

| Piece | Design |
| --- | --- |
| Sandbox VPC | **Bootstrap**, one per environment: dev `10.110.0.0/16`, staging `10.120.0.0/16`. No peering and no route to the platform VPC |
| Subnets | `public`, two zones, routed to an internet gateway: the two proxies and the preview load balancer. `sandbox`, two zones, **no route out**: S3 gateway endpoint only |
| Endpoints | `ecr.api`, `ecr.dkr` and `logs`, interface endpoints in one sandbox subnet. They are created and destroyed with the runtime, as in the platform VPC |
| DNS | A DNS Firewall rule group on the sandbox VPC answers only for the egress allow-list and `amazonaws.com`. Every other name gets NXDOMAIN, so a sandbox cannot leak data through DNS lookups. The alias (CNAME) chain of an allowed name is trusted (`TRUST_REDIRECTION_DOMAIN`), because registries sit behind CDN aliases |
| Security groups | The sandbox group is attached only at run time (each `RunTask`), so Checkov's CKV2_AWS_5 ("attached to a resource") is skipped for it with this reason. Sandbox tasks may send only to the egress proxy's load balancer (port 3128), to the endpoints (443) and to S3 (443). They accept traffic only from the preview proxy on the preview port |

### 2. The egress proxy (`apps/egress-proxy`)

- It is a Rust and Tokio TCP tunnel, not an HTTP application, so Actix does not apply.
- It accepts only `CONNECT host:443`, and only for host names on the allow-list (exact names or `.suffix` entries).
- It resolves the name once and refuses any address that is not public: loopback, RFC 1918, link-local and metadata, carrier-grade NAT, unique-local, multicast and documentation ranges. It then connects to the address it checked, so a DNS-rebinding trick fails.
- `GET /healthz` answers. Every other request gets 405.
- Timeouts:
  - 10 seconds to read the request and to connect;
  - an idle tunnel closes after 5 minutes.
- At most 512 tunnels at once.
- It logs one line per decision: the host, port and verdict. It never logs paths or bodies.
- **Allow-list v1:**
  - `github.com`, `codeload.github.com`;
  - `index.crates.io`, `static.crates.io`;
  - `registry.npmjs.org`.

  The model proxy is added in M1.8.
- **Placement:**
  - tasks run in the public subnets, behind an internal network load balancer, which gives the address `HTTPS_PROXY` points at a stable name;
  - the load balancer accepts traffic only from the sandbox security group (TM-054).

### 3. The preview proxy (`apps/preview-proxy`, Actix)

- **Its own CloudFront distribution and hostname.** `cloudfront.net` is on the Public Suffix List, so the preview and the builder are different sites and share no cookies (TM-011).
  - The origin is an internal load balancer in the sandbox VPC, reached through a CloudFront VPC origin.
  - The environment's web ACL is attached to that load balancer too.
- **Tokens.**
  - The API signs a token (HMAC-SHA256, key `shipsure-<env>-preview-key` in Secrets Manager) that holds:
    - the session;
    - the user;
    - an expiry five minutes ahead.
  - `GET /_shipsure/enter?token=…` checks the token. The proxy then sets `__Host-shipsure-preview` (HttpOnly, Secure, SameSite=Lax), a token for the same session and user that is valid for one hour, and redirects to `/` with `Referrer-Policy: no-referrer`.
  - Every other request needs a valid cookie. Expired, altered and foreign tokens get 401.
- **Routing, resolved server-side.**
  - The proxy asks ECS for the RUNNING task in the sandbox cluster that was started for that session (`startedBy`), and checks the task's `shipsure:session` tag.
  - It forwards only to that task's private address, and only when that address is inside the sandbox subnets. The port is the one in the task's `shipsure:preview-port` tag, and only 3000 or 5173 is accepted.
  - Nothing in the request chooses the destination, so metadata, localhost, internal ranges and other sessions cannot be reached (TM-007, TM-049).
  - It strips its own cookie before forwarding, and sets `Host` to the preview hostname.
- **WebSockets** (hot reload) are refused for now (501). M1.8, which brings live edits, adds them.
- It runs in the public subnets with a public address. Its task role has `ecs:ListTasks` and `ecs:DescribeTasks` on the sandbox cluster only.

### 4. Sandbox tasks

- **The image** `shipsure-sandbox` is built, scanned, signed and verified like the platform images, and runs as a non-root user. It holds:
  - the pinned Rust toolchain, Node, pnpm, PostgreSQL and git;
  - clang and lld to compile and link C code. gcc and binutils are left out because binutils had unfixed high CVEs (2026-12-21). npm is removed after pnpm is installed, because its bundled `tar` had high findings;
  - the templates' dependencies, prebuilt: the Cargo target directory and the pnpm store come from the template lockfiles of the same commit;
  - the SDK source.
- **The task:**
  - arm64, 2 vCPU and 4 GB;
  - **no task role**. The execution role pulls only `shipsure-sandbox` and writes only the sandbox log group;
  - the root filesystem is writable (it builds code). The container is the isolation boundary, as in decision 0034.
- **Start-up** (`apps/sandbox/start.sh`):
  1. start PostgreSQL with an empty database;
  2. clone the repository through the proxy with the repository-scoped token, sent as a header and never written to disk;
  3. check out `work/<session-id>`;
  4. install dependencies offline from the cache, build and start the backend, then start the frontend's development server (Vite on 5173, Next.js on 3000).

  The backend's allowed origin is the preview origin. There is no production data or secret (TM-042).
- **Token exposure.** The GitHub token is passed as a task environment override, so `ecs:DescribeTasks` shows it. It expires within the hour, reaches one repository and only its contents, and only the worker, the preview proxy and the deploy and read-only roles can describe tasks. This is accepted for testers. A one-time fetch replaces it when the model-proxy credential arrives in M1.8.

### 5. Sessions, limits and idle stop

- **Migration 0008** adds to `builder_sessions`:
  - `started_by`;
  - `sandbox` (the task's ARN);
  - `last_seen_at`;
  - `stop_reason`.
- **Two `SECURITY DEFINER` functions:**
  - one counts the current user's active sessions across workspaces, for the cap;
  - one lists active sessions for the worker's reaper (ids and times only).
- **API** (editors and owners; `docs/plan/04` route rules apply):
  - `POST /v1/workspaces/{id}/projects/{project}/sessions`: start. The project's repository must be ready. It is refused with 409 `sandbox-limit` beyond **one active sandbox per tester**.
  - `GET /v1/workspaces/{id}/sessions/{session}`: the state. A read also counts as activity.
  - `POST /v1/workspaces/{id}/sessions/{session}/preview`: a preview link, for the caller.
  - `POST /v1/workspaces/{id}/sessions/{session}/stop`.
- **The worker:**
  - starts the task on `session.start`:
    1. creates `work/<session-id>` from `main`;
    2. mints a contents-only token for that repository;
    3. calls `RunTask` with `startedBy` and both tags.
  - stops it on `session.stop`.
  - runs a reaper every 30 seconds:
    - `starting` becomes `running` once ECS says RUNNING;
    - a vanished task makes the session `failed`;
    - after **15 minutes** with no activity, or **4 hours** in all, the task is stopped (TM-052).
- **The Rust interface:** `create_sandbox`, `sandbox_status`, `stop_sandbox` and `find_sandbox` are a trait in `crates/providers`, implemented with ECS in `crates/providers/aws`.

### 6. Repository clean-up

- Repositories created by an environment get the topic `shipsure-<env>`.
- After the browser test, `shipsure-worker github-cleanup` deletes that environment's repositories whose project names start with `e2e-`. The deploy's tests create one public repository per run, and they must not pile up.

### 7. Proof on staging

**`scripts/runtime-sandbox-check.sh`** runs the sandbox image with `probe`. From inside a sandbox:

- these are **unreachable**:
  - the API task's address in the platform VPC;
  - `169.254.169.254`;
  - `10.0.0.1`, `172.16.0.1` and `192.168.0.1`;
  - `registry.npmjs.org` without the proxy;
  - `example.com` through the proxy;
  - `169.254.169.254` and private addresses through the proxy;
- DNS for `example.com` fails;
- task metadata serves no credentials;
- `index.crates.io` through the proxy **answers**.

**The Swedish browser test**, for one static React project and one Next.js project:

1. starts a session;
2. opens the preview and sees the template's start page;
3. shows that the preview cannot use the builder cookie;
4. shows that an altered token is refused.

Start time is logged as `sandbox_ready_seconds`.

## Cost

- **Sandbox:**
  - 2 × USD 0.0356 + 4 × USD 0.00392 = **about USD 0.09 per sandbox hour** (Fargate ARM, eu-north-1, the price source of 0039);
  - at most one per tester, stopped after 15 idle minutes.
- **While an environment is up:**
  - two proxies at 0.25 vCPU and 0.5 GB: about USD 0.02 an hour together;
  - their public addresses: USD 0.01 an hour;
  - the network and application load balancers: about USD 0.05 an hour;
  - three interface endpoints: about USD 0.03 an hour;
  - DNS Firewall: USD 0.60 per million queries.

  The total is about USD 0.11 an hour, inside the budget because environments are torn down (0013).

## Consequences

- **Previews of different sessions share one origin** until the domain exists (TM-011, accepted for testers in 0033). A tester only ever holds a cookie for their own session.
- **Start time** is tens of seconds plus the image pull. It is measured and recorded in the progress note.
- **AgentCore** later replaces only the provider implementation (0034).
