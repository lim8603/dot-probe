-- One fleet boot = one row (TASK-193). A row whose `stopped_at` stayed NULL is a
-- run that ended without its shutdown sequence. Times come from this database's
-- clock, one source across hosts.
CREATE TABLE ledger.fleet_runs (
    epoch            uuid        PRIMARY KEY,
    host             text        NOT NULL,
    version          text        NOT NULL,
    started_at       timestamptz NOT NULL DEFAULT now(),
    stopped_at       timestamptz,
    clean            boolean     NOT NULL DEFAULT false,
    serving_solution text,
    stop_state       text,
    world_hash       text
);

CREATE INDEX fleet_runs_started_at_idx ON ledger.fleet_runs (started_at DESC);
