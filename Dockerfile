# syntax=docker/dockerfile:1
# Images for the platform services. One build stage compiles the Rust
# workspace once; each service gets its own minimal runtime image:
#   docker build --target api -t shipsure-api .
#   docker build --target worker -t shipsure-worker .
#   docker build --target web -t shipsure-web .
#   docker build --target collector -t shipsure-collector .
#   docker build --target egress-proxy -t shipsure-egress-proxy .
#   docker build --target preview-proxy -t shipsure-preview-proxy .
#   docker build --target model-proxy -t shipsure-model-proxy .
#   docker build --target sandbox -t shipsure-sandbox .   (arm64 only)
# The binaries are fully static (musl), so the runtime image is distroless
# "static": no C library, no shell, no package manager; non-root user 65532.
# A glibc-based runtime carried unfixed high CVEs in glibc and libgcc
# (2026-12-18), which the image scan would rightly block.
# Built with cargo-auditable so the SBOM and scan see every Rust crate.
# Run with a read-only root filesystem (ECS: readonlyRootFilesystem = true).
# Base images are pinned by digest; Dependabot proposes updates.

FROM docker.io/library/rust:1.100.1-slim-trixie@sha256:ad7ede69a91f2774ba938f9beeb7971568f056854f269b7be7b27cfb4d72062e AS build
WORKDIR /src
# SQL is checked against the committed query cache (crates/db/.sqlx); no database at build time.
ENV SQLX_OFFLINE=true \
    CARGO_TERM_COLOR=never
