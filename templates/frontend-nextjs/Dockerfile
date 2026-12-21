# syntax=docker/dockerfile:1
# The Next.js frontend image (protected path, web.kind: server). Built from
# this folder:  docker build -t app-frontend frontend
# Alpine runtime without npm or a shell; non-root user 65532; run with a
# read-only root filesystem. Base images are pinned by digest.
FROM docker.io/library/node:26.15.1-alpine3.25@sha256:5f34ae846dc28d3666d2929d94301a3cf79ca946c36f467525ee869dfb171e33 AS build
WORKDIR /src
ENV NEXT_TELEMETRY_DISABLED=1
RUN npm install --global --no-fund --no-audit pnpm@12.30.1
COPY package.json pnpm-lock.yaml ./
RUN pnpm install --frozen-lockfile
COPY . .
RUN pnpm build

FROM docker.io/library/node:26.15.1-alpine3.25@sha256:5f34ae846dc28d3666d2929d94301a3cf79ca946c36f467525ee869dfb171e33
RUN apk upgrade --no-cache \
    && rm -rf /usr/local/lib/node_modules /usr/local/bin/npm /usr/local/bin/npx /usr/local/bin/corepack \
    && apk del --no-cache busybox busybox-binsh apk-tools
WORKDIR /app
ENV NODE_ENV=production NEXT_TELEMETRY_DISABLED=1 HOSTNAME=0.0.0.0 PORT=3000
COPY --from=build --chown=0:0 /src/.next/standalone /app
USER 65532:65532
EXPOSE 3000
ENTRYPOINT ["/usr/local/bin/node", "server.js"]
