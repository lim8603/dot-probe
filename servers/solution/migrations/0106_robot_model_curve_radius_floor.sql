-- 0106 — the tightest curve a robot model drives (ADR-096).
--
-- A curved link may bend tighter somewhere along it than any robot can follow:
-- a hairpin where the curve nearly stops and turns. The promotion gate refuses
-- a curved link whose tightest radius is below the largest floor among the
-- models assigned to the solution. Every model has a floor: 50 mm unless set.
ALTER TABLE robot_models
    ADD COLUMN curve_radius_floor_mm INTEGER NOT NULL DEFAULT 50
        CHECK (curve_radius_floor_mm > 0);

COMMENT ON COLUMN robot_models.curve_radius_floor_mm IS
    'Tightest radius a curved link may bend to for this model, mm. 50 unless set.';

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
