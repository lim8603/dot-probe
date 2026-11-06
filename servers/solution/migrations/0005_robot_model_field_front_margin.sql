-- How far the safety fields of a robot slowing to stand on a node reach past its
-- body the way it comes in, mm. Each field set is drawn for the top speed it
-- allows and stays drawn while the robot slows through it, so ahead it reaches
-- further than past its sides. Traffic planning and the promotion gate grow a
-- standing robot's fields by it that way only. NULL = the side margin, how
-- every model was read before. See ADR-105.

ALTER TABLE public.robot_models
    ADD COLUMN field_front_margin_mm integer,
    ADD CONSTRAINT robot_models_field_front_margin_mm_check
        CHECK (field_front_margin_mm >= 0 AND field_front_margin_mm <= 5000);

COMMENT ON COLUMN public.robot_models.field_front_margin_mm IS 'How far the safety fields of one slowing to stand on a node reach past the body the way it comes in, mm (0 to 5000, NULL = the side margin). See ADR-105.';

CREATE OR REPLACE VIEW public.robot_model_rows AS
 SELECT id,
    name,
    robot_type,
    capabilities,
    capability_params,
    kinematics_model,
    localization_strategy,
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
