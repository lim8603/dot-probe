-- What the fleet remembers in each slot of the robots that work by slots
-- (ADR-115): one row per change of a slot, made by an order's ending, by the
-- slot's own sensor or by a person, so the last row of a slot is the memory as it
-- stands. A robot of one slot has none; `robot_payload` holds its payload.
--
-- Every change writes a row of `robot_payload` too, in the same transaction: the
-- robot as a whole, laden while any slot is. An older fleet reads that table alone
-- and takes a robot with one slot full for the laden robot it is. What an older
-- fleet writes there it writes with no row here, so the slots' rows before it are
-- known to be overtaken. Only adds, so an older fleet reads the ledger as before.
CREATE TABLE ledger.slot_payload (
    id           bigserial   PRIMARY KEY,
    robot_id     uuid        NOT NULL,
    -- The slot, as the robot's model names it; none for a payload aboard the robot
    -- that nobody can put in a slot.
    slot         text,
    aboard       boolean     NOT NULL,
    -- The payload's type and identifier, where they are known.
    payload_type text,
    payload_id   text,
    -- The order whose ending made the change; none for a person's settlement and for
    -- the slot's own sensor. Not a reference: the order row may be gone with its
    -- retention.
    order_id     uuid,
    -- Who settled it, on a person's row.
    actor_sub    text,
    actor_role   text,
    -- The robot's last row of `robot_payload` as this one was written: the one
    -- written with it, but where a later change was written first.
    summary_id   bigint      NOT NULL,
    at           timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX slot_payload_latest ON ledger.slot_payload (robot_id, slot, id DESC);

-- Whether a row of `robot_payload` was written with one here.
CREATE INDEX slot_payload_summary ON ledger.slot_payload (summary_id);
