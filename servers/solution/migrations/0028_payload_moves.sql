-- Where each payload instance is and how often it was used follow from the lines
-- the fleets tell of payloads whose identity is known (ADR-115).

-- The place in the terms a fleet knows places by, with the solution whose site
-- the id belongs to. It is as of `last_tracked_at`, and an older line does not
-- change it.
ALTER TABLE public.payload_instances
    ADD COLUMN place_kind text NOT NULL DEFAULT 'unknown'
        CONSTRAINT payload_instances_place_kind_check
        CHECK (place_kind IN ('port', 'node', 'robot', 'unknown')),
    ADD COLUMN place_id text,
    ADD COLUMN place_solution_id uuid,
    ADD COLUMN max_usage_reached boolean NOT NULL
        GENERATED ALWAYS AS (max_usage IS NOT NULL AND usage_count >= max_usage) STORED;

COMMENT ON COLUMN public.payload_instances.place_kind IS 'port, node, robot or unknown: what place_id names.';
COMMENT ON COLUMN public.payload_instances.place_id IS 'Id of the port, node or robot instance. For unknown: the words a person gave for a place the site does not have, if any.';
COMMENT ON COLUMN public.payload_instances.last_known_zone_id IS 'A zone recorded before places were kept as place_kind and place_id. Read only: nothing writes it.';

-- Every line taken in, once. A fleet may tell a line again after a restart, and
-- its id is what says that it was acted on. The rows stay: they are also the
-- history of each payload.
CREATE TABLE public.payload_moves (
    -- The line's id, made by the fleet.
    id                  uuid        PRIMARY KEY,
    -- The identifier read or entered: the serial number of an instance, if one
    -- is registered under it.
    serial_number       text        NOT NULL,
    payload_type        text,
    kind                text        NOT NULL,
    place_kind          text        NOT NULL,
    place_id            text,
    solution_id         uuid        NOT NULL,
    robot_id            uuid,
    order_id            uuid,
    -- When the fleet learned it, by the fleet's clock.
    at                  timestamptz NOT NULL,
    counts              boolean     NOT NULL,
    -- The instance the line was recorded on. NULL = none was registered.
    payload_instance_id uuid,
    taken_at            timestamptz NOT NULL DEFAULT now()
);

-- One payload's history, newest first.
CREATE INDEX payload_moves_serial ON public.payload_moves (serial_number, at DESC);
