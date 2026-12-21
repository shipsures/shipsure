// The frontend builds to static files (`web.kind: static`). It calls only
// the app's own backend, on the same origin under /api. In development and
// preview, Vite forwards /api and /healthz to the backend (BACKEND_URL,
// default http://127.0.0.1:8080), so the browser sees one origin.
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

const backend = process.env.BACKEND_URL ?? "http://127.0.0.1:8080";
const proxy = {
  "/api": { target: backend, changeOrigin: false },
  "/healthz": { target: backend, changeOrigin: false },
};

export default defineConfig({
  plugins: [react()],
  server: { port: 5173, strictPort: true, proxy },
  preview: { port: 5173, strictPort: true, proxy },
  build: { outDir: "dist", sourcemap: false },
});
