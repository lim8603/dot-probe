-- A charger type lists the robot models it can charge (`spec.charge_models`),
-- and a charger takes no model its list leaves out. So that no site stops
-- charging on this upgrade, a type that chargers of some solution stand on
-- takes the models assigned to those solutions. A type no solution uses stays
-- without the list, which asks nothing, and so does one that a solution naming no
-- model uses too: nobody can tell which robots charge there. Ids in a solution's
-- JSON may be written in either case.
UPDATE public.equipment_types t
   SET spec = t.spec || jsonb_build_object('charge_models', used.models),
       updated_at = now()
  FROM (
        SELECT uses.type_id,
               jsonb_agg(DISTINCT named.model ORDER BY named.model) AS models
          FROM (
                SELECT DISTINCT e.type_id, s.id, s.robot_assignments
                  FROM public.solutions s
                  JOIN public.overlays o ON o.solution_id = s.id
                 CROSS JOIN LATERAL jsonb_array_elements(
                       CASE WHEN jsonb_typeof(o.data -> 'equipments') = 'array'
                            THEN o.data -> 'equipments' ELSE '[]'::jsonb END) AS placed(value)
                  JOIN public.equipments e
                    ON e.id::text = lower(placed.value ->> 'equipment_id')
                 WHERE s.lifecycle <> 'retired'
               ) AS uses
          LEFT JOIN LATERAL (
                SELECT m.id::text AS model
                  FROM jsonb_array_elements(
                       CASE WHEN jsonb_typeof(uses.robot_assignments) = 'array'
                            THEN uses.robot_assignments ELSE '[]'::jsonb END) AS assigned(value)
                  JOIN public.robot_models m
                    ON m.id::text = lower(assigned.value ->> 'model_id')
               ) AS named ON true
         GROUP BY uses.type_id
        HAVING bool_and(named.model IS NOT NULL)
       ) AS used
 WHERE t.id = used.type_id
   AND lower(t.kind) = 'charger'
   AND NOT t.spec ? 'charge_models';
