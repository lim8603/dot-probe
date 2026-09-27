-- 0088 — the lease length of a fleet pair's holder (ADR-081 D9).
--
-- A standby counts the active's silence on its own lease length, and the
-- active holds on the standby's vote for its own. The two must agree, or the
-- standby may claim while the active still runs; a witness that restarted has
-- only the claimant's word for it. The holder's length is kept here: a lapse is
-- waited for the longer of the two, and another host whose length differs is
-- not given a lapsed holder's lease. NULL until the lease is first taken.

ALTER TABLE fleet_pairs
    ADD COLUMN lease_ttl_ms INTEGER CHECK (lease_ttl_ms > 0);
