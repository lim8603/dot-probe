-- 0062 — 규약의 소유자는 설비 개체의 포트 (ADR-063 Amendment 1 결정 8·10·11, #198)
--
-- 결정 5 put one protocol on the equipment **placement**. A site where one
-- machine's inbound and outbound ports run different protocols cannot be
-- written down that way, and there was already a contradiction: `comm_id` moved
-- to the unit's port in Amendment 2 while the medium that decides whether a
-- comm id means anything stayed on the placement, so the equipment master
-- screen could not tell when to raise the field.
--
-- The reference therefore moves next to `comm_id` — into `equipments.ports[]`,
-- as `direct_comm: { protocol_id, timeout_overrides? }`. A placement reads it
-- (결정 9: a protocol is equipment spec, not a decision about where the unit
-- stands), so the overlay keeps no copy.
--
-- 이행 (결정 11): the value a placement carries is copied to **every port** of
-- the unit it references. A port that had none stays empty — absent means
-- "physical only", the rule 결정 5 already used.

-- ── 단계 수를 한 자리에서 센다 ────────────────────────────────────────
--
-- `jsonb_array_length(body->'stages')` was the count until 0061: a two-way
-- protocol keeps only the shared opening there and puts the rest in `branches`,
-- so that expression now reads 2 and would refuse every timeout override past
-- the fork. Counting the opening plus the longest branch keeps the check doing
-- what it is for — catching an index that names no stage at all.
--
-- ⚠ Which branch an index past the opening belongs to is **not** settled here:
-- there is no execution engine yet (the stages are validated, never run), and
-- the answer belongs with the engine. Until then the bound is the generous one.
CREATE OR REPLACE FUNCTION protocol_stage_count(body jsonb) RETURNS int
    LANGUAGE sql IMMUTABLE AS $$
    SELECT coalesce(jsonb_array_length(
               CASE WHEN jsonb_typeof(body->'stages') = 'array' THEN body->'stages' ELSE '[]'::jsonb END
           ), 0)
         + coalesce((
               SELECT max(jsonb_array_length(b->'stages'))
                 FROM jsonb_array_elements(
                          CASE WHEN jsonb_typeof(body->'branches') = 'array'
                               THEN body->'branches' ELSE '[]'::jsonb END) b
               WHERE jsonb_typeof(b->'stages') = 'array'
           ), 0)
$$;

-- ── ① 배치가 든 값을 그 개체의 포트 전부로 ────────────────────────────
--
-- One unit stands in one place per overlay, but it may be placed in several
-- solutions. Should those disagree, the live solution's value wins and a draft
-- only fills in for a unit no live layout placed — the same precedence the
-- protocol reference list shows.
WITH placed AS (
    SELECT DISTINCT ON ((e->>'equipment_id')::uuid)
           (e->>'equipment_id')::uuid AS equipment_id,
           e->'direct_comm'           AS direct_comm
      FROM overlays o
      JOIN solutions s ON s.id = o.solution_id,
           jsonb_array_elements(CASE WHEN jsonb_typeof(o.data->'equipments') = 'array'
                                     THEN o.data->'equipments' ELSE '[]'::jsonb END) e
     WHERE jsonb_typeof(e->'direct_comm') = 'object'
       AND e->>'equipment_id' IS NOT NULL
     ORDER BY (e->>'equipment_id')::uuid, (s.lifecycle = 'live') DESC, s.created_at
)
UPDATE equipments eq
   SET ports = coalesce((
           SELECT jsonb_agg(p || jsonb_build_object('direct_comm', placed.direct_comm) ORDER BY ord)
             FROM jsonb_array_elements(
                      CASE WHEN jsonb_typeof(eq.ports) = 'array' THEN eq.ports ELSE '[]'::jsonb END
                  ) WITH ORDINALITY AS t(p, ord)
       ), eq.ports),
       updated_at = now()
  FROM placed
 WHERE placed.equipment_id = eq.id;

-- ── ② 오버레이는 더는 규약을 들지 않는다 ──────────────────────────────
--
-- A legacy placement (no `equipment_id` — an IR-derived overlay that names a
-- kind string) has no unit and so no port to move the value to. Its reference
-- is dropped: there is nowhere to keep it that the port model can read, and
-- 결정 9 says the editor no longer authors one.
UPDATE overlays o
   SET data = jsonb_set(o.data, '{equipments}', coalesce((
           SELECT jsonb_agg(e - 'direct_comm' ORDER BY ord)
             FROM jsonb_array_elements(o.data->'equipments') WITH ORDINALITY AS t(e, ord)
       ), '[]'::jsonb))
 WHERE jsonb_typeof(o.data->'equipments') = 'array'
   AND EXISTS (
       SELECT 1 FROM jsonb_array_elements(o.data->'equipments') e WHERE e ? 'direct_comm'
   );

-- ── ③ 사용처도 포트를 본다 ────────────────────────────────────────────
--
-- 0044 counted a referencing solution by scanning its overlay placements. A
-- draft now references a protocol **through the units it places**: the port
-- carries the reference and the placement only names the unit. Two hops, and
-- the total still guards the delete and sorts the list.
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
           AND EXISTS (
               SELECT 1
                 FROM jsonb_array_elements(o.data->'equipments') e
                 JOIN equipments eq ON eq.id = (e->>'equipment_id')::uuid
                WHERE jsonb_typeof(eq.ports) = 'array'
                  AND EXISTS (SELECT 1 FROM jsonb_array_elements(eq.ports) port
                               WHERE port->'direct_comm'->>'protocol_id' = p.id::text)
           )
    ) referencing
) refs;
