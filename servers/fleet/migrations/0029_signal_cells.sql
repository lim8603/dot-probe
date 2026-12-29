-- How strong the robots' wireless signal is over the floor, and where their
-- reports break off (ADR-110): one row per day, cell and medium, of one
-- layout. The fleet adds to the day's rows every few minutes, past the tick.
-- Read by the signal map, never by traffic, assignment or speed. Only adds, so
-- an older fleet reads the ledger as before.
CREATE TABLE ledger.signal_cells (
    -- The layout the robots drove by: one that replaces it starts its own rows,
    -- so a value from before never shows on the new one.
    layout_hash text        NOT NULL,
    -- The side of a cell, mm, and which cell it is: from its number times the
    -- side on, along each axis of the map.
    cell_mm     integer     NOT NULL,
    -- The UTC day.
    day         date        NOT NULL,
    -- wifi, cellular, or unknown for a robot that did not say.
    medium      text        NOT NULL,
    cx          integer     NOT NULL,
    cy          integer     NOT NULL,
    -- The map the layout is drawn on.
    map_id      text        NOT NULL,
    -- Samples by signal, 24 steps of 5 dB from -140 dBm up, and by quality, 16
    -- steps of 5 dB from -20 dB up. What lies outside counts in the end step.
    signal      integer[]   NOT NULL,
    quality     integer[]   NOT NULL,
    -- Samples taken, about one for each second a robot was heard from the cell,
    -- also those that named no signal.
    samples     integer     NOT NULL,
    -- Link drops that began in the cell, and how long they lasted together.
    drops       integer     NOT NULL,
    drop_ms     bigint      NOT NULL,
    first_at    timestamptz NOT NULL,
    last_at     timestamptz NOT NULL,
    -- The write that added to the row last: the same one sent again, its answer
    -- having been lost, adds nothing.
    last_batch  uuid        NOT NULL,
    PRIMARY KEY (layout_hash, cell_mm, day, medium, cx, cy)
);

-- By age, for the retention sweep.
CREATE INDEX signal_cells_day ON ledger.signal_cells (day);

-- The layout the robot drove by when it was last heard; none for a drop from
-- before this column, or of a fleet with no layout.
ALTER TABLE ledger.link_drops ADD COLUMN layout_hash text;

-- Whether the robot had started anew when it was heard again: it was off, which
-- says nothing about the wireless.
ALTER TABLE ledger.link_drops ADD COLUMN rebooted boolean NOT NULL DEFAULT false;
