-- 0055 — ports are owned by the equipment instance (ADR-066 Amendment 2,
-- TASK-178 S0 ①).
--
-- Before: the type's `ports` cell array was the declaration and a placement
-- was going to unroll it. After: the **unit** carries its own port list —
-- seeded from the type's array when the unit is registered, then edited per
-- unit (alias, RF comm id, enabled, add / remove). A layout placement refers
-- to these ports (`equipment_port_id` in the overlay) and adds only the
-- placement's share: contact node, direction, pose. Comm ids and breakage are
-- facts of the physical unit, so they follow it into every solution it is
-- placed in. The type's array stays the default for new units; changing it
-- never touches a unit that already exists.
--
-- Backfill: every existing unit gets its type's cells as ports, one per cell
-- (id · label · level when the array is stacked · enabled).

ALTER TABLE equipments ADD COLUMN ports JSONB NOT NULL DEFAULT '[]'::jsonb;

UPDATE equipments e
SET ports = COALESCE(
    (SELECT jsonb_agg(
                jsonb_strip_nulls(jsonb_build_object(
                    'id',      c.cell->>'id',
                    'label',   c.cell->'label',
                    'level',   CASE WHEN (t.ports->>'levels')::int > 1 THEN c.cell->'level' END,
                    'enabled', COALESCE((c.cell->>'enabled')::boolean, true)))
                ORDER BY c.ord)
     FROM equipment_types t
     CROSS JOIN LATERAL jsonb_array_elements(COALESCE(t.ports->'cells', '[]'::jsonb))
          WITH ORDINALITY AS c(cell, ord)
     WHERE t.id = e.type_id),
    '[]'::jsonb);

COMMENT ON COLUMN equipments.ports IS
    'The unit''s own ports (ADR-066 Amendment 2): [{ id, label?, level?, comm_id?, enabled }]. '
    'Seeded from the type''s cell array at registration; the unit is the source of truth '
    'afterwards. Layout placements reference these by id and add contact node · direction · pose.';

-- The read model carries the list and whether it still matches the type's
-- array in size — the master screen shows a warning band when it does not
-- (the unit list is authoritative; the band only says so).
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
       e.ports,
       (jsonb_array_length(e.ports)
        <> jsonb_array_length(COALESCE(t.ports->'cells', '[]'::jsonb))) AS ports_mismatch,
       p.placements,
       (jsonb_array_length(p.placements) > 0) AS placed,
       e.created_at,
       e.updated_at
FROM equipments e
JOIN equipment_types t ON t.id = e.type_id
JOIN placed p ON p.id = e.id;
