-- Phase 1 M1.1: the control-plane tables under row-level security
-- (docs/BRIEF.md §5 Tenancy, plan section 16, threat TM-008).
--
-- Every request runs in one transaction that sets two transaction-local
-- settings, which the policies below read:
--   app.workspace_id  the workspace the request acts in (may be empty)
--   app.user_id       the signed-in user (may be empty)
-- With neither set, every policy matches nothing (fail closed).
-- Ids are prefixed, sortable text (AGENTS.md §11, crates/domain/src/ids.rs).
-- Forward-only; later changes follow expand-then-contract.

CREATE FUNCTION app_workspace_id() RETURNS text
    LANGUAGE sql STABLE PARALLEL SAFE
    AS $$ SELECT NULLIF(current_setting('app.workspace_id', true), '') $$;

CREATE FUNCTION app_user_id() RETURNS text
    LANGUAGE sql STABLE PARALLEL SAFE
    AS $$ SELECT NULLIF(current_setting('app.user_id', true), '') $$;

-- People. Not workspace-scoped: a user sees their own row, and the rows of
-- members of the workspace the request acts in.
CREATE TABLE users (
    id          text        PRIMARY KEY CHECK (id ~ '^usr_[0-7][0-9a-hjkmnp-tv-z]{25}$'),
    subject     text        NOT NULL UNIQUE CHECK (char_length(subject) BETWEEN 1 AND 256),
    email       text        NOT NULL CHECK (char_length(email) BETWEEN 3 AND 320),
    created_at  timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE workspaces (
    id          text        PRIMARY KEY CHECK (id ~ '^ws_[0-7][0-9a-hjkmnp-tv-z]{25}$'),
    name        text        NOT NULL CHECK (char_length(name) BETWEEN 1 AND 100),
    status      text        NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'disabled')),
    created_at  timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE memberships (
    workspace_id text        NOT NULL REFERENCES workspaces (id),
    user_id      text        NOT NULL REFERENCES users (id),
    role         text        NOT NULL CHECK (role IN ('owner', 'editor', 'viewer')),
    created_at   timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (workspace_id, user_id)
);

CREATE INDEX memberships_user ON memberships (user_id);

-- Only a hash of the invitation token is stored.
CREATE TABLE invitations (
    id           text        PRIMARY KEY CHECK (id ~ '^inv_[0-7][0-9a-hjkmnp-tv-z]{25}$'),
    workspace_id text        NOT NULL REFERENCES workspaces (id),
    email        text        NOT NULL CHECK (char_length(email) BETWEEN 3 AND 320),
    role         text        NOT NULL CHECK (role IN ('owner', 'editor', 'viewer')),
    token_hash   bytea       NOT NULL UNIQUE CHECK (octet_length(token_hash) = 32),
    invited_by   text        NOT NULL REFERENCES users (id),
    created_at   timestamptz NOT NULL DEFAULT now(),
    expires_at   timestamptz NOT NULL,
    accepted_at  timestamptz
);

CREATE INDEX invitations_workspace ON invitations (workspace_id);

CREATE TABLE projects (
    id           text        PRIMARY KEY CHECK (id ~ '^prj_[0-7][0-9a-hjkmnp-tv-z]{25}$'),
    workspace_id text        NOT NULL REFERENCES workspaces (id),
    name         text        NOT NULL CHECK (char_length(name) BETWEEN 1 AND 100),
    slug         text        NOT NULL CHECK (slug ~ '^[a-z0-9]([a-z0-9-]{0,38}[a-z0-9])?$'),
    backend      text        NOT NULL CHECK (backend IN ('rust-actix')),
    web_kind     text        NOT NULL CHECK (web_kind IN ('static', 'server')),
    repository   text        CHECK (char_length(repository) BETWEEN 1 AND 200),
    status       text        NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'archived')),
    created_at   timestamptz NOT NULL DEFAULT now(),
    UNIQUE (workspace_id, slug),
    UNIQUE (workspace_id, id)
);

