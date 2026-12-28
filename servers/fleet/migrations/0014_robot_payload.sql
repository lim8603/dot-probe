-- What the fleet remembers aboard each robot between orders (ADR-035
-- Amendment 2): one row per change, made by an order's ending or by a person,
-- so the last row of a robot is the memory as it stands and the rows before it
-- are who settled what and when. A restart and a standby taking over read the
-- last row back. Only adds, so an older fleet reads the ledger as before.
CREATE TABLE ledger.robot_payload (
    id         bigserial   PRIMARY KEY,
    robot_id   uuid        NOT NULL,
    aboard     boolean     NOT NULL,
    -- The order whose ending made the change; none for a person's settlement.
    -- Not a reference: the order row may be gone with its retention.
    order_id   uuid,
    -- Who settled it, on a person's row.
    actor_sub  text,
    actor_role text,
    at         timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX robot_payload_latest ON ledger.robot_payload (robot_id, id DESC);
