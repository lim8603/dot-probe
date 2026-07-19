-- 0021: robot_instances.seed_pose — persisted initial pose (#090 carry-over,
-- TASK-154 ②). NULL = 미지정 (관제에서 초기 위치 지정 필요). Shape: JSON object
-- {"x": <m>, "y": <m>, "theta": <rad>} — validated server-side on write; the
-- consumer is the fleet monitoring map (ui_spec §11.3).
ALTER TABLE robot_instances
    ADD COLUMN seed_pose JSONB;
