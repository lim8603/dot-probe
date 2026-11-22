-- What the fleet decided about a robot that the robot cannot say back after a
-- restart (ADR-051): the fleet's own moves, work held for a robot whose
-- dispatch had no answer, cancels whose answer it awaits, a door left open.
-- One row per robot and kind, replaced as it changes and deleted once it no
-- longer holds; the body is the fleet core's own shape for the kind. Only
-- adds, so an older fleet reads the ledger as before.
CREATE TABLE ledger.fleet_state (
    robot_id   uuid        NOT NULL,
    kind       text        NOT NULL,
    body       jsonb       NOT NULL,
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (robot_id, kind)
);
