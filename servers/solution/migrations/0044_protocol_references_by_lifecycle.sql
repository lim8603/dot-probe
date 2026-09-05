-- 0044 — a protocol's references, split by the referencing solution's
-- lifecycle (TASK-174 follow-up ⓐ, design reply 2026-09-05 §C).
--
-- 0043 counted referencing solutions as one number. The master detail needs
-- to say *who* holds the head: a **draft** references from its overlay and
-- will pin at promotion, while a **live or retired** solution holds a pin
-- (a retired one keeps its pins for rollback, ADR-063 결정 6). The total stays
-- as `referenced_by_count` — the sort key and the delete guard.

DROP VIEW protocol_rows;

CREATE VIEW protocol_rows AS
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
       refs.total AS referenced_by_count,
       refs.live  AS referenced_by_live,
       refs.draft AS referenced_by_draft,
       p.created_at,
       p.updated_at
FROM protocols p
CROSS JOIN LATERAL (
    SELECT count(*)                                     AS total,
           count(*) FILTER (WHERE lifecycle <> 'draft') AS live,
           count(*) FILTER (WHERE lifecycle = 'draft')  AS draft
    FROM (
        SELECT s.id, s.lifecycle FROM solutions s
         WHERE s.protocol_pins @> jsonb_build_array(jsonb_build_object('protocol_id', p.id::text))
        UNION
        SELECT s.id, s.lifecycle
          FROM overlays o
          JOIN solutions s ON s.id = o.solution_id
         WHERE jsonb_typeof(o.data->'equipments') = 'array'
           AND EXISTS (SELECT 1 FROM jsonb_array_elements(o.data->'equipments') e
                        WHERE e->'direct_comm'->>'protocol_id' = p.id::text)
    ) referencing
) refs;
