-- 0063 — 포트의 방향은 개체가 든다 (ADR-066 Amendment 4 결정 20·22, #198)
--
-- Amendment 2 gave the placement three things: contact node, direction, and
-- position. The seventh master directive takes two of them back — what a port
-- **is** belongs to the machine, and a drawing only says where it stands and
-- what it is wired to.
--
-- Direction is the load-bearing half: it is the **same axis as the protocol's
-- direction**, and the protocol moved to the unit's port in 0062. A layout that
-- could still set direction would let a port point at a two-way protocol while
-- standing as inbound.
--
-- Offsets need no migration — they were drawn in the 2nd and 3rd design rounds
-- and never implemented, so there is nothing anywhere to lift.

-- ── ① 배치가 든 방향을 그 포트의 개체 행으로 ──────────────────────────
--
-- The same unit may be placed in several solutions. Should they disagree, the
-- most recently saved overlay wins; the rest are counted in a notice rather
-- than merged, because a screen cannot draw two directions for one port.
DO $migration$
DECLARE
    forked int;
BEGIN
    CREATE TEMP TABLE placed_direction ON COMMIT DROP AS
    WITH placement AS (
        SELECT (e->>'equipment_id')::uuid AS equipment_id,
               p->>'equipment_port_id'    AS port_key,
               p->>'direction'            AS direction,
               o.updated_at
          FROM overlays o
          CROSS JOIN LATERAL jsonb_array_elements(
                   CASE WHEN jsonb_typeof(o.data->'ports') = 'array'
                        THEN o.data->'ports' ELSE '[]'::jsonb END) p
          JOIN LATERAL jsonb_array_elements(
                   CASE WHEN jsonb_typeof(o.data->'equipments') = 'array'
                        THEN o.data->'equipments' ELSE '[]'::jsonb END) e
            ON e->>'id' = p->>'equip_id'
         WHERE p->>'equipment_port_id' IS NOT NULL
           AND p->>'direction' IS NOT NULL
           AND e->>'equipment_id' IS NOT NULL
    )
    SELECT DISTINCT ON (equipment_id, port_key)
           equipment_id, port_key, direction
      FROM placement
     ORDER BY equipment_id, port_key, updated_at DESC;

    SELECT count(*) INTO forked
      FROM (
          SELECT 1
            FROM overlays o
            CROSS JOIN LATERAL jsonb_array_elements(
                     CASE WHEN jsonb_typeof(o.data->'ports') = 'array'
                          THEN o.data->'ports' ELSE '[]'::jsonb END) p
            JOIN LATERAL jsonb_array_elements(
                     CASE WHEN jsonb_typeof(o.data->'equipments') = 'array'
                          THEN o.data->'equipments' ELSE '[]'::jsonb END) e
              ON e->>'id' = p->>'equip_id'
            JOIN placed_direction d
              ON d.equipment_id = (e->>'equipment_id')::uuid
             AND d.port_key = p->>'equipment_port_id'
           WHERE p->>'direction' IS NOT NULL
             AND p->>'direction' <> d.direction
      ) disagreeing;

    IF forked > 0 THEN
        RAISE NOTICE '0063: % placement(s) carried a direction that lost to a more recent overlay', forked;
    END IF;

    UPDATE equipments eq
       SET ports = coalesce((
               SELECT jsonb_agg(
                          CASE WHEN dirs.map ? (p->>'id')
                               THEN p || jsonb_build_object('direction', dirs.map->>(p->>'id'))
                               ELSE p END
                          ORDER BY ord)
                 FROM jsonb_array_elements(
                          CASE WHEN jsonb_typeof(eq.ports) = 'array'
                               THEN eq.ports ELSE '[]'::jsonb END
                      ) WITH ORDINALITY AS t(p, ord)
           ), eq.ports),
           updated_at = now()
      FROM (
          SELECT equipment_id, jsonb_object_agg(port_key, direction) AS map
            FROM placed_direction GROUP BY equipment_id
      ) dirs
     WHERE dirs.equipment_id = eq.id;
END
$migration$;

-- ── ② 배치는 더는 방향을 들지 않는다 ──────────────────────────────────
--
-- Only on a port that references a unit's port: a physical-only port owns its
-- own fields, and no unit value would ever fill in for it.
UPDATE overlays o
   SET data = jsonb_set(o.data, '{ports}', coalesce((
           SELECT jsonb_agg(
                      CASE WHEN p ? 'equipment_port_id' THEN p - 'direction' ELSE p END
                      ORDER BY ord)
             FROM jsonb_array_elements(o.data->'ports') WITH ORDINALITY AS t(p, ord)
       ), '[]'::jsonb))
 WHERE jsonb_typeof(o.data->'ports') = 'array'
   AND EXISTS (
       SELECT 1 FROM jsonb_array_elements(o.data->'ports') p
        WHERE p ? 'equipment_port_id' AND p ? 'direction'
   );
