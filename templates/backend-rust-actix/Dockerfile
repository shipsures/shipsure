# syntax=docker/dockerfile:1
# The app's backend image (protected path). Built from the repository root:
#   docker build -t app-backend .
# The binary is fully static (musl), so the runtime image is distroless
# "static": no shell, no package manager, non-root user 65532. Run it with a
# read-only root filesystem. Base images are pinned by digest.

FROM docker.io/library/rust:1.100.1-slim-trixie@sha256:996ea1f6b13cbc7c6af06cca5e109a178aadc9717bfcd58ca64240f9bbc15e7c AS build
WORKDIR /src
ENV CARGO_TERM_COLOR=never
RUN apt-get update \
    && apt-get install -y --no-install-recommends musl-tools git ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && rustup target add "$(uname -m)-unknown-linux-musl"
COPY backend backend
RUN cd backend \
    && target="$(uname -m)-unknown-linux-musl" \
    && cargo build --release --locked --target "$target" \
    && cp "target/$target/release/app" /app

FROM gcr.io/distroless/static-debian13:nonroot@sha256:8ce6dd87e9823c5b48dcfb2c8604714ccb351ce59607327bcc4957448da279b5
COPY --from=build /app /usr/local/bin/app
USER 65532:65532
ENV PORT=8080
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/app"]
