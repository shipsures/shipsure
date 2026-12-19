-- The application's database role (docs/BRIEF.md §5 Tenancy): it owns no
-- tables, cannot bypass row-level security, create objects or roles, and
-- gets only the grants listed here. Migrations run as a separate role (the
-- RDS master user in dev and staging). The password is set outside
-- migrations by `shipsure-worker migrate` (APP_DB_PASSWORD), so it never
-- appears in the repository.
--
-- Every later table migration grants shipsure_app exactly what it needs;
-- audit, gate-decision and sign-off tables get INSERT and SELECT only.

-- Runs as a non-superuser in RDS (the master user has CREATEROLE but not
-- SUPERUSER, BYPASSRLS or REPLICATION), and PostgreSQL 16+ lets only holders
-- of those attributes name them in CREATE or ALTER ROLE. So the role is
-- created with the defaults (NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION
-- NOBYPASSRLS) and checked: a pre-existing role with any of those attributes
-- stops the migration (fail closed) rather than being altered.
DO $$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'shipsure_app') THEN
        CREATE ROLE shipsure_app NOLOGIN NOINHERIT;
    END IF;
    IF EXISTS (
        SELECT FROM pg_roles
        WHERE rolname = 'shipsure_app'
          AND (rolsuper OR rolcreatedb OR rolcreaterole OR rolreplication OR rolbypassrls OR rolinherit)
    ) THEN
        RAISE EXCEPTION 'role shipsure_app has an attribute it must not have';
    END IF;
END
$$;

DO $$
BEGIN
    EXECUTE format('GRANT CONNECT ON DATABASE %I TO shipsure_app', current_database());
END
$$;

REVOKE CREATE ON SCHEMA public FROM PUBLIC;
GRANT USAGE ON SCHEMA public TO shipsure_app;

GRANT SELECT, INSERT, UPDATE, DELETE ON outbox, processed_messages, login_attempts, sessions TO shipsure_app;
