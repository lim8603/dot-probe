-- 0077 — a robot model's minimum turning radius (TASK-165 S2 · ADR-075
-- `turning_radius_fits`).
--
-- Meaningful for steering drives only: differential / mecanum / omni robots
-- turn in place. The gate reads it to ask whether a bend's adjoining links are
-- long enough for the turn (R × tan(θ/2) on each side). NULL = not entered,
-- which the gate records as `skipped`, never as "fits".
ALTER TABLE robot_models
    ADD COLUMN turning_radius_mm INTEGER
        CHECK (turning_radius_mm IS NULL OR turning_radius_mm > 0);

COMMENT ON COLUMN robot_models.turning_radius_mm IS
    'Minimum turning radius, mm — steering drives only (TASK-165 S2). NULL = not entered.';

-- `robot_model_rows` (0070) expands `m.*` at creation, so the new column only
-- reaches readers through a recreated view.
DROP VIEW robot_model_rows;
CREATE VIEW robot_model_rows AS
SELECT m.*,
       (SELECT count(*) FROM robot_instances r WHERE r.model_id = m.id) AS instance_count,
       (SELECT count(DISTINCT s.id)
          FROM solutions s, jsonb_array_elements(s.robot_assignments) a
         WHERE a ->> 'model_id' = m.id::text)                              AS solution_count
FROM robot_models m;

COMMENT ON VIEW robot_model_rows IS
    'TASK-188: `robot_models` plus `instance_count` and `solution_count` (rosters naming the model). List, get and the delete refusal read this; writes go to `robot_models`.';
