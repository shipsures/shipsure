# Frontend (Next.js)

Next.js with server rendering (`web.kind: server` in `platform.yaml`). It calls only the app's own backend: `/api` is forwarded to it (`BACKEND_URL`), and `lib/session.ts` asks the backend who is signed in. It holds no secrets and never reaches the database.

These files are protected: a change ships only after a reviewer signs off.
- `Dockerfile`;
- `next.config.ts`;
- `lib/session.ts`;
- every route handler (`route.ts`) and server action.

## Run it

Start the backend first (see the repository's `README.md`), with `APP_ORIGIN=http://localhost:3000`. Then:

```bash
pnpm install
pnpm dev        # http://localhost:3000
```

## Test and build

```bash
pnpm test
pnpm build
docker build -t my-app-frontend .
```
