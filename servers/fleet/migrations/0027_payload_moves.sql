-- Where payloads whose identity is known came to be, one row per line of the
-- fleet's work, until the Solution has taken it for its record of payload
-- instances (ADR-115). A row is written in the transaction that writes the work
-- it tells of. The Solution takes a row by naming it in its next read, and the
-- fleet deletes it then.
CREATE TABLE ledger.payload_moves (
    -- Made from the step the row tells of, so the same line told again after a
    -- restart is the same row.
    id           uuid        PRIMARY KEY,
    -- The payload's identifier, as it was read or as a person entered it.
    payload_id   text        NOT NULL,
    -- The payload type the order names.
    payload_type text,
    -- loaded, put_down, settled or missing.
    kind         text        NOT NULL,
    -- port, node, robot or unknown.
    place_kind   text        NOT NULL,
    -- The place's id; for an unknown one, a person's words for it if they gave any.
    place_id     text,
    robot_id     uuid,
    order_id     uuid        NOT NULL,
    -- The solution the fleet served, where it served one.
    solution_id  text,
    -- When the fleet learned it, by the host's wall clock.
    at           timestamptz NOT NULL,
    -- Whether it is a use of the payload.
    counts       boolean     NOT NULL,
    recorded_at  timestamptz NOT NULL DEFAULT now(),
    -- The order the rows were written in, as a number that only grows.
    arrival      bigint      GENERATED ALWAYS AS IDENTITY
);

-- Oldest first, for the listing.
CREATE INDEX payload_moves_arrival ON ledger.payload_moves (arrival);

-- By age, for the retention sweep.
CREATE INDEX payload_moves_recorded ON ledger.payload_moves (recorded_at);
