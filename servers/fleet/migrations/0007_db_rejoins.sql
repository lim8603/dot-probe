-- An old primary that rejoined as a standby, as its host's agent recorded it
-- (ADR-081 D9). A pair that keeps a database per host fails over by promoting
-- the standby; the old primary is then rewound onto the new one, which drops
-- whatever it wrote past the point the two diverged. Only writes nobody was
-- told were committed can be there, but a person should know it happened: the
-- agent writes one row here on the new primary, and the active fleet raises an
-- alarm for each row it has not alarmed yet. Replicated with the ledger, so the
-- record outlives the next failover.
--
-- Older fleets do not read this table: `ledger.compat` stays as it is.
CREATE TABLE ledger.db_rejoins (
    id              bigserial   PRIMARY KEY,
    at              timestamptz NOT NULL DEFAULT now(),
    -- The host whose database rejoined.
    host            text        NOT NULL,
    -- 'rewind', 'basebackup', or 'failed' when neither worked.
    how             text        NOT NULL CHECK (how IN ('rewind', 'basebackup', 'failed')),
    timeline_from   bigint,
    timeline_to     bigint,
    -- Where the two histories parted, and where the old primary had got to.
    diverged_lsn    pg_lsn,
    old_end_lsn     pg_lsn,
    -- WAL the old primary had past the divergence: dropped by the rejoin.
    discarded_bytes bigint,
    detail          text        NOT NULL DEFAULT '',
    alarmed_at      timestamptz
);

CREATE INDEX db_rejoins_unalarmed_idx
    ON ledger.db_rejoins (id)
    WHERE alarmed_at IS NULL;
