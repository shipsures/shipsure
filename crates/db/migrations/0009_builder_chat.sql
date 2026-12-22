-- Builder chat and checkpoints (Phase 1 M1.7, decision 0043). Expand only:
-- two nullable columns on messages and a new table.

-- Who wrote a customer message, and the client's idempotency key, so a
-- retried send stores the message once.
ALTER TABLE messages
    ADD COLUMN author_id  text REFERENCES users (id),
    ADD COLUMN client_key text CHECK (char_length(client_key) BETWEEN 1 AND 128);

CREATE UNIQUE INDEX messages_client_key ON messages (session_id, client_key)
    WHERE client_key IS NOT NULL;

-- Checkpoints: commits on a session's working branch, each with a summary
-- in plain language. An undo is a new commit that restores the tree from
-- before an earlier checkpoint; history is never rewritten (TM-051).
-- Append-only for the application role.
CREATE TABLE checkpoints (
    id           text        PRIMARY KEY CHECK (id ~ '^chk_[0-7][0-9a-hjkmnp-tv-z]{25}$'),
    workspace_id text        NOT NULL,
    session_id   text        NOT NULL,
    commit_sha   text        NOT NULL CHECK (commit_sha ~ '^[0-9a-f]{40}$'),
    kind         text        NOT NULL CHECK (kind IN ('change', 'undo')),
    summary      text        NOT NULL CHECK (char_length(summary) BETWEEN 1 AND 200),
    undoes       text        REFERENCES checkpoints (id),
    created_at   timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (workspace_id, session_id) REFERENCES builder_sessions (workspace_id, id),
    UNIQUE (session_id, commit_sha),
    CHECK ((kind = 'undo') = (undoes IS NOT NULL))
);

CREATE INDEX checkpoints_session ON checkpoints (session_id, id);

ALTER TABLE checkpoints ENABLE ROW LEVEL SECURITY;
CREATE POLICY checkpoints_workspace ON checkpoints FOR ALL TO shipsure_app
    USING (workspace_id = app_workspace_id()) WITH CHECK (workspace_id = app_workspace_id());
GRANT SELECT, INSERT ON checkpoints TO shipsure_app;
