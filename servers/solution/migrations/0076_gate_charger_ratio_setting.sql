-- 0076 — the promotion gate's charger ratio is a server-wide setting
-- (TASK-165 S1 · ADR-075 `chargers_enough`).
--
-- Master #209 field rule: about 70% of the robots stay at work, so the chargers
-- must take the other ~30% at once — chargers >= ceil(ratio × assigned robots).
-- The check is advisory; a site with a different duty cycle changes the ratio
-- here (`PUT /settings/gate.charger_ratio`), not the check.
INSERT INTO solution_settings (key, value) VALUES ('gate.charger_ratio', '0.3'::jsonb)
ON CONFLICT (key) DO NOTHING;
