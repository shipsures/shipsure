-- The application's database role (docs/BRIEF.md §5 Tenancy): it owns no
-- tables, cannot bypass row-level security, create objects or roles, and
-- gets only the grants listed here. Migrations run as a separate role (the
-- RDS master user in dev and staging). The password is set outside
-- migrations by `shipsure-worker migrate` (APP_DB_PASSWORD), so it never
-- appears in the repository.
--
-- Every later table migration grants shipsure_app exactly what it needs;
-- audit, gate-decision and sign-off tables get INSERT and SELECT only.

DO $$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'shipsure_app') THEN
        CREATE ROLE shipsure_app NOLOGIN;
    END IF;
END
$$;

ALTER ROLE shipsure_app NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOREPLICATION NOBYPASSRLS;

DO $$
BEGIN
    EXECUTE format('GRANT CONNECT ON DATABASE %I TO shipsure_app', current_database());
END
$$;

REVOKE CREATE ON SCHEMA public FROM PUBLIC;
GRANT USAGE ON SCHEMA public TO shipsure_app;

GRANT SELECT, INSERT, UPDATE, DELETE ON outbox, processed_messages, login_attempts, sessions TO shipsure_app;
