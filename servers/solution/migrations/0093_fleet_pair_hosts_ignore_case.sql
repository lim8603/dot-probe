-- 0093 — a pair's two hosts differ in more than case (ADR-082).
--
-- Host names compare without case everywhere else (the console, the handover,
-- the witness), so `HOST-A` and `host-a` are one PC; the check 0087 made
-- compared them exactly and let a pair put its main and backup on one machine.
--
-- NOT VALID: a pair saved that way before stays readable, so the server still
-- starts; any write to it is checked, and the save that made it is refused now.

ALTER TABLE fleet_pairs DROP CONSTRAINT fleet_pairs_check;
ALTER TABLE fleet_pairs
    ADD CONSTRAINT fleet_pairs_two_hosts CHECK (lower(main_host) <> lower(backup_host)) NOT VALID;
