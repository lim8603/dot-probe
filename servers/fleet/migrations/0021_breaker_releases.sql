-- A person released a robot's tripped circuit breaker: one row per release,
-- who did it, when, and the failures in a row the robot had. The robot is
-- offered work again on that person's word; the row is the record of it. Only
-- adds, so an older fleet reads the ledger as before.
CREATE TABLE ledger.breaker_releases (
    id         bigserial   PRIMARY KEY,
    robot_id   uuid        NOT NULL,
    failures   bigint      NOT NULL,
    actor_sub  text        NOT NULL,
    actor_role text        NOT NULL,
    at         timestamptz NOT NULL DEFAULT now()
);
