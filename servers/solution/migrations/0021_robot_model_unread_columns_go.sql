-- Three columns of a robot model were stored and read by nothing: `robot_type`, which
-- `robot_kind` took the place of; `kinematics_model`, which `drive` did; and
-- `localization_strategy`, which each robot's own file says. The view lists its columns
-- by name, so it is made again without them.

DROP VIEW public.robot_model_rows;

ALTER TABLE public.robot_models
    DROP COLUMN robot_type,
    DROP COLUMN kinematics_model,
    DROP COLUMN localization_strategy;

CREATE VIEW public.robot_model_rows AS
 SELECT id,
    name,
    capabilities,
    capability_params,
    created_at,
    updated_at,
    manufacturer_id,
    width_mm,
    depth_mm,
    height_mm,
    max_payload_kg,
    battery,
    comm,
    robot_kind,
    payload_slots,
    reach_mm,
    drive,
    multi_load,
    is_system,
    serial_prefix,
    turning_radius_mm,
    runtime_min,
    charge_time_min,
    path_deviation_mm,
    heading_deviation_deg,
    curve_radius_floor_mm,
    drive_profile,
    body_mass_kg,
    support_width_mm,
    deck_height_mm,
    body_cog_height_mm,
    stability_margin,
    ( SELECT count(*) AS count
           FROM public.robot_instances r
          WHERE (r.model_id = m.id)) AS instance_count,
    ( SELECT count(DISTINCT s.id) AS count
           FROM public.solutions s,
            LATERAL jsonb_array_elements(s.robot_assignments) a(value)
          WHERE ((a.value ->> 'model_id'::text) = (m.id)::text)) AS solution_count,
    field_side_margin_mm,
    field_front_margin_mm
   FROM public.robot_models m;

COMMENT ON VIEW public.robot_model_rows IS '`robot_models` plus `instance_count` and `solution_count` (rosters naming the model). List, get and the delete refusal read this; writes go to `robot_models`.';
