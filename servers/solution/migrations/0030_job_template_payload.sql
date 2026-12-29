-- The payload type the orders from a job template carry: one, or none said. A type a
-- template names is not deleted from under it. A version keeps the id it was saved with
-- and holds nothing: a type only an earlier version names may go. See ADR-086.

ALTER TABLE public.job_templates
    ADD COLUMN payload_id uuid,
    ADD CONSTRAINT job_templates_payload_id_fkey
        FOREIGN KEY (payload_id) REFERENCES public.payloads(id) ON DELETE RESTRICT;

ALTER TABLE public.job_template_versions
    ADD COLUMN payload_id uuid;

COMMENT ON COLUMN public.job_templates.payload_id IS 'Payload type an order from the template carries. NULL = none said, and the fleet judges its orders by no payload type. See ADR-086.';
COMMENT ON COLUMN public.job_template_versions.payload_id IS 'The payload type this version named; the type may be gone since.';

CREATE OR REPLACE VIEW public.job_template_rows AS
 SELECT j.id,
    j.name,
    j.description,
    j.mission_skeleton,
    j.organization_id,
    j.version,
    refs.total AS referenced_by_count,
    refs.live AS referenced_by_live,
    refs.draft AS referenced_by_draft,
    j.created_at,
    j.updated_at,
    j.payload_id
   FROM (public.job_templates j
     CROSS JOIN LATERAL ( SELECT count(*) AS total,
            count(*) FILTER (WHERE ((s.lifecycle)::text <> 'draft'::text)) AS live,
            count(*) FILTER (WHERE ((s.lifecycle)::text = 'draft'::text)) AS draft
           FROM public.solutions s
          WHERE ((s.job_template_pins @> jsonb_build_array(jsonb_build_object('template_id', (j.id)::text))) OR (s.job_template_ids @> jsonb_build_array((j.id)::text)))) refs);

CREATE OR REPLACE VIEW public.job_template_version_rows AS
 SELECT v.template_id,
    v.version,
    v.name,
    v.description,
    v.mission_skeleton,
    v.restored_from,
    v.created_by,
    u.username AS created_by_name,
    ( SELECT count(*) AS count
           FROM public.solutions s
          WHERE (((s.lifecycle)::text <> 'draft'::text) AND (s.job_template_pins @> jsonb_build_array(jsonb_build_object('template_id', (v.template_id)::text, 'version', v.version))))) AS referenced_by,
    v.created_at,
    v.payload_id
   FROM (public.job_template_versions v
     LEFT JOIN public.users u ON ((u.id = v.created_by)));
