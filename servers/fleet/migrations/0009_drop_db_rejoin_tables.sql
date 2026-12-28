-- The witness at Solution now judges an old primary and records what came of it
-- (ADR-083): the timelines the lease promoted and the rejoins the host agents
-- wrote are no longer kept in the ledger.
--
-- Older fleets that still read `ledger.db_rejoins` for alarms raise nothing, and
-- none writes to these tables any more: `ledger.compat` stays as it is.
DROP TABLE IF EXISTS ledger.db_promotions;
DROP TABLE IF EXISTS ledger.db_rejoins;
