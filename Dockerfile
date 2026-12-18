# syntax=docker/dockerfile:1
# Images for the Rust services. One build stage compiles the workspace once;
# each service gets its own minimal runtime image:
#   docker build --target api -t shipsure-api .
#   docker build --target worker -t shipsure-worker .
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
RUN apt-get update \
    && apt-get install -y --no-install-recommends musl-tools \
    && rm -rf /var/lib/apt/lists/* \
    && rustup target add "$(uname -m)-unknown-linux-musl" \
    && cargo install cargo-auditable --version 0.7.8 --locked
COPY . .
RUN target="$(uname -m)-unknown-linux-musl" \
    && cargo auditable build --release --locked --target "$target" --bin shipsure-api --bin shipsure-worker \
    && mkdir -p /out \
    && cp "target/$target/release/shipsure-api" "target/$target/release/shipsure-worker" /out/

FROM gcr.io/distroless/static-debian13:nonroot@sha256:8ce6dd87e9823c5b48dcfb2c8604714ccb351ce59607327bcc4957448da279b5 AS api
COPY --from=build /out/shipsure-api /usr/local/bin/shipsure-api
USER 65532:65532
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 CMD ["/usr/local/bin/shipsure-api", "healthcheck"]
ENTRYPOINT ["/usr/local/bin/shipsure-api"]

FROM gcr.io/distroless/static-debian13:nonroot@sha256:8ce6dd87e9823c5b48dcfb2c8604714ccb351ce59607327bcc4957448da279b5 AS worker
COPY --from=build /out/shipsure-worker /usr/local/bin/shipsure-worker
USER 65532:65532
EXPOSE 8081
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 CMD ["/usr/local/bin/shipsure-worker", "healthcheck"]
ENTRYPOINT ["/usr/local/bin/shipsure-worker"]
