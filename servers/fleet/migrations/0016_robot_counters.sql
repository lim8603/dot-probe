-- The fleet's copy of each robot's lifetime counters (ADR-091): the newest row
-- of the robot's report chain, as it came. The robot keeps the whole chain and
-- the Solution checks it; this copy only answers what the robot last reported,
-- and survives a restart and a standby taking over. Never pruned: it is one row
-- a robot, not a history. Only adds, so an older fleet reads the ledger as
-- before.
CREATE TABLE ledger.robot_counters (
    robot_id    uuid        PRIMARY KEY,
    -- The row's number in the robot's chain.
    seq         bigint      NOT NULL,
    -- What the row records: report, part_replaced, baseline, or kind_<n> for
    -- one a newer robot sent.
    kind        text        NOT NULL,
    -- The robot's encoding of the counters, kept byte for byte so `hash`, its
    -- SHA-256, still checks.
    body        bytea       NOT NULL,
    hash        bytea       NOT NULL,
    received_at timestamptz NOT NULL DEFAULT now()
);
