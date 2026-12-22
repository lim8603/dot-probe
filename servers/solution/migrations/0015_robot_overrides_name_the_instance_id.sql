-- A robot's override names it by its instance id (`robot_instances.id`), not by
-- its serial, which can be corrected.
--
-- A row keyed by serial moves to the id. Where the solution also holds a row
-- under that id, the two become one and "off" is what stays. A row naming no
-- robot, by serial or by id, turns nothing off and is removed.
--
-- The fleet of each solution concerned is sent its layer again: one that holds
-- the rows under serials reads a robot switched off as in service.
INSERT INTO public.solution_override_delivery (solution_id, generation)
SELECT DISTINCT solution_id, 1
  FROM public.solution_overrides
 WHERE kind = 'robot'
ON CONFLICT (solution_id) DO UPDATE
   SET generation = solution_override_delivery.generation + 1;

WITH taken AS (
    DELETE FROM public.solution_overrides
     WHERE kind = 'robot'
 RETURNING solution_id, object_id, enabled, reason, changed_by, changed_at
)
INSERT INTO public.solution_overrides
    (solution_id, kind, object_id, enabled, reason, changed_by, changed_at)
SELECT DISTINCT ON (t.solution_id, r.id)
       t.solution_id, 'robot', r.id::text, t.enabled, t.reason, t.changed_by, t.changed_at
  FROM taken t
 CROSS JOIN LATERAL (
       SELECT ri.id
         FROM public.robot_instances ri
        WHERE ri.serial_number = t.object_id OR ri.id::text = lower(t.object_id)
        ORDER BY (ri.serial_number = t.object_id) DESC
        LIMIT 1
 ) r
 ORDER BY t.solution_id, r.id, t.enabled, t.changed_at DESC;

COMMENT ON COLUMN public.solution_overrides.object_id IS 'Overlay object id (editor-minted UUID), composite port id (`{item}-{port}`), or `robot_instances.id` in lower-case hyphenated form.';
