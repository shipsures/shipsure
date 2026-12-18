-- Thin slice (M0.8): the transactional outbox (decision 0004) and the
-- worker's record of handled messages (idempotency on message id).
-- Forward-only; later changes follow expand-then-contract.

CREATE TABLE outbox (
    id          uuid PRIMARY KEY,
    topic       text        NOT NULL CHECK (char_length(topic) BETWEEN 1 AND 100),
    payload     jsonb       NOT NULL,
    created_at  timestamptz NOT NULL DEFAULT now(),
    sent_at     timestamptz
);

CREATE INDEX outbox_unsent ON outbox (created_at) WHERE sent_at IS NULL;

CREATE TABLE processed_messages (
    message_id   uuid PRIMARY KEY,
    topic        text        NOT NULL,
    processed_at timestamptz NOT NULL DEFAULT now()
);
