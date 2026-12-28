-- A run notes that it is alive every few seconds, so a run that ended without its
-- shutdown sequence still tells how long it lived. Times come from this database's clock.
ALTER TABLE ledger.fleet_runs ADD COLUMN last_seen_at timestamptz;
