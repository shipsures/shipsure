# Frontend (static React)

React built to static files with Vite (`web.kind: static` in `platform.yaml`). It calls only the app's own backend, on the same origin under `/api`.

## Run it

Start the backend first (see the repository's `README.md`), then:

```bash
pnpm install
pnpm dev        # http://localhost:5173, forwards /api to http://127.0.0.1:8080
```

Set `BACKEND_URL` to point at another backend. The backend's `APP_ORIGIN` must be `http://localhost:5173`.

## Test and build

```bash
pnpm test
pnpm build      # static files in dist/
```

Serve `dist/` with `index.html` as the fallback for every path, and send `/api` and `/healthz` to the backend on the same origin.
