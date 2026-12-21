-- App repositories and GitHub webhook deliveries (Phase 1 M1.5, decision
-- 0040). Expand only.

-- Whether each project's repository (`projects.repository`, migration 0004:
-- "<organisation>/<name>") exists, holds the template files and is
-- protected. Set by the worker.
ALTER TABLE projects
    ADD COLUMN repository_status text NOT NULL DEFAULT 'pending'
        CHECK (repository_status IN ('pending', 'ready', 'failed'));

-- Every verified webhook delivery, once: a delivery id seen before is a
-- replay and is not processed again (TM-014). Platform-wide, so no
-- workspace and no row-level security; the application may read and
-- insert, never change or delete.
CREATE TABLE github_deliveries (
    delivery_id uuid        PRIMARY KEY,
    event       text        NOT NULL CHECK (event ~ '^[a-z_]{1,64}$'),
    action      text        CHECK (action ~ '^[a-z_]{1,64}$'),
    received_at timestamptz NOT NULL DEFAULT now()
);

GRANT SELECT, INSERT ON github_deliveries TO shipsure_app;
