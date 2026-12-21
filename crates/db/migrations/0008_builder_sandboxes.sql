-- Builder sandboxes (Phase 1 M1.6, decision 0041). Expand only: new
-- nullable or defaulted columns on builder_sessions and two narrow lookups.

-- Who started the session (the per-tester cap counts these), the sandbox's
-- runtime reference, when the session was last used (idle stop) and why it
-- stopped.
ALTER TABLE builder_sessions
    ADD COLUMN started_by   text        REFERENCES users (id),
    ADD COLUMN sandbox      text        CHECK (char_length(sandbox) BETWEEN 1 AND 300),
    ADD COLUMN last_seen_at timestamptz NOT NULL DEFAULT now(),
    ADD COLUMN stop_reason  text        CHECK (stop_reason ~ '^[a-z][a-z0-9-]{0,39}$');

CREATE INDEX builder_sessions_active ON builder_sessions (started_by)
    WHERE state IN ('starting', 'running');

-- The current user's active sessions in every workspace, for the cap
-- (TM-052). Row-level security limits normal queries to one workspace, so
-- this SECURITY DEFINER lookup returns a count and nothing else.
CREATE FUNCTION app_active_sessions_for_user() RETURNS bigint
    LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public
    AS $$ SELECT count(*) FROM builder_sessions
          WHERE started_by = app_user_id() AND state IN ('starting', 'running') $$;
REVOKE ALL ON FUNCTION app_active_sessions_for_user() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION app_active_sessions_for_user() TO shipsure_app;

-- Every active session, for the worker's reaper: ids, the sandbox
-- reference and times only. Updates go through the session's own
-- workspace scope.
CREATE FUNCTION app_active_builder_sessions()
    RETURNS TABLE (id text, workspace_id text, state text, sandbox text,
                   created_at timestamptz, last_seen_at timestamptz)
    LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public
    AS $$ SELECT id, workspace_id, state, sandbox, created_at, last_seen_at
          FROM builder_sessions WHERE state IN ('starting', 'running') ORDER BY id $$;
REVOKE ALL ON FUNCTION app_active_builder_sessions() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION app_active_builder_sessions() TO shipsure_app;