-- Builder sessions (plan section 16 `sessions`; named apart from the
-- sign-in `sessions` table of migration 0002). The composite key makes a
-- session's workspace match its project's.
CREATE TABLE builder_sessions (
    id             text        PRIMARY KEY CHECK (id ~ '^ses_[0-7][0-9a-hjkmnp-tv-z]{25}$'),
    workspace_id   text        NOT NULL,
    project_id     text        NOT NULL,
    working_branch text        NOT NULL CHECK (working_branch ~ '^work/ses_[0-9a-hjkmnp-tv-z]{26}$'),
    state          text        NOT NULL DEFAULT 'starting'
                               CHECK (state IN ('starting', 'running', 'paused', 'stopped', 'failed')),
    input_tokens   bigint      NOT NULL DEFAULT 0 CHECK (input_tokens >= 0),
    output_tokens  bigint      NOT NULL DEFAULT 0 CHECK (output_tokens >= 0),
    created_at     timestamptz NOT NULL DEFAULT now(),
    updated_at     timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (workspace_id, project_id) REFERENCES projects (workspace_id, id),
    UNIQUE (workspace_id, id)
);

CREATE INDEX builder_sessions_project ON builder_sessions (project_id);

CREATE TABLE messages (
    id           text        PRIMARY KEY CHECK (id ~ '^msg_[0-7][0-9a-hjkmnp-tv-z]{25}$'),
    workspace_id text        NOT NULL,
    session_id   text        NOT NULL,
    author       text        NOT NULL CHECK (author IN ('customer', 'agent', 'system')),
    content      text        NOT NULL CHECK (char_length(content) BETWEEN 1 AND 16000),
    created_at   timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (workspace_id, session_id) REFERENCES builder_sessions (workspace_id, id)
);

CREATE INDEX messages_session ON messages (session_id, id);

