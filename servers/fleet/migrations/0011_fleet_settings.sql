-- Settings an administrator changes while the fleet runs (the offline threshold,
-- the recording retention). Kept here rather than in a host-local file so the
-- standby of a redundant pair takes over with the same values. One row per key;
-- `value` is the JSON the console speaks for that key.
CREATE TABLE ledger.fleet_settings (
    key        text        PRIMARY KEY,
    value      jsonb       NOT NULL,
    updated_at timestamptz NOT NULL DEFAULT now()
);
