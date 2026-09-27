-- 0089 — each host's ledger database in a fleet pair, and the role its agent took
-- (ADR-081 D9).
--
-- A pair that keeps a database per host tells each host's agent where its own
-- database and the other host's are, and how to stop, start, rewind and copy
-- its own. The agent keeps that role and turns an old primary into a standby of
-- the new one without this server. `db_a` / `db_b` hold
-- `{"url": ..., "control": {...}}` (NULL = not set); `*_taken` is the last
-- role the agent accepted (NULL = none), and `*_error` why the current one has
-- not been taken.

ALTER TABLE fleet_pairs
    ADD COLUMN db_a       JSONB,
    ADD COLUMN db_b       JSONB,
    ADD COLUMN db_a_taken JSONB,
    ADD COLUMN db_b_taken JSONB,
    ADD COLUMN db_a_error TEXT,
    ADD COLUMN db_b_error TEXT;
