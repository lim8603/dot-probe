-- 0086 — the token an enrolled agent handed this server (ADR-047 Amendment 2).
-- The server's id is no proof of ownership, as every scan
-- shows it; the agent judges commands, a later enrollment and letting go by
-- this token, and keeps only its hash. On the agent's ledger row; NULL = none
-- held (not enrolled, or the host went to another server).
ALTER TABLE sw_instances ADD COLUMN agent_owner_token text;
