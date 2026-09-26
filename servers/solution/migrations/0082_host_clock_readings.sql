-- 0082 — how far each agent host's clock is from this server's (TASK-194 T1).
--
-- Solution reads every approved agent's clock over the control surface and
-- keeps the latest reading per host. The reference is this server's clock,
-- which follows the site NTP when there is one. `offset_ms` > 0 means the host
-- is ahead. A host that stops answering keeps its last row; `measured_at`
-- says how old it is.
--
-- The tolerance is a server setting (`clock.warn_ms` · `clock.error_ms`),
-- seeded at 1 s and 5 s.

CREATE TABLE host_clock_readings (
    instance_id UUID             PRIMARY KEY REFERENCES sw_instances(id) ON DELETE CASCADE,
    offset_ms   DOUBLE PRECISION NOT NULL,
    rtt_ms      DOUBLE PRECISION NOT NULL,
    level       VARCHAR(8)       NOT NULL CHECK (level IN ('ok', 'warn', 'error')),
    level_since TIMESTAMPTZ      NOT NULL DEFAULT now(),
    measured_at TIMESTAMPTZ      NOT NULL DEFAULT now()
);

INSERT INTO solution_settings (key, value) VALUES
    ('clock.warn_ms',  '1000'::jsonb),
    ('clock.error_ms', '5000'::jsonb)
ON CONFLICT (key) DO NOTHING;
