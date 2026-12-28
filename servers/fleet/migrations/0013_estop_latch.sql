-- The fleet's emergency stop latch (ADR-088): one row per engage and per
-- release, so the last row is the latch as it stands and the rows before it are
-- who released what and when. A restart and a standby taking over read the last
-- row back. Only adds, so an older fleet reads the ledger as before.
CREATE TABLE ledger.estop_latch (
    id         bigserial   PRIMARY KEY,
    engaged    boolean     NOT NULL,
    -- What engaged it (`LatchCause`), on an engage row.
    cause      jsonb,
    -- Who released it, on a release row.
    actor_sub  text,
    actor_role text,
    at         timestamptz NOT NULL DEFAULT now()
);
