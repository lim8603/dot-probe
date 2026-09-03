-- 0041 — `placed` on the instance row (ADR-062, TASK-173 S3).
--
-- The master list filters 「전체 | 미배치」. The list contract only takes exact
-- column filters, so the placement array from 0040 gets a boolean shadow the
-- filter can bind to: `filter[placed]=false` = units no drawing points at.

DROP VIEW equipment_rows;
CREATE VIEW equipment_rows AS
WITH placed AS (
    SELECT e.id,
           COALESCE(
               (SELECT jsonb_agg(jsonb_build_object(
                           'solution_id',   s.id,
                           'solution_name', s.name,
                           'map_id',        s.map_id,
                           'lifecycle',     s.lifecycle)
                       ORDER BY s.lifecycle, s.name)
                FROM overlays o
                JOIN solutions s ON s.id = o.solution_id
                WHERE o.data->'equipments' @> jsonb_build_array(jsonb_build_object('equipment_id', e.id::text))),
               '[]'::jsonb) AS placements
    FROM equipments e
)
SELECT e.id,
       e.name,
       e.type_id,
       t.name            AS type_name,
       t.kind            AS equipment_type,
       t.manufacturer_id,
       t.is_system       AS type_is_system,
       e.properties,
       e.capabilities,
       e.organization_id,
       p.placements,
       (jsonb_array_length(p.placements) > 0) AS placed,
       e.created_at,
       e.updated_at
FROM equipments e
JOIN equipment_types t ON t.id = e.type_id
JOIN placed p ON p.id = e.id;
