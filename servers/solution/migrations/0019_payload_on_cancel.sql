-- What the fleet does when the upstream withdraws an order whose robot carries, or may
-- carry, a payload of the type: the words of the solution policy's
-- `payload_hold.on_cancel`, above which it stands. NULL = by that policy, how every type
-- was read before. See ADR-035.

ALTER TABLE public.payloads
    ADD COLUMN on_cancel character varying(20),
    ADD CONSTRAINT payloads_on_cancel_check
        CHECK (on_cancel IN ('refuse_continue', 'refuse_wait', 'accept_hold'));

COMMENT ON COLUMN public.payloads.on_cancel IS 'What becomes of the upstream''s withdrawal of an order while a payload of this type is, or may be, aboard a robot. NULL = as the solution policy''s payload_hold.on_cancel says. See ADR-035.';

CREATE OR REPLACE VIEW public.payload_rows AS
 SELECT id,
    name,
    weight_kg,
    volume_m3,
    material,
    handling_notes,
    instance_tracking,
    created_at,
    updated_at,
    max_exposure_secs,
    length_mm,
    width_mm,
    height_mm,
    handling,
    label_rule,
    is_system,
    drive_limits,
    cog_height_mm,
    ( SELECT count(*) AS count
           FROM public.payload_instances i
          WHERE (i.payload_id = p.id)) AS instance_count,
    ( SELECT count(*) AS count
           FROM public.solutions s
          WHERE (s.payload_ids @> jsonb_build_array((p.id)::text))) AS solution_count,
    ARRAY( SELECT l.tag_id
           FROM public.payload_tag_links l
          WHERE (l.payload_id = p.id)
          ORDER BY l.tag_id) AS tag_ids,
    on_cancel
   FROM public.payloads p;
