-- ADR-072 (#200, TASK-184 S2) — a link has one direction.
--
-- A route link used to carry `direction` (Forward · Backward · Bidirectional).
-- It is retired: a link goes `from` → `to`, and two-way travel is two links,
-- each with its own speed limit and switch. Stored overlays are rewritten here:
--
--   Bidirectional → the link itself + its reverse half, id `{id}~r`
--   Backward      → `from` and `to` swapped, same id
--   Forward       → the key dropped
--
-- `{id}~r` is not arbitrary: `probe_world::REVERSE_LINK_SUFFIX` unfolds frozen
-- world packs (never rewritten, ADR-067) into the same id, so a live override
-- keyed by the old link reaches both halves on either path.
--
-- Safe to run twice: overlays without a `direction` key are left alone.

-- 1. First, while the old shape is still readable: an operational override of
--    a two-way link (ADR-068) is carried to the new reverse half.
INSERT INTO solution_overrides
    (solution_id, kind, object_id, enabled, reason, changed_by, changed_at)
SELECT o.solution_id, o.kind, o.object_id || '~r', o.enabled, o.reason, o.changed_by, o.changed_at
FROM solution_overrides o
JOIN overlays ov ON ov.solution_id = o.solution_id
CROSS JOIN LATERAL jsonb_array_elements(
    CASE WHEN jsonb_typeof(ov.data -> 'links') = 'array' THEN ov.data -> 'links' ELSE '[]'::jsonb END
) AS l(link)
WHERE o.kind = 'link'
  AND l.link ->> 'id' = o.object_id
  AND l.link ->> 'direction' = 'Bidirectional'
ON CONFLICT (solution_id, kind, object_id) DO NOTHING;

-- 2. The links themselves, in their original order (a reverse half right after
--    its link). `version` moves so an editor holding the old document gets a
--    conflict instead of writing the retired shape back.
UPDATE overlays ov
SET data = jsonb_set(ov.data, '{links}', (
        SELECT COALESCE(jsonb_agg(u.link ORDER BY u.ord, u.half), '[]'::jsonb)
        FROM (
            SELECT l.ord, 0 AS half,
                   CASE WHEN l.link ->> 'direction' = 'Backward'
                        THEN (l.link - 'direction')
                             || jsonb_build_object('from', l.link -> 'to', 'to', l.link -> 'from')
                        ELSE l.link - 'direction'
                   END AS link
            FROM jsonb_array_elements(ov.data -> 'links') WITH ORDINALITY AS l(link, ord)
            UNION ALL
            SELECT l.ord, 1 AS half,
                   (l.link - 'direction')
                   || jsonb_build_object('id', (l.link ->> 'id') || '~r',
                                         'from', l.link -> 'to', 'to', l.link -> 'from')
            FROM jsonb_array_elements(ov.data -> 'links') WITH ORDINALITY AS l(link, ord)
            WHERE l.link ->> 'direction' = 'Bidirectional'
        ) u
    )),
    version = ov.version + 1
WHERE jsonb_typeof(ov.data -> 'links') = 'array'
  AND EXISTS (
      SELECT 1 FROM jsonb_array_elements(ov.data -> 'links') AS l(link) WHERE l.link ? 'direction'
  );
