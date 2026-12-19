# M0.8 step 9: database settings for AWS and the application role

**Done**
- `shipsure_db::Connect`: services read `DATABASE_URL`, or `DB_HOST`, `DB_PORT`, `DB_NAME`, `DB_USER` and `DB_PASSWORD` (how ECS injects the password from Secrets Manager). Its debug output never shows the URL or password.
- `DB_ROOT_CERT`: an extra trusted CA bundle. The `api` and `worker` images carry the Amazon RDS `eu-north-1` bundle (downloaded at build time, checksum pinned), so TLS to RDS is verified (`verify-full`).
- Migration 0003: the application role `shipsure_app`. No superuser, no RLS bypass, cannot create databases, roles or objects, owns no tables. It may only use `outbox`, `processed_messages`, `login_attempts` and `sessions`. Later table migrations grant it exactly what each table needs.
- `shipsure-worker migrate`: a one-off task run as the migration role. It applies migrations, then lets `shipsure_app` sign in with `APP_DB_PASSWORD`. The password goes in through `format(%L)` with a bound parameter, so quotes in it are safe.

**Verified**
- New tests: the application role's limits (cannot create or alter tables, drop tables, read the migration history or create roles; can insert into the outbox; owns no tables; no superuser or RLS bypass); a password with quotes; idempotent re-runs; no secrets in debug output.
- The worker image's `migrate` command against PostgreSQL 18: migrations applied, the role signs in, `CREATE TABLE` refused ("permission denied for schema public").
- `cargo clippy` clean; 45 Rust tests pass.

**Next**
- The runtime layer (separate pull request).
