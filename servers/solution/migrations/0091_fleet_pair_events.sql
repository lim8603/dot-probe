-- 0091 — the witness judges an old primary database and has its host's agent
-- rejoin it (ADR-081 D9, ADR-083).
--
-- Before: each host's agent read both databases of a pair, judged its own the
-- old primary on the timelines alone and rewound it, and the fleet recorded in
-- its ledger which timeline a lease had promoted so the agent could tell a
-- failover from a promotion by hand.
--
-- After: the witness already knows whom it gave the lease to. It keeps how the
-- holder's database came to be the primary (`lease_db`) and on which timeline,
-- judges a returning host's database from what that host's fleet reports, and
-- records what it did and what a person must settle in `fleet_pair_events`. The
-- active fleet raises each event as an alarm and acknowledges it.

ALTER TABLE fleet_pairs
    -- `pending`: the lease changed hands and the holder has not reported its
    -- database yet; `pending_retaken`: the same, taken by the host that held it
    -- last (or the pair's first lease), whose primary is its own;
    -- `explained`: the holder promoted its standby with this lease, or took
    -- back its own primary; `unexplained`: the holder's database was already a
    -- primary it had not held — promoted by something else, so nothing is
    -- rewound onto it automatically.
    ADD COLUMN lease_db VARCHAR(16) NOT NULL DEFAULT 'pending'
        CHECK (lease_db IN ('pending', 'pending_retaken', 'explained', 'unexplained')),
    -- The timeline the holder writes on, once reported.
    ADD COLUMN lease_timeline BIGINT,
    -- The roles this server sent the hosts' agents, which judged and rewound on
    -- their own: gone with that judgement.
    DROP COLUMN main_db_taken,
    DROP COLUMN backup_db_taken,
    DROP COLUMN main_db_error,
    DROP COLUMN backup_db_error;

CREATE TABLE fleet_pair_events (
    id              BIGSERIAL PRIMARY KEY,
    pair_id         UUID NOT NULL REFERENCES fleet_pairs (id) ON DELETE CASCADE,
    -- The lease generation it happened under: one of each kind per host per
    -- generation, so a failed rejoin is not repeated every few seconds.
    generation      BIGINT NOT NULL,
    host            VARCHAR(255) NOT NULL,
    -- `rejoin`: the witness had the host's agent rejoin its old primary;
    -- `unexplained`: the holder's database was promoted by something else;
    -- `diverged`: a host's database is a primary the witness cannot place
    -- behind the holder's.
    kind            VARCHAR(12) NOT NULL CHECK (kind IN ('rejoin', 'unexplained', 'diverged')),
    -- For a rejoin: `running` until it ends, then `rewind`, `basebackup`,
    -- `none` (already a standby) or `failed`. `failed` for the other kinds.
    how             VARCHAR(12) NOT NULL,
    timeline_from   BIGINT,
    timeline_to     BIGINT,
    diverged_lsn    VARCHAR(24),
    old_end_lsn     VARCHAR(24),
    discarded_bytes BIGINT,
    detail          TEXT NOT NULL DEFAULT '',
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    finished_at     TIMESTAMPTZ,
    -- When the active fleet acknowledged raising it.
    notified_at     TIMESTAMPTZ,
    UNIQUE (pair_id, generation, host, kind)
);

CREATE INDEX fleet_pair_events_unnotified_idx
    ON fleet_pair_events (pair_id, id)
    WHERE notified_at IS NULL AND finished_at IS NOT NULL;
