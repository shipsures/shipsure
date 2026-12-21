-- Workspace access (Phase 1, M1.2; decision 0036). Expand only: the previous
-- release ignores the new columns and indexes.
--
-- Who created a workspace, and the client's Idempotency-Key for that
-- request, so a retried create returns the same workspace and the number of
-- workspaces one person creates can be capped (TM-047).

ALTER TABLE workspaces
    ADD COLUMN created_by   text REFERENCES users (id),
    ADD COLUMN creation_key text CHECK (char_length(creation_key) BETWEEN 1 AND 128);

CREATE UNIQUE INDEX workspaces_creation_key ON workspaces (created_by, creation_key)
    WHERE creation_key IS NOT NULL;
CREATE INDEX workspaces_created_by ON workspaces (created_by);

-- At most one open invitation per address in a workspace: inviting the same
-- address again replaces the earlier invitation.
CREATE UNIQUE INDEX invitations_open_email ON invitations (workspace_id, lower(email))
    WHERE accepted_at IS NULL;

-- The workspaces the current user created, whether or not they are still a
-- member. Returns ids only. The cap and the idempotent replay need it, and
-- row-level security hides workspaces the user has left.
CREATE FUNCTION app_created_workspaces() RETURNS TABLE (id text, creation_key text)
    LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public
    AS $$ SELECT id, creation_key FROM workspaces WHERE created_by = app_user_id() $$;
REVOKE ALL ON FUNCTION app_created_workspaces() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION app_created_workspaces() TO shipsure_app;
