// Protected path. The frontend calls only the app's own backend: /api is
// forwarded to it by app/api/[...path]/route.ts (BACKEND_URL, read when
// the server runs), so the browser sees one origin and the backend's
// origin check applies. No secrets, database or cloud access here.
import { dirname } from "node:path";
import { fileURLToPath } from "node:url";

import type { NextConfig } from "next";

const config: NextConfig = {
  output: "standalone",
  // This folder is the project, wherever it sits (an app repository's
  // frontend/, or the platform repository's templates/).
  outputFileTracingRoot: dirname(fileURLToPath(import.meta.url)),
  // The builder's preview address, set only by the sandbox: the development
  // server accepts its live updates from there. Builds ignore it.
  ...(process.env.PREVIEW_DEV_HOST ? { allowedDevOrigins: [process.env.PREVIEW_DEV_HOST] } : {}),
  poweredByHeader: false,
  reactStrictMode: true,
  async headers() {
    return [
      {
        source: "/:path*",
        headers: [
          { key: "X-Content-Type-Options", value: "nosniff" },
          { key: "Referrer-Policy", value: "same-origin" },
          {
            key: "Content-Security-Policy",
            value: "frame-ancestors 'none'; object-src 'none'; base-uri 'self'; form-action 'self'",
          },
          { key: "Permissions-Policy", value: "camera=(), microphone=(), geolocation=()" },
        ],
      },
    ];
  },
};

export default config;
