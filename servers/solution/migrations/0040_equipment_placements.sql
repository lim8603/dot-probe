-- 0040 — where is this equipment placed? (ADR-062 ③, TASK-173 S2)
--
-- A placement is an overlay entry that points at an instance
-- (`equipments[].equipment_id`). The instance row now carries its placements
-- so the master list can show 「설치 위치 / 미배치」 and the layout editor's
-- picker can tell "unplaced" from "placed in another solution" from one read.
-- Live and draft alike: the picker warns on any placement, the master column
-- shows the lifecycle. Deleting a placed instance is refused (handler).

CREATE INDEX idx_overlays_data_gin ON overlays USING GIN (data jsonb_path_ops);

DROP VIEW equipment_rows;
CREATE VIEW equipment_rows AS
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
           '[]'::jsonb)      AS placements,
       e.created_at,
       e.updated_at
FROM equipments e
JOIN equipment_types t ON t.id = e.type_id;
