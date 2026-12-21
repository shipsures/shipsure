# my-app

A web app with a Rust backend (Actix Web, PostgreSQL) and a web frontend, built on Shipsure. It is a normal Git repository: you can run, change and deploy it without Shipsure.

## Run it locally

You need Rust (the version in `backend/rust-toolchain.toml`), Docker and Node.js 24.

1. Start a database:
   ```bash
   docker run -d --name app-db -e POSTGRES_PASSWORD=postgres -p 5432:5432 postgres:18-alpine
   ```
2. Start the backend. It creates its tables on start:
   ```bash
   cd backend
   DATABASE_URL=postgres://postgres:postgres@localhost:5432/postgres \
   APP_ORIGIN=http://localhost:5173 \
   EMAIL_FROM=app@localhost \
   cargo run
   ```
3. Start the frontend: see `frontend/README.md`.

With `PLATFORM_PROVIDER` unset, the app uses the platform SDK's `local` back end:
- files go to `.platform-local/storage/`;
- emails are written to `.platform-local/outbox/email.jsonl` instead of being sent, which is where you'll find the email verification link after signing up.

## Test it

```bash
cd backend
DATABASE_URL=postgres://postgres:postgres@localhost:5432/postgres cargo test
```

Each test gets its own fresh database.

## Configuration

| Variable | What it is |
| --- | --- |
| `DATABASE_URL` | PostgreSQL connection string |
| `APP_ORIGIN` | The address people open the app at, for example `https://bookings.example.se`. Email links start with it, and changes from other origins are refused |
| `EMAIL_FROM` | Sender address for emails |
| `PORT` | HTTP port (default 8080) |
| `LOG_LEVEL` | `info` by default |
| `PLATFORM_PROVIDER` | `local` (default). Set by the platform when hosted |
| `PLATFORM_LOCAL_DIR` | Where the `local` back end keeps files (default `.platform-local`) |

## Deploy it yourself

Build the backend image from the repository root:

```bash
docker build -t my-app-backend .
```

Then run it anywhere that runs containers, with a PostgreSQL database and the variables above.
