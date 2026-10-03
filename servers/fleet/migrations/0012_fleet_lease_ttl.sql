-- The lease length its holder guards by, written with every take and renewal.
-- Each run of a pair reads its length from its own settings, so they can differ;
-- a standby waits out the longer of its own and this one. NULL = written by a
-- build that did not record it.
ALTER TABLE ledger.fleet_lease
    ADD COLUMN ttl_ms bigint;
