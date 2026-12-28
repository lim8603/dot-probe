-- Brings back the two tables 0009 dropped (ADR-077 Amendment 1: a column or
-- table the previous version still uses is removed one version later). The
-- previous fleet records the timeline it promoted in `ledger.db_promotions`
-- when it takes the lease and gives the lease up when that table is missing,
-- so without it a standby one version back could never take over. Its active
-- fleet also reads and marks `ledger.db_rejoins` for alarms.
--
-- This build neither reads nor writes them. They are dropped by a migration
-- that ships after a version no longer needing them has; `ledger.compat` stays
-- as it is.
CREATE TABLE IF NOT EXISTS ledger.db_rejoins (
    id              bigserial   PRIMARY KEY,
    at              timestamptz NOT NULL DEFAULT now(),
    host            text        NOT NULL,
    how             text        NOT NULL CHECK (how IN ('rewind', 'basebackup', 'failed')),
    timeline_from   bigint,
    timeline_to     bigint,
    diverged_lsn    pg_lsn,
    old_end_lsn     pg_lsn,
    discarded_bytes bigint,
    detail          text        NOT NULL DEFAULT '',
    alarmed_at      timestamptz
);

CREATE INDEX IF NOT EXISTS db_rejoins_unalarmed_idx
    ON ledger.db_rejoins (id)
    WHERE alarmed_at IS NULL;

CREATE TABLE IF NOT EXISTS ledger.db_promotions (
    timeline   bigint      PRIMARY KEY,
    at         timestamptz NOT NULL DEFAULT now(),
    host       text        NOT NULL,
    epoch      uuid        NOT NULL,
    generation bigint      NOT NULL
);
