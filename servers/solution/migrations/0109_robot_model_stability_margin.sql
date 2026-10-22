-- 0109 — the share of the theoretical tipping and sliding limits a robot model
-- drives by (ADR-099 Amendment 2).
--
-- One margin covers both: floor bumps, a centre of gravity taken as half a
-- load's height, and the peak a path's tracking adds act on tipping and sliding
-- alike. NULL = the motion kernel's default, so the default number lives in one
-- place.
ALTER TABLE robot_models
    ADD COLUMN stability_margin DOUBLE PRECISION
        CHECK (stability_margin IS NULL OR (stability_margin > 0 AND stability_margin <= 1));

COMMENT ON COLUMN robot_models.stability_margin IS
    'Share of the theoretical tipping and sliding limits to drive by, in (0, 1]. NULL = the motion kernel''s default.';

-- The view lists `m.*`, which Postgres expands when the view is made; a new
-- column reaches it only by making it again.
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
