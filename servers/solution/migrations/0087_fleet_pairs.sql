-- 0087 — redundant fleet pairs and the lease this server witnesses for them
-- (TASK-193 R10b · ADR-081 D9).
--
-- A pair whose fleets each keep their own ledger database cannot hold its
-- active lease in a ledger; this server is the third vote. Whether a holder
-- lapsed is judged on this server's monotonic clock and never stored: these
-- columns keep who holds it, how many times it changed hands and how the
-- holder last reported the other host's database, so a restart of this server
-- neither forgets the holder nor lets a behind standby take over.

CREATE TABLE fleet_pairs (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name          VARCHAR(100) NOT NULL UNIQUE,
    host_a        VARCHAR(255) NOT NULL,
    host_b        VARCHAR(255) NOT NULL,
    -- The run holding the lease; NULL when nobody does (never taken, or let go).
    holder_epoch  UUID,
    -- The host that held it last, kept when it lets go: that host's database
    -- is the primary, so it may take the lease back whatever the standby's state.
    holder_host   VARCHAR(255),
    generation    BIGINT NOT NULL DEFAULT 0,
    standby_db    VARCHAR(12) NOT NULL DEFAULT 'unknown'
        CHECK (standby_db IN ('unknown', 'synchronous', 'behind')),
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (host_a <> host_b)
);
