-- What the fleet does with a payload of the type that is not the one its order names:
-- the words of the solution policy's `payload_hold.on_mismatch`, above which it stands.
-- NULL = by that policy. And whether one nobody could read goes on all the same: false,
-- the robot waits for a person, as with every type before. See ADR-115.

ALTER TABLE public.payloads
    ADD COLUMN on_mismatch character varying(20),
    ADD COLUMN carry_unread boolean DEFAULT false NOT NULL,
    ADD CONSTRAINT payloads_on_mismatch_check
        CHECK (on_mismatch IN ('wait', 'put_away', 'carry_on'));

COMMENT ON COLUMN public.payloads.on_mismatch IS 'What becomes of a payload of this type read to be another than the one its order names. NULL = as the solution policy''s payload_hold.on_mismatch says. See ADR-115.';
COMMENT ON COLUMN public.payloads.carry_unread IS 'Whether a payload of this type whose identifier nobody could read is carried to where its order says all the same. See ADR-115.';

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
    on_cancel,
    on_mismatch,
    carry_unread
   FROM public.payloads p;
