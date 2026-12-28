-- A standby judges a lapse by its own monotonic clock, not this database's: it
-- takes the lease only once `renewals` has stood still for a whole lease length,
-- and only if it still reads what the standby watched. `expires_at` is kept for
-- people to read. `released` = its holder let it go and it passes at once.
ALTER TABLE ledger.fleet_lease
    ADD COLUMN renewals bigint  NOT NULL DEFAULT 0,
    ADD COLUMN released boolean NOT NULL DEFAULT false;
