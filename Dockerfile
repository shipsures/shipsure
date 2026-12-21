# syntax=docker/dockerfile:1
# Images for the platform services. One build stage compiles the Rust
# workspace once; each service gets its own minimal runtime image:
#   docker build --target api -t shipsure-api .
#   docker build --target worker -t shipsure-worker .
#   docker build --target web -t shipsure-web .
#   docker build --target collector -t shipsure-collector .
# The binaries are fully static (musl), so the runtime image is distroless
# "static": no C library, no shell, no package manager; non-root user 65532.
# A glibc-based runtime carried unfixed high CVEs in glibc and libgcc
# (2026-12-18), which the image scan would rightly block.
# Built with cargo-auditable so the SBOM and scan see every Rust crate.
# Run with a read-only root filesystem (ECS: readonlyRootFilesystem = true).
# Base images are pinned by digest; Dependabot proposes updates.

FROM docker.io/library/rust:1.100.1-slim-trixie@sha256:996ea1f6b13cbc7c6af06cca5e109a178aadc9717bfcd58ca64240f9bbc15e7c AS build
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
COPY crates crates
RUN target="$(uname -m)-unknown-linux-musl" \
    && cargo auditable build --release --locked --target "$target" --bin shipsure-api --bin shipsure-worker \
    && cp "target/$target/release/shipsure-api" "target/$target/release/shipsure-worker" /out/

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
# infra/otel-collector/builder-config.yaml: OTLP receiver, batch and memory
# limiter, OTLP/HTTP exporter, SigV4 signing, health check. AWS's ADOT image
# carried 14 fixable high-severity findings on 2026-12-20. Static Go binary
# on distroless "static", non-root, read-only root filesystem.
FROM docker.io/library/golang:1.27.5-trixie@sha256:9e90ede802d84ae4c908cea5ebd9751386bd5c925d94e51c45b38844341e4e50 AS collector-build
ENV CGO_ENABLED=0 GOFLAGS=-trimpath
RUN go install go.opentelemetry.io/collector/cmd/builder@v0.167.0
COPY infra/otel-collector/builder-config.yaml /build/builder-config.yaml
RUN builder --config=/build/builder-config.yaml --ldflags="-s -w"

FROM gcr.io/distroless/static-debian13:nonroot@sha256:8ce6dd87e9823c5b48dcfb2c8604714ccb351ce59607327bcc4957448da279b5 AS collector
COPY --from=collector-build /build/out/otelcol-shipsure /usr/local/bin/otelcol
COPY infra/otel-collector/config.yaml /etc/otelcol/config.yaml
USER 65532:65532
ENTRYPOINT ["/usr/local/bin/otelcol"]
CMD ["--config=/etc/otelcol/config.yaml"]
