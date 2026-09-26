-- 0085 — what each host was told to do for time, what its time service says, and
-- the record of every "sync all" (ADR-080 · TASK-194 T3c · T3d).
--
-- `time_role` = the role last taken by the agent ({"serve": true, "upstream": [...]}
-- or {"serve": false, "server": "..."}); a different wanted role, or a
-- `time_role_error`, sends it again on the next round. `time_synced` ·
-- `time_source` · `time_checked_at` = the OS time service's own state, read
-- every round.

ALTER TABLE sw_instances
    ADD COLUMN time_role        JSONB,
    ADD COLUMN time_role_error  TEXT,
    ADD COLUMN time_synced      BOOLEAN,
    ADD COLUMN time_source      VARCHAR(200),
    ADD COLUMN time_checked_at  TIMESTAMPTZ;

CREATE TABLE clock_sync_runs (
    id           UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    requested_by UUID        REFERENCES users(id) ON DELETE SET NULL,
    started_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    finished_at  TIMESTAMPTZ
);

CREATE TABLE clock_sync_results (
    run_id      UUID             NOT NULL REFERENCES clock_sync_runs(id) ON DELETE CASCADE,
    instance_id UUID             NOT NULL REFERENCES sw_instances(id) ON DELETE CASCADE,
    ok          BOOLEAN          NOT NULL,
    reason      TEXT             NOT NULL DEFAULT '',
    synced      BOOLEAN,
    source      VARCHAR(200),
    offset_ms   DOUBLE PRECISION,
    PRIMARY KEY (run_id, instance_id)
);