# Amazon RDS CA bundle for eu-north-1 (TLS to the database is verified,
# docs/BRIEF.md §5); the checksum pins it.
ARG RDS_CA_SHA256=8d8dc42958c7b9351846609d552b4b38f3b19c92c9d4816b2f814fd148fe18be
RUN apt-get update \
    && apt-get install -y --no-install-recommends musl-tools curl \
    && rm -rf /var/lib/apt/lists/* \
    && mkdir -p /out \
    && curl -fsS --proto '=https' --tlsv1.2 -o /out/rds-ca.pem https://truststore.pki.rds.amazonaws.com/eu-north-1/eu-north-1-bundle.pem \
    && echo "${RDS_CA_SHA256}  /out/rds-ca.pem" | sha256sum -c - \
    && rustup target add "$(uname -m)-unknown-linux-musl" \
    && cargo install cargo-auditable --version 0.7.8 --locked
# The platform commit the image is built from; new projects record it as
# their template version (TM-053). The deploy passes it; local builds say
# "unknown".
ARG SHIPSURE_COMMIT=unknown
ENV SHIPSURE_COMMIT=${SHIPSURE_COMMIT}
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY templates/stack-rubric.yaml templates/stack-rubric.yaml
COPY apps/api apps/api
COPY apps/worker apps/worker
COPY apps/egress-proxy apps/egress-proxy
COPY apps/preview-proxy apps/preview-proxy
COPY apps/model-proxy apps/model-proxy
COPY crates crates
RUN target="$(uname -m)-unknown-linux-musl" \
    && cargo auditable build --release --locked --target "$target" \
       --bin shipsure-api --bin shipsure-worker --bin shipsure-egress-proxy --bin shipsure-preview-proxy \
       --bin shipsure-model-proxy \
    && for b in shipsure-api shipsure-worker shipsure-egress-proxy shipsure-preview-proxy shipsure-model-proxy; do cp "target/$target/release/$b" /out/; done

FROM gcr.io/distroless/static-debian13:nonroot@sha256:8ce6dd87e9823c5b48dcfb2c8604714ccb351ce59607327bcc4957448da279b5 AS api
COPY --from=build /out/shipsure-api /usr/local/bin/shipsure-api
COPY --from=build /out/rds-ca.pem /etc/ssl/rds/eu-north-1-bundle.pem
ENV DB_ROOT_CERT=/etc/ssl/rds/eu-north-1-bundle.pem
USER 65532:65532
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 CMD ["/usr/local/bin/shipsure-api", "healthcheck"]
ENTRYPOINT ["/usr/local/bin/shipsure-api"]

FROM gcr.io/distroless/static-debian13:nonroot@sha256:8ce6dd87e9823c5b48dcfb2c8604714ccb351ce59607327bcc4957448da279b5 AS worker
COPY --from=build /out/shipsure-worker /usr/local/bin/shipsure-worker
# The app templates new project repositories start from (M1.5).
COPY templates /usr/share/shipsure/templates
COPY --from=build /out/rds-ca.pem /etc/ssl/rds/eu-north-1-bundle.pem
ENV DB_ROOT_CERT=/etc/ssl/rds/eu-north-1-bundle.pem
USER 65532:65532
EXPOSE 8081
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 CMD ["/usr/local/bin/shipsure-worker", "healthcheck"]
ENTRYPOINT ["/usr/local/bin/shipsure-worker"]

# The sandbox egress proxy and the preview proxy (decision 0041).
FROM gcr.io/distroless/static-debian13:nonroot@sha256:8ce6dd87e9823c5b48dcfb2c8604714ccb351ce59607327bcc4957448da279b5 AS egress-proxy
COPY --from=build /out/shipsure-egress-proxy /usr/local/bin/shipsure-egress-proxy
USER 65532:65532
EXPOSE 3128
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 CMD ["/usr/local/bin/shipsure-egress-proxy", "healthcheck"]
ENTRYPOINT ["/usr/local/bin/shipsure-egress-proxy"]

FROM gcr.io/distroless/static-debian13:nonroot@sha256:8ce6dd87e9823c5b48dcfb2c8604714ccb351ce59607327bcc4957448da279b5 AS preview-proxy
COPY --from=build /out/shipsure-preview-proxy /usr/local/bin/shipsure-preview-proxy
USER 65532:65532
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 CMD ["/usr/local/bin/shipsure-preview-proxy", "healthcheck"]
ENTRYPOINT ["/usr/local/bin/shipsure-preview-proxy"]

# The model proxy (decision 0045).
FROM gcr.io/distroless/static-debian13:nonroot@sha256:8ce6dd87e9823c5b48dcfb2c8604714ccb351ce59607327bcc4957448da279b5 AS model-proxy
COPY --from=build /out/shipsure-model-proxy /usr/local/bin/shipsure-model-proxy
COPY --from=build /out/rds-ca.pem /etc/ssl/rds/eu-north-1-bundle.pem
ENV DB_ROOT_CERT=/etc/ssl/rds/eu-north-1-bundle.pem
USER 65532:65532
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 CMD ["/usr/local/bin/shipsure-model-proxy", "healthcheck"]
ENTRYPOINT ["/usr/local/bin/shipsure-model-proxy"]

# --- web (Next.js standalone server) ---------------------------------------
# Alpine (musl): Debian- and Wolfi-based Node images carried unfixed high CVEs
# in glibc and libgcc (2026-12-18). The runtime removes npm and uninstalls,
# through the package manager, BusyBox (the shell), the base layout and the
# package manager itself, so the package records match what is left (musl,
# libstdc++, libgcc, libatomic) and the scan sees exactly that. Node carries
# its own CA store, so HTTPS works without the system bundle.
FROM docker.io/library/node:26.15.1-alpine3.25@sha256:5f34ae846dc28d3666d2929d94301a3cf79ca946c36f467525ee869dfb171e33 AS web-build
WORKDIR /src
ENV NEXT_TELEMETRY_DISABLED=1
RUN npm install --global --no-fund --no-audit pnpm@12.30.1
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml ./
COPY apps/web/package.json apps/web/package.json
RUN pnpm install --frozen-lockfile --filter @shipsure/web...
COPY apps/web apps/web
RUN pnpm --filter @shipsure/web build \
    && cp -r apps/web/.next/static apps/web/.next/standalone/apps/web/.next/static

FROM docker.io/library/node:26.15.1-alpine3.25@sha256:5f34ae846dc28d3666d2929d94301a3cf79ca946c36f467525ee869dfb171e33 AS web
RUN apk upgrade --no-cache \
    && rm -rf /usr/local/lib/node_modules /usr/local/bin/npm /usr/local/bin/npx \
       /usr/local/bin/corepack /usr/local/bin/yarn /usr/local/bin/yarnpkg /opt/yarn-* \
    && apk del --no-cache alpine-baselayout busybox busybox-binsh ssl_client \
       apk-tools libapk scanelf musl-utils
WORKDIR /app
ENV NODE_ENV=production \
    NEXT_TELEMETRY_DISABLED=1 \
    HOSTNAME=0.0.0.0 \
    PORT=3000
COPY --from=web-build --chown=0:0 /src/apps/web/.next/standalone /app
USER 65532:65532
EXPOSE 3000
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 CMD ["/usr/local/bin/node", "-e", "fetch('http://127.0.0.1:3000/healthz').then(r=>process.exit(r.ok?0:1),()=>process.exit(1))"]
ENTRYPOINT ["/usr/local/bin/node", "apps/web/server.js"]

# --- collector (OpenTelemetry sidecar, decision 0031) ----------------------
# A minimal collector built with the OpenTelemetry Collector Builder from
# infra/otel-collector/builder-config.yaml: OTLP receiver, memory limiter,
# OTLP/HTTP exporter (which batches), SigV4 signing, health check. The build
# validates config.yaml with the built binary, so a bad config fails here. AWS's ADOT image
# carried 14 fixable high-severity findings on 2026-12-20. Static Go binary
# on distroless "static", non-root, read-only root filesystem.
FROM docker.io/library/golang:1.27.5-trixie@sha256:9e90ede802d84ae4c908cea5ebd9751386bd5c925d94e51c45b38844341e4e50 AS collector-build
ENV CGO_ENABLED=0 GOFLAGS=-trimpath
RUN go install go.opentelemetry.io/collector/cmd/builder@v0.167.0
COPY infra/otel-collector/builder-config.yaml /build/builder-config.yaml
RUN builder --config=/build/builder-config.yaml --ldflags="-s -w"
COPY infra/otel-collector/config.yaml /build/config.yaml
# Placeholder credentials: the SigV4 extensions need some to start; nothing
# is signed or sent during validation.
RUN AWS_REGION=eu-north-1 AWS_ACCESS_KEY_ID=validate AWS_SECRET_ACCESS_KEY=validate \
    /build/out/otelcol-shipsure validate --config=/build/config.yaml

FROM gcr.io/distroless/static-debian13:nonroot@sha256:8ce6dd87e9823c5b48dcfb2c8604714ccb351ce59607327bcc4957448da279b5 AS collector
COPY --from=collector-build /build/out/otelcol-shipsure /usr/local/bin/otelcol
COPY infra/otel-collector/config.yaml /etc/otelcol/config.yaml
USER 65532:65532
ENTRYPOINT ["/usr/local/bin/otelcol"]
CMD ["--config=/etc/otelcol/config.yaml"]

# --- agent runner (decision 0044), for the sandbox image ----------------------
# Compiled TypeScript with only its production dependencies (pnpm deploy),
# so the image scan and SBOM see every package it ships.
FROM docker.io/library/node:26.15.1-alpine3.25@sha256:5f34ae846dc28d3666d2929d94301a3cf79ca946c36f467525ee869dfb171e33 AS agent-runner-build
WORKDIR /src
RUN npm install --global --no-fund --no-audit pnpm@12.30.1
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml ./
COPY apps/agent-runner/package.json apps/agent-runner/package.json
RUN pnpm install --frozen-lockfile --filter @shipsure/agent-runner...
COPY apps/agent-runner apps/agent-runner
RUN pnpm --filter @shipsure/agent-runner build \
    && pnpm --filter @shipsure/agent-runner deploy --prod /out/agent-runner

# --- sandbox (builder sessions, decision 0041) -------------------------------
# Alpine, like the web image (Debian-based toolchain images carry unfixed
# high CVEs). C code is compiled and linked with clang and lld, because
# binutils (with gcc) carries unfixed high CVEs; npm is removed after
# installing pnpm (its bundled tar did too). Node and pnpm as in the
# templates, the pinned Rust toolchain
# (installed with a checksum-pinned rustup), PostgreSQL and git. The
# templates' dependencies are built and fetched here, as the sandbox user,
# so a session starts offline: the Cargo target directory and registry, and
# the pnpm store. The SDK source replaces the git dependency through a Cargo
# patch, at the path the cache was built with. Extracted crate sources are
# removed (Cargo extracts them again from its cache, offline) so the image
# scan reads only the templates' own lockfiles. arm64 only (Fargate ARM64).
# Debug builds keep line tables only, which compile and link faster than
# full debug info: a session's first build took 122 of the 135 seconds to
# the preview (2026-12-27). The cache and the sessions use the same
# settings, so the cache still matches; start.sh logs what it compiled.
FROM docker.io/library/node:26.15.1-alpine3.25@sha256:5f34ae846dc28d3666d2929d94301a3cf79ca946c36f467525ee869dfb171e33 AS sandbox
ARG RUSTUP_VERSION=1.29.4
ARG RUSTUP_SHA256=d1a89ace81f633bc00a712e34a95fb4131609ac7f1f1719657742709b18116c7
ENV RUSTUP_HOME=/opt/rust/rustup \
    CARGO_HOME=/opt/rust/cargo \
    RUSTUP_TOOLCHAIN=1.100.1 \
    CARGO_TARGET_DIR=/opt/shipsure/target \
    CARGO_TERM_COLOR=never \
    CARGO_PROFILE_DEV_DEBUG=line-tables-only \
    CARGO_PROFILE_TEST_DEBUG=line-tables-only \
    NEXT_TELEMETRY_DISABLED=1 \
    CC=clang \
    CXX=clang++ \
    AR=llvm-ar \
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=clang \
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS="-C link-arg=-fuse-ld=lld -C link-arg=--rtlib=compiler-rt" \
    HOME=/home/sandbox \
    PATH=/opt/rust/cargo/bin:/usr/libexec/postgresql18:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
RUN [ "$(uname -m)" = aarch64 ] || { echo "the sandbox image is built for arm64 only" >&2; exit 1; } \
    && apk upgrade --no-cache \
    && apk add --no-cache git postgresql18 clang lld llvm compiler-rt musl-dev curl ca-certificates \
    && npm install --global --no-fund --no-audit pnpm@12.30.1 \
    && npm cache clean --force \
    && rm -rf /usr/local/lib/node_modules/npm /usr/local/lib/node_modules/corepack \
              /usr/local/bin/npm /usr/local/bin/npx /usr/local/bin/corepack /root/.npm \
    && ln -s libgcc_s.so.1 /usr/lib/libgcc_s.so \
    && deluser --remove-home node \
    && adduser -D -u 1000 -h /home/sandbox sandbox \
    && mkdir -p /opt/rust /opt/shipsure/packages /opt/shipsure/templates /opt/shipsure/target /opt/shipsure/pnpm-store /run/postgresql \
    && chown -R sandbox:sandbox /opt/rust /opt/shipsure /run/postgresql
USER 1000:1000
RUN curl -fsS --proto '=https' --tlsv1.2 -o /tmp/rustup-init \
       "https://static.rust-lang.org/rustup/archive/${RUSTUP_VERSION}/aarch64-unknown-linux-musl/rustup-init" \
    && echo "${RUSTUP_SHA256}  /tmp/rustup-init" | sha256sum -c - \
    && chmod +x /tmp/rustup-init \
    && /tmp/rustup-init -y --no-modify-path --profile minimal --default-toolchain 1.100.1 --component rustfmt,clippy \
    && rm /tmp/rustup-init \
    && printf '[patch."https://github.com/shipsures/shipsure"]\nshipsure-sdk = { path = "/opt/shipsure/packages/sdk-rust" }\n' > /opt/rust/cargo/config.toml
COPY --chown=1000:1000 packages/sdk-rust /opt/shipsure/packages/sdk-rust
COPY --chown=1000:1000 templates/backend-rust-actix /opt/shipsure/templates/backend-rust-actix
COPY --chown=1000:1000 templates/frontend-react-static/package.json templates/frontend-react-static/pnpm-lock.yaml templates/frontend-react-static/pnpm-workspace.yaml /opt/shipsure/templates/frontend-react-static/
COPY --chown=1000:1000 templates/frontend-nextjs/package.json templates/frontend-nextjs/pnpm-lock.yaml /opt/shipsure/templates/frontend-nextjs/
RUN cd /opt/shipsure/templates/backend-rust-actix/backend \
    && cargo build --locked --quiet \
    && pnpm config set store-dir /opt/shipsure/pnpm-store \
    && cd /opt/shipsure/templates/frontend-react-static && pnpm fetch --frozen-lockfile --reporter=silent \
    && cd /opt/shipsure/templates/frontend-nextjs && pnpm fetch --frozen-lockfile --reporter=silent \
    && rm -rf /opt/shipsure/target/debug/app /opt/shipsure/target/debug/deps/app-* \
    && rm -rf /opt/rust/cargo/registry/src
COPY --chown=0:0 apps/sandbox/start.sh apps/sandbox/probe.sh /opt/shipsure/bin/
COPY --from=agent-runner-build --chown=0:0 /out/agent-runner /opt/shipsure/agent-runner
WORKDIR /home/sandbox
EXPOSE 3000 5173
ENTRYPOINT ["/opt/shipsure/bin/start.sh"]
