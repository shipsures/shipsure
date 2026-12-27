-- What the agent is doing now, for the builder's progress line (decision
-- 0052). Expand only: two nullable columns. The runner reports a fixed
-- kind through the model proxy; the agent's reply clears it.
ALTER TABLE builder_sessions
    ADD COLUMN activity    text CHECK (activity IN ('thinking', 'reading', 'changing', 'checking', 'saving')),
    ADD COLUMN activity_at timestamptz;
