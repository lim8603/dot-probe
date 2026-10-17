-- 0105 — a robot model's path deviation limits (TASK-222 S8 · ADR-075
-- `deviation_limits_set` · ADR-088 D1).
--
-- The robot watches every leg it drives and stops with PATH_DEVIATION when it
-- is farther from the line than `path_deviation_mm`, or its heading is off by
-- more than `heading_deviation_deg`. The model is where the limits live; the
-- fleet hands them to each robot of the model. NULL = not entered, which the
-- promotion gate refuses for a model that drives.
ALTER TABLE robot_models
    ADD COLUMN path_deviation_mm INTEGER
        CHECK (path_deviation_mm IS NULL OR path_deviation_mm > 0),
    ADD COLUMN heading_deviation_deg INTEGER
        CHECK (heading_deviation_deg IS NULL OR heading_deviation_deg BETWEEN 1 AND 180);

COMMENT ON COLUMN robot_models.path_deviation_mm IS
    'Farthest a driving robot may be from its leg''s line, mm (TASK-222 S8). NULL = not entered.';
COMMENT ON COLUMN robot_models.heading_deviation_deg IS
    'Largest heading error on a leg that holds a heading, degrees (TASK-222 S8). NULL = not entered.';

-- `robot_model_rows` (0070) expands `m.*` at creation, so the new columns only
-- reach readers through a recreated view.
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
