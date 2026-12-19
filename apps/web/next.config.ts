import type { NextConfig } from "next";

// The web app holds no tokens, secrets or database access (decision 0027).
// In AWS, CloudFront sends /v1/* straight to the API on the same origin.
// Locally, `API_DEV_PROXY` (for example http://127.0.0.1:8080) makes
// `next dev` forward /v1/* to a local API so the browser sees one origin.
const devProxy = process.env.NODE_ENV === "development" ? process.env.API_DEV_PROXY : undefined;

const config: NextConfig = {
  output: "standalone",
  poweredByHeader: false,
  reactStrictMode: true,
  async headers() {
    return [
      {
        source: "/:path*",
        headers: [
          { key: "X-Content-Type-Options", value: "nosniff" },
          // Not "no-referrer": under it, browsers send `Origin: null` on form
          // POSTs, and the API's same-origin check (CSRF) then refuses
          // sign-out. "same-origin" still sends nothing to other sites.
          { key: "Referrer-Policy", value: "same-origin" },
          { key: "Strict-Transport-Security", value: "max-age=31536000; includeSubDomains" },
          { key: "Permissions-Policy", value: "camera=(), microphone=(), geolocation=()" },
        ],
      },
    ];
  },
  async rewrites() {
    return devProxy ? [{ source: "/v1/:path*", destination: `${devProxy}/v1/:path*` }] : [];
  },
};

export default config;
