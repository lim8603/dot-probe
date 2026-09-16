-- TASK-188 S1 — the background list row says how many solutions pin it.
--
-- A refused delete (409, "a solution pins it") is only actionable if the list
-- already shows the number; the same idiom as `equipment_type_rows.instance_count`
-- (0039 · 0051). A view, not a column: the count is derived from `solutions.map_id`
-- and must never drift from it.
CREATE VIEW maps_rows AS
SELECT m.id,
       m.name,
       m.description,
       m.cad_source_type,
       m.cad_source_filename,
       m.created_by,
       m.organization_id,
       (SELECT count(*) FROM solutions s WHERE s.map_id = m.id) AS solution_count,
       m.created_at,
       m.updated_at,
       m.version
FROM maps m;

COMMENT ON VIEW maps_rows IS
    'TASK-188: `maps` plus `solution_count` (solutions pinning the background). The list, get and the delete refusal read this; writes go to `maps`.';
