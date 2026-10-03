-- 0094 — whether the fleet has the live override layer (ADR-068 Amendment 4).
--
-- `generation` counts changes to a solution's overrides; every write, clear and
-- promotion hand-over bumps it in the transaction that changes the rows.
-- `delivered` is the highest generation the fleet answered for. Behind =
-- `generation > delivered`, which is what the console shows and what the
-- delivery worker retries.
--
-- A table of its own rather than columns on `solutions`: that row carries the
-- lifecycle's optimistic `version`, and an override write must not contend with
-- a start or a stop for it.

CREATE TABLE solution_override_delivery (
    solution_id  UUID PRIMARY KEY REFERENCES solutions (id) ON DELETE CASCADE,
    generation   BIGINT NOT NULL DEFAULT 0,
    delivered    BIGINT NOT NULL DEFAULT 0,
    -- The last failed attempt's reason, cleared once the fleet catches up.
    failure      VARCHAR(20),
    attempted_at TIMESTAMPTZ,
    CONSTRAINT solution_override_delivery_failure_known
        CHECK (failure IS NULL OR failure IN ('unreachable', 'refused', 'no_fleet'))
);
