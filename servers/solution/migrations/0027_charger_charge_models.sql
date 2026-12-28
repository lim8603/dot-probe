-- A charger type lists the robot models it can charge (`spec.charge_models`),
-- and a charger takes no model its list leaves out. So that no site stops
-- charging on this upgrade, a type that chargers of some solution stand on
-- takes the models assigned to those solutions. A type no solution uses stays
-- without the list, which asks nothing.
UPDATE public.equipment_types t
   SET spec = t.spec || jsonb_build_object('charge_models', used.models),
       updated_at = now()
  FROM (
        SELECT e.type_id, jsonb_agg(DISTINCT m.id::text ORDER BY m.id::text) AS models
          FROM public.solutions s
          JOIN public.overlays o ON o.solution_id = s.id
         CROSS JOIN LATERAL jsonb_array_elements(
               CASE WHEN jsonb_typeof(o.data -> 'equipments') = 'array'
                    THEN o.data -> 'equipments' ELSE '[]'::jsonb END) AS placed(value)
          JOIN public.equipments e ON e.id::text = placed.value ->> 'equipment_id'
         CROSS JOIN LATERAL jsonb_array_elements(
               CASE WHEN jsonb_typeof(s.robot_assignments) = 'array'
                    THEN s.robot_assignments ELSE '[]'::jsonb END) AS assigned(value)
          JOIN public.robot_models m ON m.id::text = assigned.value ->> 'model_id'
         WHERE s.lifecycle <> 'retired'
         GROUP BY e.type_id
       ) AS used
 WHERE t.id = used.type_id
   AND lower(t.kind) = 'charger'
   AND NOT t.spec ? 'charge_models';
