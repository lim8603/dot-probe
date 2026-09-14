-- ADR-066 결정 4 (#200, TASK-185 S1) — a unit's port count follows its type.
--
-- The unit's port *set* is its type's cell set (same keys, the type's order);
-- each port's values stay the unit's. The API now refuses a list with other
-- keys and carries a type's cell change to its units (`follow_type`). Rows
-- written under the old rule are brought in line once, the same way:
--   * a port whose key the type has keeps its values — `level` from the cell;
--   * a cell the unit lacks becomes a port with the cell's initial values;
--   * a port whose key the type lacks is dropped and named in a NOTICE.
-- A layout reference to a dropped port is removed on its next read or save
-- (`apply_unit_ports` · `reconcile_unit_ports`), as for any port a unit loses.
--
-- `ports_mismatch` leaves the read model: the state it reported cannot occur.

DO $$
DECLARE
    r record;
BEGIN
    FOR r IN
        SELECT e.name AS unit, p ->> 'id' AS key
        FROM equipments e
        JOIN equipment_types t ON t.id = e.type_id
        CROSS JOIN LATERAL jsonb_array_elements(e.ports) AS p
        WHERE NOT EXISTS (
            SELECT 1
            FROM jsonb_array_elements(COALESCE(t.ports -> 'cells', '[]'::jsonb)) AS c
            WHERE c ->> 'id' = p ->> 'id')
    LOOP
        RAISE NOTICE 'unit % drops port % — its type has no such cell (ADR-066 결정 4)', r.unit, r.key;
    END LOOP;
END $$;

UPDATE equipments e
SET ports = (
        SELECT COALESCE(jsonb_agg(
                   CASE WHEN own.p IS NOT NULL
                        THEN (own.p - 'level') || lvl.v
                        ELSE jsonb_strip_nulls(jsonb_build_object(
                                 'id', x.c -> 'id', 'label', x.c -> 'label',
                                 'direction', x.c -> 'direction', 'offset', x.c -> 'offset'))
                             || jsonb_build_object('enabled', COALESCE(x.c -> 'enabled', 'true'::jsonb))
                             || lvl.v
                   END
                   ORDER BY x.ord), '[]'::jsonb)
        FROM jsonb_array_elements(COALESCE(t.ports -> 'cells', '[]'::jsonb)) WITH ORDINALITY AS x(c, ord)
        CROSS JOIN LATERAL (
            SELECT CASE WHEN COALESCE((t.ports ->> 'levels')::int, 1) > 1
                        THEN jsonb_build_object('level', x.c -> 'level')
                        ELSE '{}'::jsonb
                   END AS v
        ) AS lvl
        LEFT JOIN LATERAL (
            SELECT q AS p
            FROM jsonb_array_elements(e.ports) AS q
            WHERE q ->> 'id' = x.c ->> 'id'
            LIMIT 1
        ) AS own ON true
    ),
    updated_at = now()
FROM equipment_types t
WHERE t.id = e.type_id
  AND ARRAY(SELECT p ->> 'id' FROM jsonb_array_elements(e.ports) AS p ORDER BY 1)
      IS DISTINCT FROM
      ARRAY(SELECT c ->> 'id' FROM jsonb_array_elements(COALESCE(t.ports -> 'cells', '[]'::jsonb)) AS c ORDER BY 1);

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
       p.placements,
       (jsonb_array_length(p.placements) > 0) AS placed,
       e.created_at,
       e.updated_at,
       e.type_swapped_from
FROM equipments e
JOIN equipment_types t ON t.id = e.type_id
JOIN placed p ON p.id = e.id;
