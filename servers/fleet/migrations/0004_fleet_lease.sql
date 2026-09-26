-- The active lease of a redundant pair (TASK-193 R7): only the fleet holding an
-- unexpired lease drives robots and takes orders. One row. Expiry is judged by this
-- database's clock alone; `generation` counts the holders the lease has passed to.
CREATE TABLE ledger.fleet_lease (
    id          smallint    PRIMARY KEY DEFAULT 1 CHECK (id = 1),
    holder      uuid        NOT NULL,
    host        text        NOT NULL,
    generation  bigint      NOT NULL,
    acquired_at timestamptz NOT NULL DEFAULT now(),
    expires_at  timestamptz NOT NULL
);