-- Metered usage: append-only for the application role.
CREATE TABLE usage_events (
    id           text        PRIMARY KEY CHECK (id ~ '^use_[0-7][0-9a-hjkmnp-tv-z]{25}$'),
    workspace_id text        NOT NULL REFERENCES workspaces (id),
    kind         text        NOT NULL CHECK (kind ~ '^[a-z][a-z0-9_.]{0,63}$'),
    quantity     bigint      NOT NULL CHECK (quantity >= 0),
    cost_usd     numeric(14, 6) NOT NULL DEFAULT 0 CHECK (cost_usd >= 0),
    created_at   timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX usage_events_workspace ON usage_events (workspace_id, created_at);

-- The append-only audit record (TM-018). Ids only, never personal data or
-- secrets in `details`.
CREATE TABLE audit_events (
    id           text        PRIMARY KEY CHECK (id ~ '^evt_[0-7][0-9a-hjkmnp-tv-z]{25}$'),
    workspace_id text        NOT NULL REFERENCES workspaces (id),
    actor        text        NOT NULL CHECK (char_length(actor) BETWEEN 1 AND 100),
    action       text        NOT NULL CHECK (action ~ '^[a-z][a-z0-9_.]{0,63}$'),
    subject      text        NOT NULL CHECK (char_length(subject) BETWEEN 1 AND 100),
    details      jsonb       NOT NULL DEFAULT '{}'::jsonb CHECK (octet_length(details::text) <= 4096),
    created_at   timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX audit_events_workspace ON audit_events (workspace_id, id);

-- Row-level security for the application role. It is not FORCEd: the
-- table owner is the migration role, and the SECURITY DEFINER lookups below
-- run as that owner. The application role owns nothing and cannot bypass
-- these policies (migration 0003).
ALTER TABLE users            ENABLE ROW LEVEL SECURITY;
ALTER TABLE workspaces       ENABLE ROW LEVEL SECURITY;
ALTER TABLE memberships      ENABLE ROW LEVEL SECURITY;
ALTER TABLE invitations      ENABLE ROW LEVEL SECURITY;
ALTER TABLE projects         ENABLE ROW LEVEL SECURITY;
ALTER TABLE builder_sessions ENABLE ROW LEVEL SECURITY;
ALTER TABLE messages         ENABLE ROW LEVEL SECURITY;
ALTER TABLE usage_events     ENABLE ROW LEVEL SECURITY;
ALTER TABLE audit_events     ENABLE ROW LEVEL SECURITY;

-- A user's own memberships, without going through the memberships policy
-- (which itself refers to the user). SECURITY DEFINER runs as the
-- migration role; it reads only rows for the current app.user_id.
CREATE FUNCTION app_user_workspaces() RETURNS SETOF text
    LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public
    AS $$ SELECT workspace_id FROM memberships WHERE user_id = app_user_id() $$;
REVOKE ALL ON FUNCTION app_user_workspaces() FROM PUBLIC;

-- Two narrow lookups that must work before the request knows its user or
-- workspace. Each returns one id and nothing else:
--   the user id for a sign-in subject (from a validated token), at sign-in;
--   the workspace of a live invitation, for the token's holder to accept it.
CREATE FUNCTION app_user_id_for_subject(p_subject text) RETURNS text
    LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public
    AS $$ SELECT id FROM users WHERE subject = p_subject $$;
REVOKE ALL ON FUNCTION app_user_id_for_subject(text) FROM PUBLIC;

CREATE FUNCTION app_invitation_workspace(p_token_hash bytea) RETURNS text
    LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public
    AS $$ SELECT workspace_id FROM invitations
          WHERE token_hash = p_token_hash AND accepted_at IS NULL AND expires_at > now() $$;
REVOKE ALL ON FUNCTION app_invitation_workspace(bytea) FROM PUBLIC;

-- users: own row; members of the current workspace; a new user may insert
-- only their own row.
CREATE POLICY users_read ON users FOR SELECT TO shipsure_app
    USING (id = app_user_id()
           OR id IN (SELECT user_id FROM memberships WHERE workspace_id = app_workspace_id()));
CREATE POLICY users_insert ON users FOR INSERT TO shipsure_app
    WITH CHECK (id = app_user_id());
CREATE POLICY users_update ON users FOR UPDATE TO shipsure_app
    USING (id = app_user_id()) WITH CHECK (id = app_user_id());

-- workspaces: the current one, and any the user belongs to (to list them).
-- Writes only to the current workspace.
CREATE POLICY workspaces_read ON workspaces FOR SELECT TO shipsure_app
    USING (id = app_workspace_id() OR id IN (SELECT app_user_workspaces()));
CREATE POLICY workspaces_insert ON workspaces FOR INSERT TO shipsure_app
    WITH CHECK (id = app_workspace_id());
CREATE POLICY workspaces_update ON workspaces FOR UPDATE TO shipsure_app
    USING (id = app_workspace_id()) WITH CHECK (id = app_workspace_id());

-- memberships: the current workspace's, plus the user's own (to list their
-- workspaces). Writes only in the current workspace.
CREATE POLICY memberships_read ON memberships FOR SELECT TO shipsure_app
    USING (workspace_id = app_workspace_id() OR user_id = app_user_id());
CREATE POLICY memberships_write ON memberships FOR INSERT TO shipsure_app
    WITH CHECK (workspace_id = app_workspace_id());
CREATE POLICY memberships_update ON memberships FOR UPDATE TO shipsure_app
    USING (workspace_id = app_workspace_id()) WITH CHECK (workspace_id = app_workspace_id());
CREATE POLICY memberships_delete ON memberships FOR DELETE TO shipsure_app
    USING (workspace_id = app_workspace_id());

-- Every other table: the current workspace only, for every command.
CREATE POLICY invitations_workspace ON invitations FOR ALL TO shipsure_app
    USING (workspace_id = app_workspace_id()) WITH CHECK (workspace_id = app_workspace_id());
CREATE POLICY projects_workspace ON projects FOR ALL TO shipsure_app
    USING (workspace_id = app_workspace_id()) WITH CHECK (workspace_id = app_workspace_id());
CREATE POLICY builder_sessions_workspace ON builder_sessions FOR ALL TO shipsure_app
    USING (workspace_id = app_workspace_id()) WITH CHECK (workspace_id = app_workspace_id());
CREATE POLICY messages_workspace ON messages FOR ALL TO shipsure_app
    USING (workspace_id = app_workspace_id()) WITH CHECK (workspace_id = app_workspace_id());
CREATE POLICY usage_events_workspace ON usage_events FOR ALL TO shipsure_app
    USING (workspace_id = app_workspace_id()) WITH CHECK (workspace_id = app_workspace_id());
CREATE POLICY audit_events_workspace ON audit_events FOR ALL TO shipsure_app
    USING (workspace_id = app_workspace_id()) WITH CHECK (workspace_id = app_workspace_id());

-- Grants: exactly what the application needs. Audit and usage rows are
-- insert-only (TM-018): no UPDATE or DELETE.
GRANT EXECUTE ON FUNCTION app_workspace_id(), app_user_id(), app_user_workspaces(),
    app_user_id_for_subject(text), app_invitation_workspace(bytea) TO shipsure_app;
GRANT SELECT, INSERT, UPDATE         ON users, workspaces, projects, builder_sessions TO shipsure_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON memberships, invitations TO shipsure_app;
GRANT SELECT, INSERT                 ON messages, usage_events, audit_events TO shipsure_app;
