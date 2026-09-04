-- 0043 — a protocol's reference count sees overlay placements too
-- (ADR-063 결정 5, TASK-174 slice 3).
--
-- 0042 counted manifest pins only. A draft solution references a protocol
-- from its overlay (`equipments[].direct_comm.protocol_id`) long before
-- promotion pins it, and deleting the protocol under that draft would leave
-- the placement dangling — so the delete guard and the master list count
-- both kinds, per solution (a solution that pins *and* places counts once).

CREATE OR REPLACE VIEW protocol_rows AS
SELECT p.id,
       p.name,
       p.organization_id,
       p.is_system,
       p.medium,
       p.template,
       p.direction,
       p.active_low,
       p.version,
       p.body,
       (SELECT count(*) FROM (
            SELECT s.id FROM solutions s
             WHERE s.protocol_pins @> jsonb_build_array(jsonb_build_object('protocol_id', p.id::text))
            UNION
            SELECT o.solution_id FROM overlays o
             WHERE jsonb_typeof(o.data->'equipments') = 'array'
               AND EXISTS (SELECT 1 FROM jsonb_array_elements(o.data->'equipments') e
                            WHERE e->'direct_comm'->>'protocol_id' = p.id::text)
        ) referencing) AS referenced_by_count,
       p.created_at,
       p.updated_at
FROM protocols p;
