-- Sign-in (decision 0027). Not workspace-scoped: a session belongs to a
-- user, not to a workspace, so these tables carry no row-level security.
-- Neither table stores a token: login_attempts holds the PKCE verifier and
-- nonce for at most ten minutes, and sessions hold only hashes of their ids.

CREATE TABLE login_attempts (
    state_hash    bytea       PRIMARY KEY CHECK (octet_length(state_hash) = 32),
    code_verifier text        NOT NULL CHECK (char_length(code_verifier) BETWEEN 43 AND 128),
    nonce         text        NOT NULL CHECK (char_length(nonce) BETWEEN 16 AND 128),
    return_to     text        NOT NULL CHECK (char_length(return_to) BETWEEN 1 AND 512),
    expires_at    timestamptz NOT NULL
);

CREATE INDEX login_attempts_expiry ON login_attempts (expires_at);

CREATE TABLE sessions (
    id_hash      bytea       PRIMARY KEY CHECK (octet_length(id_hash) = 32),
    subject      text        NOT NULL CHECK (char_length(subject) BETWEEN 1 AND 256),
    created_at   timestamptz NOT NULL DEFAULT now(),
    last_seen_at timestamptz NOT NULL DEFAULT now(),
    expires_at   timestamptz NOT NULL
);

CREATE INDEX sessions_expiry ON sessions (expires_at);
