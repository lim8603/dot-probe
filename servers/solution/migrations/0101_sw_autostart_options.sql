-- 0101 — how the host agent starts a managed program on its own (ADR-048 Amendment 8).
--
-- Two layers. The package-wide value lives on the family (`sw_packages`): set once, it reaches
-- every host that runs the family. An install (`sw_instances`) may override it column by
-- column; NULL means "follow the package". The value the agent gets is the install's where set,
-- the package's otherwise, and the package's defaults are all off: nothing recorded starts
-- nothing. Clearing an override goes back to the package value.
--
-- Bounds: the delay is at most an hour and the order at most 9999 — wide enough for any site,
-- narrow enough that a typo does not park a program for days.

ALTER TABLE sw_packages
    ADD COLUMN autostart_enabled             BOOLEAN NOT NULL DEFAULT false,
    ADD COLUMN autostart_delay_secs          INTEGER NOT NULL DEFAULT 0
        CHECK (autostart_delay_secs BETWEEN 0 AND 3600),
    ADD COLUMN autostart_order               INTEGER NOT NULL DEFAULT 0
        CHECK (autostart_order BETWEEN 0 AND 9999),
    ADD COLUMN autostart_after_agent_restart BOOLEAN NOT NULL DEFAULT false;

ALTER TABLE sw_instances
    ADD COLUMN autostart_enabled             BOOLEAN,
    ADD COLUMN autostart_delay_secs          INTEGER
        CHECK (autostart_delay_secs BETWEEN 0 AND 3600),
    ADD COLUMN autostart_order               INTEGER
        CHECK (autostart_order BETWEEN 0 AND 9999),
    ADD COLUMN autostart_after_agent_restart BOOLEAN;
