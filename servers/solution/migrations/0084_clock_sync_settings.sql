-- 0084 — how this server keeps its hosts' clocks (ADR-080 · TASK-194 T3a).
--
-- `clock.source`: `ntp` = the server's host follows `clock.ntp_servers` (the
-- site NTP); `self` = its own clock is the reference. Either way the server's
-- host serves NTP to the hosts it keeps, and those follow it.
--
-- `sw_instances.clock_management` on an agent's row: `solution` = the agent
-- points the OS time service at the server's host; `site_it` = the site's IT
-- keeps this clock (a domain-joined machine whose group policy owns the time
-- settings), so the server only measures it.

INSERT INTO solution_settings (key, value) VALUES
    ('clock.source',      '"self"'::jsonb),
    ('clock.ntp_servers', '[]'::jsonb)
ON CONFLICT (key) DO NOTHING;

ALTER TABLE sw_instances
    ADD COLUMN clock_management VARCHAR(12) NOT NULL DEFAULT 'solution'
        CHECK (clock_management IN ('solution', 'site_it'));
