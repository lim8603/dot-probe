-- How far a robot's safety fields reach past its body's sides, mm: the margin a
-- site draws its scanner fields with (0.2 to 0.3 m), what the simulated world
-- draws a virtual scanner's fields with and traffic planning keeps other robots
-- out of. 300 unless entered, the wider end, so a drill is not more lenient than
-- the site. See ADR-101.

ALTER TABLE public.robot_models
    ADD COLUMN field_side_margin_mm integer DEFAULT 300 NOT NULL,
    ADD CONSTRAINT robot_models_field_side_margin_mm_check
        CHECK (field_side_margin_mm >= 0 AND field_side_margin_mm <= 1000);

COMMENT ON COLUMN public.robot_models.field_side_margin_mm IS 'How far the safety fields reach past the body''s sides, mm (0 to 1000, 300 unless entered). See ADR-101.';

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
    field_side_margin_mm
   FROM public.robot_models m;
