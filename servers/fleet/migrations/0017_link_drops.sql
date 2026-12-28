-- A robot the fleet stopped hearing for longer than the link-drop gap, then
-- heard again (ADR-110 D4): one row per gap, written when the robot is heard
-- again. The fleet makes these itself, from when reports arrive, so a weak spot
-- leaves its mark even though the robot reports nothing from it. Read by the
-- dead-spot map and its REST, never by traffic, assignment or speed. Only adds,
-- so an older fleet reads the ledger as before.
CREATE TABLE ledger.link_drops (
    id                bigserial   PRIMARY KEY,
    robot_id          uuid        NOT NULL,
    -- When the robot was last heard before the gap.
    started_at        timestamptz NOT NULL,
    duration_ms       bigint      NOT NULL,
    -- Where the robot was last heard and where it was heard again, map metres.
    from_x            double precision NOT NULL,
    from_y            double precision NOT NULL,
    to_x              double precision NOT NULL,
    to_y              double precision NOT NULL,
    -- The link sample of the last report before the gap, when it carried one:
    -- wifi, cellular or unknown, the signal and quality in dB(m), the access
    -- point or cell.
    medium            text,
    signal_dbm        integer,
    quality_db        integer,
    attach_id         text
);

CREATE INDEX link_drops_started_at ON ledger.link_drops (started_at);
