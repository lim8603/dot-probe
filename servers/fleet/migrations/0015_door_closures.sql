-- A person saw a door a robot left open closed on site (ADR-102): one row per
-- confirmation, who said so and when. The door's alarm clears with it; the row
-- is the record of who cleared it. Only adds, so an older fleet reads the
-- ledger as before.
CREATE TABLE ledger.door_closures (
    id         bigserial   PRIMARY KEY,
    -- The door's placement id.
    door_id    text        NOT NULL,
    actor_sub  text        NOT NULL,
    actor_role text        NOT NULL,
    at         timestamptz NOT NULL DEFAULT now()
);
