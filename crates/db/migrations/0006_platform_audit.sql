-- Platform admin actions (Phase 1 M1.2, decision 0037): every action of a
-- platform admin is audited (plan section 16, "Roles"). These belong to no
-- workspace, so they cannot go in audit_events. Insert-only for the
-- application (TM-018): it cannot read, change or delete them, and
-- row-level security is on with an insert policy only, so a later grant
-- would still read nothing.

CREATE TABLE platform_audit_events (
    id          text        PRIMARY KEY CHECK (id ~ '^evt_[0-7][0-9a-hjkmnp-tv-z]{25}$'),
    actor       text        NOT NULL CHECK (char_length(actor) BETWEEN 1 AND 256),
    action      text        NOT NULL CHECK (action ~ '^[a-z][a-z0-9_.]{0,63}$'),
    subject     text        NOT NULL CHECK (char_length(subject) BETWEEN 1 AND 256),
    details     jsonb       NOT NULL DEFAULT '{}'::jsonb CHECK (octet_length(details::text) <= 4096),
    created_at  timestamptz NOT NULL DEFAULT now()
);

ALTER TABLE platform_audit_events ENABLE ROW LEVEL SECURITY;
CREATE POLICY platform_audit_insert ON platform_audit_events FOR INSERT TO shipsure_app
    WITH CHECK (true);
GRANT INSERT ON platform_audit_events TO shipsure_app;
