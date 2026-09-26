-- 0083 — an approved agent knows which server it belongs to (ADR-047 Amendment 2).
--
-- `server.id` names this server to its agents; it is minted once and never
-- edited (not a writable setting). `server.name` is what another server's scan
-- shows for a host enrolled here.
--
-- On the agent's ledger row: `enrolled_at` = when the agent took the
-- enrollment (NULL = not yet: approved before this existed, or unreachable at
-- approval; the next round enrolls it), `solution_host` = the agent runs on
-- this server's own machine and serves time to the rest (ADR-080),
-- `held_by_server` = the server that holds the host instead, when it refused.

INSERT INTO solution_settings (key, value) VALUES
    ('server.id',   to_jsonb(gen_random_uuid()::text)),
    ('server.name', '"Probe Solution"'::jsonb)
ON CONFLICT (key) DO NOTHING;

ALTER TABLE sw_instances
    ADD COLUMN enrolled_at    TIMESTAMPTZ,
    ADD COLUMN solution_host  BOOLEAN      NOT NULL DEFAULT false,
    ADD COLUMN held_by_server VARCHAR(200);
