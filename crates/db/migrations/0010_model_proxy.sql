-- The model proxy (Phase 1 M1.8, decision 0045). Expand only: nullable
-- columns, an index and a function.

-- A model call's usage belongs to a session as well as a workspace.
ALTER TABLE usage_events
    ADD COLUMN session_id text,
    ADD FOREIGN KEY (workspace_id, session_id) REFERENCES builder_sessions (workspace_id, id);

CREATE INDEX usage_events_session ON usage_events (session_id, created_at)
    WHERE session_id IS NOT NULL;
CREATE INDEX usage_events_model ON usage_events (created_at)
    WHERE kind LIKE 'model.%';

-- A checkpoint the agent made has a second, technical summary for a
-- reviewer (plan section 8: two summaries per change).
ALTER TABLE checkpoints
    ADD COLUMN technical_summary text CHECK (char_length(technical_summary) BETWEEN 1 AND 2000);

-- The platform's model spend since `p_since`, across every workspace, for
-- the hard monthly cap (0033, TM-025). SECURITY DEFINER so that row-level
-- security stays on for everything else; it returns one number and nothing
-- about any workspace.
CREATE FUNCTION app_platform_model_spend(p_since timestamptz) RETURNS numeric
    LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public
    AS $$ SELECT coalesce(sum(cost_usd), 0) FROM usage_events
          WHERE kind LIKE 'model.%' AND created_at >= p_since $$;
REVOKE ALL ON FUNCTION app_platform_model_spend(timestamptz) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION app_platform_model_spend(timestamptz) TO shipsure_app;
