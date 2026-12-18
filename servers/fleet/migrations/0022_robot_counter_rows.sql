-- Every counters row a robot reported that the Solution has not taken yet
-- (ADR-091). The robot keeps the whole chain; these rows are the fleet's copy
-- of what the Solution has not read, so a robot's PC replaced before the next
-- read does not take its newest rows with it. The Solution takes a row by
-- naming it in its next read, and the fleet deletes it then.
CREATE TABLE ledger.robot_counter_rows (
    robot_id    uuid        NOT NULL,
    -- The row's number in the robot's chain.
    seq         bigint      NOT NULL,
    -- What the row records: report, part_replaced, baseline, or kind_<n> for
    -- one a newer robot sent.
    kind        text        NOT NULL,
    -- The robot's encoding of the counters, kept byte for byte so `hash`, its
    -- SHA-256, still checks.
    body        bytea       NOT NULL,
    hash        bytea       NOT NULL,
    received_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (robot_id, seq, hash)
);

-- A robot's rows in the order they were received.
CREATE INDEX robot_counter_rows_received
    ON ledger.robot_counter_rows (robot_id, received_at, seq);

-- The newest row each robot had becomes its first untaken row.
INSERT INTO ledger.robot_counter_rows (robot_id, seq, kind, body, hash, received_at)
SELECT robot_id, seq, kind, body, hash, received_at FROM ledger.robot_counters;

DROP TABLE ledger.robot_counters;
