-- TASK-188 S2 — the list row says why a delete would be refused, before the click.
--
-- `equipment_type_rows.instance_count` (0039 · 0051) and `maps_rows.solution_count`
-- (0069) are the precedent: a derived count in a view, never a column that could drift.
-- Robot models carry two — instances, and solutions whose roster (`robot_assignments`,
-- JSON, no FK) names the model. Payload types carry one.
CREATE VIEW robot_model_rows AS
SELECT m.*,
       (SELECT count(*) FROM robot_instances r WHERE r.model_id = m.id) AS instance_count,
       (SELECT count(DISTINCT s.id)
          FROM solutions s, jsonb_array_elements(s.robot_assignments) a
         WHERE a ->> 'model_id' = m.id::text)                              AS solution_count
FROM robot_models m;

COMMENT ON VIEW robot_model_rows IS
    'TASK-188: `robot_models` plus `instance_count` and `solution_count` (rosters naming the model). List, get and the delete refusal read this; writes go to `robot_models`.';

CREATE VIEW payload_rows AS
SELECT p.*,
       (SELECT count(*) FROM payload_instances i WHERE i.payload_id = p.id) AS instance_count
FROM payloads p;

COMMENT ON VIEW payload_rows IS
    'TASK-188: `payloads` plus `instance_count`. List, get and the delete refusal read this; writes go to `payloads`.';
