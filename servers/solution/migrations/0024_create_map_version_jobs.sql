-- Background publish jobs for map versions — ADR-028 §7 (Amendment, #108).
--
-- Publishing rasterizes a whole tile pyramid, which takes seconds to minutes.
-- The request no longer waits for it: parsing, validation and the duplicate
-- check stay synchronous (so bad input is still 404/422/409), and the expensive
-- rasterize-and-store half runs in the background against this row.
--
-- The state lives in the database rather than in memory on purpose. An
-- in-memory job disappears when the process restarts, and the wizard that was
-- polling it would poll forever with nothing on the other end. With a row, a
-- restart can mark whatever was still `rendering` as failed, and the poll ends.
CREATE TABLE map_version_jobs (
    id              UUID         PRIMARY KEY DEFAULT gen_random_uuid(),
    map_id          UUID         NOT NULL REFERENCES maps (id) ON DELETE CASCADE,
    -- Staged upload this publish was derived from — kept for diagnosis; the
    -- staged file itself is removed once the job completes.
    import_id       UUID         NOT NULL,
    -- rendering | storing | completed | failed. Parsing is already done by the
    -- time the row exists, so there is no `parsing` state.
    status          VARCHAR(20)  NOT NULL,
    source_filename VARCHAR(500) NOT NULL,
    -- Content hash decided synchronously, before the job was queued. Lets a
    -- caller recognise its own publish without waiting for completion.
    content_hash    VARCHAR(64)  NOT NULL,
    -- Set when the job completes. ON DELETE SET NULL so reclaiming a version's
    -- assets does not drag its job history away with it.
    map_version_id  UUID         REFERENCES map_versions (id) ON DELETE SET NULL,
    -- Failure reason, shown verbatim in the wizard.
    error           TEXT,
    created_by      UUID         REFERENCES users (id),
    created_at      TIMESTAMPTZ  NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ  NOT NULL DEFAULT now()
);

CREATE INDEX idx_map_version_jobs_map ON map_version_jobs (map_id);
-- Startup recovery scans by status to close out jobs orphaned by a restart.
CREATE INDEX idx_map_version_jobs_status ON map_version_jobs (status);
