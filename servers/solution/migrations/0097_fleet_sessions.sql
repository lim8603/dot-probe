-- 0097 — the service session a running solution holds with its fleet (ADR-084).
--
-- Solution opens a session (`OpenSession`) before the start's `InitFleet`, and
-- every `InitFleet`, `SyncFleet` and `ShutdownFleet` carries its id; the fleet
-- takes only its current session's. `ready_at` is set once that session's
-- `InitFleet` has finished: until then the solution's overrides are refused and
-- no sync is sent, since the start carries them.
--
-- One row per solution: a new session replaces the one before. The row goes
-- when the fleet refuses the session as stale, when the fleet lets the solution
-- go, and when the solution starts again.
--
-- `session_id` NULL = a fleet older than sessions answered the start: the
-- solution works with it as before sessions (one release of mixed versions).

CREATE TABLE fleet_sessions (
    solution_id UUID PRIMARY KEY REFERENCES solutions (id) ON DELETE CASCADE,
    session_id  UUID,
    opened_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    ready_at    TIMESTAMPTZ
);
