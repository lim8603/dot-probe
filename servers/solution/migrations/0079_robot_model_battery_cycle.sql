-- 0079 — a robot model's battery cycle in two field numbers (TASK-165 S4 ·
-- ADR-075 `battery_swap_enough`).
--
-- Not capacity and draw: the site knows how long a full battery lasts and how
-- long an empty one takes to fill, and the spare-battery estimate needs only
-- their ratio. NULL = not entered, which the gate records as `skipped`.
ALTER TABLE robot_models
    ADD COLUMN runtime_min INTEGER
        CHECK (runtime_min IS NULL OR runtime_min > 0),
    ADD COLUMN charge_time_min INTEGER
        CHECK (charge_time_min IS NULL OR charge_time_min > 0);

COMMENT ON COLUMN robot_models.runtime_min IS
    'Working time on a full battery, minutes (TASK-165 S4). NULL = not entered.';
COMMENT ON COLUMN robot_models.charge_time_min IS
    'Time to fill an empty battery, minutes (TASK-165 S4). NULL = not entered.';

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
