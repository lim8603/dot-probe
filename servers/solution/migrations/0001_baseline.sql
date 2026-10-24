-- The solution database as its migrations up to 0109_robot_model_stability_margin.sql left it,
-- squashed into one: the schema, then the system rows they seeded. Ids and
-- timestamps the rows draw are left to the database at install. Written and
-- proven the same as the files it replaced by deploy/squash_migrations.py.

-- Schema

-- Name: public; Type: SCHEMA; Schema: -; Owner: -


-- Name: SCHEMA public; Type: COMMENT; Schema: -; Owner: -

COMMENT ON SCHEMA public IS 'standard public schema';

-- Name: protocol_stage_count(jsonb); Type: FUNCTION; Schema: public; Owner: -

CREATE FUNCTION public.protocol_stage_count(body jsonb) RETURNS integer
    LANGUAGE sql IMMUTABLE
    AS $$
    SELECT coalesce(jsonb_array_length(
               CASE WHEN jsonb_typeof(body->'stages') = 'array' THEN body->'stages' ELSE '[]'::jsonb END
           ), 0)
         + coalesce((
               SELECT max(jsonb_array_length(b->'stages'))
                 FROM jsonb_array_elements(
                          CASE WHEN jsonb_typeof(body->'branches') = 'array'
                               THEN body->'branches' ELSE '[]'::jsonb END) b
               WHERE jsonb_typeof(b->'stages') = 'array'
           ), 0)
$$;

-- Name: audit_log; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.audit_log (
    id bigint NOT NULL,
    user_id uuid,
    action character varying(50) NOT NULL,
    target_type character varying(50) NOT NULL,
    target_id uuid,
    detail jsonb,
    ip_address character varying(45),
    created_at timestamp with time zone DEFAULT now() NOT NULL
);

-- Name: audit_log_id_seq; Type: SEQUENCE; Schema: public; Owner: -

CREATE SEQUENCE public.audit_log_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

-- Name: audit_log_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -

ALTER SEQUENCE public.audit_log_id_seq OWNED BY public.audit_log.id;

-- Name: clock_sync_results; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.clock_sync_results (
    run_id uuid NOT NULL,
    instance_id uuid NOT NULL,
    ok boolean NOT NULL,
    reason text DEFAULT ''::text NOT NULL,
    synced boolean,
    source character varying(200),
    offset_ms double precision
);

-- Name: clock_sync_runs; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.clock_sync_runs (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    requested_by uuid,
    started_at timestamp with time zone DEFAULT now() NOT NULL,
    finished_at timestamp with time zone
);

-- Name: equipment_types; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.equipment_types (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    name character varying(200) NOT NULL,
    kind character varying(30) NOT NULL,
    manufacturer_id uuid,
    spec jsonb DEFAULT '{}'::jsonb NOT NULL,
    is_system boolean DEFAULT false NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    ports jsonb DEFAULT '{"cols": 0, "rows": 0, "cells": [], "levels": 0}'::jsonb NOT NULL,
    width_mm integer,
    depth_mm integer,
    height_mm integer,
    CONSTRAINT equipment_types_depth_mm_check CHECK (((depth_mm IS NULL) OR (depth_mm > 0))),
    CONSTRAINT equipment_types_height_mm_check CHECK (((height_mm IS NULL) OR (height_mm > 0))),
    CONSTRAINT equipment_types_width_mm_check CHECK (((width_mm IS NULL) OR (width_mm > 0)))
);

-- Name: equipments; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.equipments (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    name character varying(200) NOT NULL,
    properties jsonb DEFAULT '{}'::jsonb NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    organization_id uuid,
    capabilities jsonb DEFAULT '[]'::jsonb NOT NULL,
    type_id uuid NOT NULL,
    ports jsonb DEFAULT '[]'::jsonb NOT NULL,
    type_swapped_from jsonb
);

-- Name: COLUMN equipments.ports; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.equipments.ports IS 'The unit''s own ports (ADR-066 Amendment 2): [{ id, label?, level?, comm_id?, enabled }]. Seeded from the type''s cell array at registration; the unit is the source of truth afterwards. Layout placements reference these by id and add contact node · direction · pose.';

-- Name: COLUMN equipments.type_swapped_from; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.equipments.type_swapped_from IS '{ id, name, at, by } of the equipment type before the last 「타입 교체」 (ADR-069). NULL = never swapped.';

-- Name: overlays; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.overlays (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    solution_id uuid NOT NULL,
    data jsonb DEFAULT '{"zones": []}'::jsonb NOT NULL,
    version integer DEFAULT 1 NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL
);

-- Name: solutions; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.solutions (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    name character varying(200) NOT NULL,
    map_id uuid NOT NULL,
    world_pack_hash character varying(64),
    robot_assignments jsonb NOT NULL,
    policy_json jsonb,
    sw_package_ids jsonb,
    state character varying(30) DEFAULT 'Created'::character varying NOT NULL,
    environment_profile character varying(20) DEFAULT 'SIMULATION'::character varying NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    version integer DEFAULT 1 NOT NULL,
    lifecycle character varying(10) DEFAULT 'draft'::character varying NOT NULL,
    organization_id uuid,
    protocol_pins jsonb DEFAULT '[]'::jsonb NOT NULL,
    map_version_id uuid,
    work_instruction_pins jsonb DEFAULT '[]'::jsonb NOT NULL,
    job_template_pins jsonb DEFAULT '[]'::jsonb NOT NULL,
    sim_order_sw_instance_id uuid,
    sim_robot_sw_instance_id uuid,
    work_instruction_ids jsonb DEFAULT '[]'::jsonb NOT NULL,
    job_template_ids jsonb DEFAULT '[]'::jsonb NOT NULL,
    sw_release_pins jsonb DEFAULT '[]'::jsonb NOT NULL,
    gate_waivers jsonb DEFAULT '[]'::jsonb NOT NULL,
    payload_ids jsonb DEFAULT '[]'::jsonb NOT NULL,
    fleet_sw_instance_id uuid,
    fleet_backup_sw_instance_id uuid,
    CONSTRAINT solutions_fleet_backup_needs_a_main CHECK (((fleet_backup_sw_instance_id IS NULL) OR ((fleet_sw_instance_id IS NOT NULL) AND (fleet_backup_sw_instance_id <> fleet_sw_instance_id))))
);

-- Name: COLUMN solutions.world_pack_hash; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.solutions.world_pack_hash IS 'Promotion output (ADR-067): the immutable world pack assembled from the pinned background version + this overlay when the solution went live. NULL = draft that has not been promoted; a clone starts NULL (artifacts are not copied).';

-- Name: COLUMN solutions.sim_order_sw_instance_id; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.solutions.sim_order_sw_instance_id IS 'Order simulator this solution starts (ADR-070). NULL for a LIVE-profile solution — starting in simulation mode with this empty is refused (concept design 8.2 Step 5).';

-- Name: COLUMN solutions.sim_robot_sw_instance_id; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.solutions.sim_robot_sw_instance_id IS 'Robot (drive) simulation server this solution starts (ADR-070). One row, not one per robot: the server carries N virtual robots (SIM-002). NULL for a LIVE-profile solution.';

-- Name: COLUMN solutions.payload_ids; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.solutions.payload_ids IS 'Declared payload types `["<uuid>", …]` (TASK-165 S3) — what this solution carries; the gate judges handling and loaded width against it.';

-- Name: COLUMN solutions.fleet_sw_instance_id; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.solutions.fleet_sw_instance_id IS 'Fleet install this solution runs on (ADR-082); with redundancy on, the main. NULL = the default fleet.';

-- Name: COLUMN solutions.fleet_backup_sw_instance_id; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.solutions.fleet_backup_sw_instance_id IS 'Backup fleet install when redundancy is on (ADR-082); NULL = redundancy off.';

-- Name: equipment_rows; Type: VIEW; Schema: public; Owner: -

CREATE VIEW public.equipment_rows AS
 WITH placed AS (
         SELECT e_1.id,
            COALESCE(( SELECT jsonb_agg(jsonb_build_object('solution_id', s.id, 'solution_name', s.name, 'map_id', s.map_id, 'lifecycle', s.lifecycle) ORDER BY s.lifecycle, s.name) AS jsonb_agg
                   FROM (public.overlays o
                     JOIN public.solutions s ON ((s.id = o.solution_id)))
                  WHERE ((o.data -> 'equipments'::text) @> jsonb_build_array(jsonb_build_object('equipment_id', (e_1.id)::text)))), '[]'::jsonb) AS placements
           FROM public.equipments e_1
        )
 SELECT e.id,
    e.name,
    e.type_id,
    t.name AS type_name,
    t.kind AS equipment_type,
    t.manufacturer_id,
    t.is_system AS type_is_system,
    e.properties,
    e.capabilities,
    e.organization_id,
    e.ports,
    p.placements,
    (jsonb_array_length(p.placements) > 0) AS placed,
    e.created_at,
    e.updated_at,
    e.type_swapped_from
   FROM ((public.equipments e
     JOIN public.equipment_types t ON ((t.id = e.type_id)))
     JOIN placed p ON ((p.id = e.id)));

-- Name: equipment_type_rows; Type: VIEW; Schema: public; Owner: -

CREATE VIEW public.equipment_type_rows AS
 SELECT id,
    name,
    kind,
    manufacturer_id,
    spec,
    ports,
    width_mm,
    depth_mm,
    height_mm,
    is_system,
    ( SELECT count(*) AS count
           FROM public.equipments e
          WHERE (e.type_id = t.id)) AS instance_count,
    created_at,
    updated_at
   FROM public.equipment_types t;

-- Name: fleet_pair_events; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.fleet_pair_events (
    id bigint NOT NULL,
    pair_id uuid NOT NULL,
    generation bigint NOT NULL,
    host character varying(255) NOT NULL,
    kind character varying(12) NOT NULL,
    how character varying(12) NOT NULL,
    timeline_from bigint,
    timeline_to bigint,
    diverged_lsn character varying(24),
    old_end_lsn character varying(24),
    discarded_bytes bigint,
    detail text DEFAULT ''::text NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    finished_at timestamp with time zone,
    notified_at timestamp with time zone,
    CONSTRAINT fleet_pair_events_kind_check CHECK (((kind)::text = ANY ((ARRAY['rejoin'::character varying, 'unexplained'::character varying, 'diverged'::character varying])::text[])))
);

-- Name: fleet_pair_events_id_seq; Type: SEQUENCE; Schema: public; Owner: -

CREATE SEQUENCE public.fleet_pair_events_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

-- Name: fleet_pair_events_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -

ALTER SEQUENCE public.fleet_pair_events_id_seq OWNED BY public.fleet_pair_events.id;

-- Name: fleet_pairs; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.fleet_pairs (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    name character varying(100) NOT NULL,
    main_host character varying(255) NOT NULL,
    backup_host character varying(255) NOT NULL,
    holder_epoch uuid,
    holder_host character varying(255),
    generation bigint DEFAULT 0 NOT NULL,
    standby_db character varying(12) DEFAULT 'unknown'::character varying NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    lease_ttl_ms integer,
    main_db jsonb,
    backup_db jsonb,
    main_install_id uuid,
    backup_install_id uuid,
    lease_db character varying(16) DEFAULT 'pending'::character varying NOT NULL,
    lease_timeline bigint,
    CONSTRAINT fleet_pairs_installs_together CHECK ((((main_install_id IS NULL) = (backup_install_id IS NULL)) AND (main_install_id <> backup_install_id))),
    CONSTRAINT fleet_pairs_lease_db_check CHECK (((lease_db)::text = ANY ((ARRAY['pending'::character varying, 'pending_retaken'::character varying, 'explained'::character varying, 'unexplained'::character varying])::text[]))),
    CONSTRAINT fleet_pairs_lease_ttl_ms_check CHECK ((lease_ttl_ms > 0)),
    CONSTRAINT fleet_pairs_standby_db_check CHECK (((standby_db)::text = ANY ((ARRAY['unknown'::character varying, 'synchronous'::character varying, 'behind'::character varying])::text[])))
);

-- Name: COLUMN fleet_pairs.main_install_id; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.fleet_pairs.main_install_id IS 'Main fleet install of a pair made by a solution save (ADR-082); main_host is its host. NULL for a pair made through the pair API.';

-- Name: COLUMN fleet_pairs.backup_install_id; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.fleet_pairs.backup_install_id IS 'Backup fleet install of a pair made by a solution save (ADR-082); backup_host is its host.';

-- Name: fleet_sessions; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.fleet_sessions (
    solution_id uuid NOT NULL,
    session_id uuid,
    opened_at timestamp with time zone DEFAULT now() NOT NULL,
    ready_at timestamp with time zone
);

-- Name: host_clock_readings; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.host_clock_readings (
    instance_id uuid NOT NULL,
    offset_ms double precision NOT NULL,
    rtt_ms double precision NOT NULL,
    level character varying(8) NOT NULL,
    level_since timestamp with time zone DEFAULT now() NOT NULL,
    measured_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT host_clock_readings_level_check CHECK (((level)::text = ANY ((ARRAY['ok'::character varying, 'warn'::character varying, 'error'::character varying])::text[])))
);

-- Name: instruction_steps; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.instruction_steps (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    pack_id uuid NOT NULL,
    sequence integer NOT NULL,
    step_type character varying(30) NOT NULL,
    parameters jsonb NOT NULL
);

-- Name: job_templates; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.job_templates (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    name character varying(200) NOT NULL,
    description text,
    mission_skeleton jsonb DEFAULT '[]'::jsonb NOT NULL,
    version integer DEFAULT 1 NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    organization_id uuid
);

-- Name: job_template_rows; Type: VIEW; Schema: public; Owner: -

CREATE VIEW public.job_template_rows AS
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
    j.updated_at
   FROM (public.job_templates j
     CROSS JOIN LATERAL ( SELECT count(*) AS total,
            count(*) FILTER (WHERE ((s.lifecycle)::text <> 'draft'::text)) AS live,
            count(*) FILTER (WHERE ((s.lifecycle)::text = 'draft'::text)) AS draft
           FROM public.solutions s
          WHERE ((s.job_template_pins @> jsonb_build_array(jsonb_build_object('template_id', (j.id)::text))) OR (s.job_template_ids @> jsonb_build_array((j.id)::text)))) refs);

-- Name: job_template_versions; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.job_template_versions (
    template_id uuid NOT NULL,
    version integer NOT NULL,
    name character varying(200) NOT NULL,
    description text,
    mission_skeleton jsonb DEFAULT '[]'::jsonb NOT NULL,
    created_by uuid,
    restored_from integer,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT job_template_versions_restored_from_check CHECK (((restored_from IS NULL) OR (restored_from > 0))),
    CONSTRAINT job_template_versions_version_check CHECK ((version >= 1))
);

-- Name: users; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.users (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    username character varying(100) NOT NULL,
    password_hash character varying(255) NOT NULL,
    role character varying(20) NOT NULL,
    state character varying(20) DEFAULT 'Active'::character varying NOT NULL,
    failed_login_count integer DEFAULT 0 NOT NULL,
    locked_until timestamp with time zone,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    organization_id uuid,
    contact character varying(300),
    language character varying(8),
    CONSTRAINT users_language_check CHECK (((language IS NULL) OR ((language)::text = ANY ((ARRAY['ko'::character varying, 'en'::character varying, 'zh'::character varying])::text[]))))
);

-- Name: job_template_version_rows; Type: VIEW; Schema: public; Owner: -

CREATE VIEW public.job_template_version_rows AS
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
    v.created_at
   FROM (public.job_template_versions v
     LEFT JOIN public.users u ON ((u.id = v.created_by)));

-- Name: map_version_jobs; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.map_version_jobs (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    map_id uuid NOT NULL,
    import_id uuid NOT NULL,
    status character varying(20) NOT NULL,
    source_filename character varying(500) NOT NULL,
    content_hash character varying(64) NOT NULL,
    map_version_id uuid,
    error text,
    created_by uuid,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL
);

-- Name: map_versions; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.map_versions (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    map_id uuid NOT NULL,
    version_no integer NOT NULL,
    content_hash character varying(64) NOT NULL,
    source_format character varying(10) NOT NULL,
    source_filename character varying(500) NOT NULL,
    source_size_bytes bigint NOT NULL,
    storage_path character varying(500) NOT NULL,
    layer_mapping jsonb NOT NULL,
    crs jsonb NOT NULL,
    extent jsonb NOT NULL,
    tile_min_zoom integer NOT NULL,
    tile_max_zoom integer NOT NULL,
    tile_count integer NOT NULL,
    created_by uuid,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    restored_from integer,
    CONSTRAINT map_versions_restored_from_check CHECK (((restored_from IS NULL) OR (restored_from > 0)))
);

-- Name: map_version_rows; Type: VIEW; Schema: public; Owner: -

CREATE VIEW public.map_version_rows AS
 SELECT v.id,
    v.map_id,
    v.version_no,
    v.content_hash,
    v.source_format,
    v.source_filename,
    v.source_size_bytes,
    v.storage_path,
    v.layer_mapping,
    v.crs,
    v.extent,
    v.tile_min_zoom,
    v.tile_max_zoom,
    v.tile_count,
    v.restored_from,
    v.created_by,
    u.username AS created_by_name,
    v.created_at
   FROM (public.map_versions v
     LEFT JOIN public.users u ON ((u.id = v.created_by)));

-- Name: maps; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.maps (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    name character varying(200) NOT NULL,
    description text,
    cad_source_type character varying(10),
    cad_source_filename character varying(500),
    created_by uuid,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    version integer DEFAULT 1 NOT NULL,
    organization_id uuid
);

-- Name: maps_rows; Type: VIEW; Schema: public; Owner: -

CREATE VIEW public.maps_rows AS
 SELECT id,
    name,
    description,
    cad_source_type,
    cad_source_filename,
    created_by,
    organization_id,
    ( SELECT count(*) AS count
           FROM public.solutions s
          WHERE (s.map_id = m.id)) AS solution_count,
    created_at,
    updated_at,
    version
   FROM public.maps m;

-- Name: VIEW maps_rows; Type: COMMENT; Schema: public; Owner: -

COMMENT ON VIEW public.maps_rows IS 'TASK-188: `maps` plus `solution_count` (solutions pinning the background). The list, get and the delete refusal read this; writes go to `maps`.';

-- Name: organizations; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.organizations (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    name character varying(200) NOT NULL,
    code character varying(100),
    location character varying(300),
    description text,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    state character varying(20) DEFAULT 'Active'::character varying NOT NULL,
    CONSTRAINT organizations_state_check CHECK (((state)::text = ANY ((ARRAY['Active'::character varying, 'Inactive'::character varying])::text[])))
);

-- Name: COLUMN organizations.location; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.organizations.location IS 'Free-text location (site / building) — design 2nd revision 2.x, #189';

-- Name: COLUMN organizations.description; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.organizations.description IS 'One-line description for readers of the card — replaces the notes scratchpad';

-- Name: payload_instances; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.payload_instances (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    payload_id uuid NOT NULL,
    serial_number character varying(100) NOT NULL,
    state character varying(20) DEFAULT 'Active'::character varying NOT NULL,
    usage_count integer DEFAULT 0 NOT NULL,
    max_usage integer,
    last_known_zone_id character varying(100),
    last_robot_id uuid,
    last_tracked_at timestamp with time zone,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    organization_id uuid,
    type_swapped_from jsonb
);

-- Name: COLUMN payload_instances.type_swapped_from; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.payload_instances.type_swapped_from IS '{ id, name, at, by } of the payload type before the last 「타입 교체」 (ADR-069). NULL = never swapped.';

-- Name: payload_tag_links; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.payload_tag_links (
    payload_id uuid NOT NULL,
    tag_id uuid NOT NULL
);

-- Name: payloads; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.payloads (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    name character varying(200) NOT NULL,
    weight_kg double precision,
    volume_m3 double precision,
    material character varying(100),
    handling_notes text,
    instance_tracking boolean DEFAULT false NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    max_exposure_secs integer,
    length_mm integer,
    width_mm integer,
    height_mm integer,
    handling character varying(200),
    label_rule character varying(200),
    is_system boolean DEFAULT false NOT NULL,
    drive_limits jsonb DEFAULT '{}'::jsonb NOT NULL,
    cog_height_mm integer,
    CONSTRAINT payloads_cog_height_mm_check CHECK (((cog_height_mm IS NULL) OR (cog_height_mm > 0))),
    CONSTRAINT payloads_handling_check CHECK (((handling IS NULL) OR ((handling)::text = ANY ((ARRAY['standard_single'::character varying, 'standard_stacked'::character varying, 'fork_stacked'::character varying])::text[])))),
    CONSTRAINT payloads_height_mm_check CHECK (((height_mm IS NULL) OR (height_mm > 0))),
    CONSTRAINT payloads_label_rule_check CHECK (((label_rule IS NULL) OR ((label_rule)::text = ANY ((ARRAY['qr'::character varying, 'barcode'::character varying, 'rfid'::character varying, 'nfc'::character varying, 'none'::character varying])::text[])))),
    CONSTRAINT payloads_length_mm_check CHECK (((length_mm IS NULL) OR (length_mm > 0))),
    CONSTRAINT payloads_max_exposure_secs_check CHECK (((max_exposure_secs IS NULL) OR (max_exposure_secs > 0))),
    CONSTRAINT payloads_width_mm_check CHECK (((width_mm IS NULL) OR (width_mm > 0)))
);

-- Name: COLUMN payloads.max_exposure_secs; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.payloads.max_exposure_secs IS 'Maximum time (seconds) this payload type may stay exposed before its order is judged overdue (TASK-066 ③-a). NULL = no limit.';

-- Name: COLUMN payloads.is_system; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.payloads.is_system IS 'Seeded generic payload type (ADR-069): undeletable; a unit on a real type is not swapped back to one. No seed rows yet.';

-- Name: COLUMN payloads.drive_limits; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.payloads.drive_limits IS 'Limits and bands a person pinned on this payload (ADR-099 D2): a motion-kernel `Declared`. They stand above its tags.';

-- Name: COLUMN payloads.cog_height_mm; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.payloads.cog_height_mm IS 'Centre of gravity above the payload''s base, mm. NULL = half its height (an evenly filled load).';

-- Name: payload_rows; Type: VIEW; Schema: public; Owner: -

CREATE VIEW public.payload_rows AS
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
          ORDER BY l.tag_id) AS tag_ids
   FROM public.payloads p;

-- Name: VIEW payload_rows; Type: COMMENT; Schema: public; Owner: -

COMMENT ON VIEW public.payload_rows IS '`payloads` plus `instance_count`, `solution_count` (solutions declaring the type) and `tag_ids`. List, get and the delete refusal read this; writes go to `payloads`.';

-- Name: payload_tags; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.payload_tags (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    name character varying(200) NOT NULL,
    drive_limits jsonb DEFAULT '{}'::jsonb NOT NULL,
    friction double precision,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT payload_tags_friction_check CHECK (((friction IS NULL) OR (friction > (0)::double precision)))
);

-- Name: TABLE payload_tags; Type: COMMENT; Schema: public; Owner: -

COMMENT ON TABLE public.payload_tags IS 'Site-made payload tags (ADR-099 D4): name, preset limits and bands, friction. None are seeded.';

-- Name: payload_tag_rows; Type: VIEW; Schema: public; Owner: -

CREATE VIEW public.payload_tag_rows AS
 SELECT id,
    name,
    drive_limits,
    friction,
    created_at,
    updated_at,
    ( SELECT count(*) AS count
           FROM public.payload_tag_links l
          WHERE (l.tag_id = t.id)) AS payload_count
   FROM public.payload_tags t;

-- Name: VIEW payload_tag_rows; Type: COMMENT; Schema: public; Owner: -

COMMENT ON VIEW public.payload_tag_rows IS '`payload_tags` plus `payload_count` (payloads carrying the tag). Reads and the delete refusal use this; writes go to `payload_tags`.';

-- Name: promotion_gates; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.promotion_gates (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    solution_id uuid NOT NULL,
    force_approved boolean DEFAULT false NOT NULL,
    force_reason text,
    approved_by uuid,
    approved_at timestamp with time zone,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    checks jsonb DEFAULT '[]'::jsonb NOT NULL
);

-- Name: protocols; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.protocols (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    name character varying(200) NOT NULL,
    organization_id uuid,
    is_system boolean DEFAULT false NOT NULL,
    medium character varying(4) NOT NULL,
    template character varying(20) NOT NULL,
    direction character varying(20),
    active_low boolean DEFAULT false NOT NULL,
    version integer DEFAULT 1 NOT NULL,
    body jsonb DEFAULT '{"stages": [], "signals": {"equipment_to_robot": [], "robot_to_equipment": []}}'::jsonb NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT protocols_direction_check CHECK (((direction)::text = ANY ((ARRAY['equipment_to_robot'::character varying, 'robot_to_equipment'::character varying, 'both'::character varying])::text[]))),
    CONSTRAINT protocols_medium_check CHECK (((medium)::text = ANY ((ARRAY['IR'::character varying, 'RF'::character varying, 'NONE'::character varying])::text[]))),
    CONSTRAINT protocols_owner_or_system CHECK ((is_system OR (organization_id IS NOT NULL))),
    CONSTRAINT protocols_template_check CHECK (((template)::text = ANY ((ARRAY['transfer'::character varying, 'load'::character varying, 'bidirectional'::character varying, 'door'::character varying, 'charger'::character varying, 'custom'::character varying])::text[]))),
    CONSTRAINT protocols_version_check CHECK ((version >= 1))
);

-- Name: protocol_rows; Type: VIEW; Schema: public; Owner: -

CREATE VIEW public.protocol_rows AS
 SELECT p.id,
    p.name,
    p.organization_id,
    p.is_system,
    p.medium,
    p.template,
    p.direction,
    p.active_low,
    p.version,
    p.body,
    refs.total AS referenced_by_count,
    refs.live AS referenced_by_live,
    refs.draft AS referenced_by_draft,
    p.created_at,
    p.updated_at
   FROM (public.protocols p
     CROSS JOIN LATERAL ( SELECT count(*) AS total,
            count(*) FILTER (WHERE ((referencing.lifecycle)::text <> 'draft'::text)) AS live,
            count(*) FILTER (WHERE ((referencing.lifecycle)::text = 'draft'::text)) AS draft
           FROM ( SELECT s.id,
                    s.lifecycle
                   FROM public.solutions s
                  WHERE (s.protocol_pins @> jsonb_build_array(jsonb_build_object('protocol_id', (p.id)::text)))
                UNION
                 SELECT s.id,
                    s.lifecycle
                   FROM (public.overlays o
                     JOIN public.solutions s ON ((s.id = o.solution_id)))
                  WHERE ((jsonb_typeof((o.data -> 'equipments'::text)) = 'array'::text) AND (EXISTS ( SELECT 1
                           FROM (jsonb_array_elements((o.data -> 'equipments'::text)) e(value)
                             JOIN public.equipments eq ON ((eq.id = ((e.value ->> 'equipment_id'::text))::uuid)))
                          WHERE ((jsonb_typeof(eq.ports) = 'array'::text) AND (EXISTS ( SELECT 1
                                   FROM jsonb_array_elements(eq.ports) port(value)
                                  WHERE (((port.value -> 'direct_comm'::text) ->> 'protocol_id'::text) = (p.id)::text)))))))) referencing) refs);

-- Name: protocol_versions; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.protocol_versions (
    protocol_id uuid NOT NULL,
    version integer NOT NULL,
    name character varying(200) NOT NULL,
    medium character varying(4) NOT NULL,
    active_low boolean NOT NULL,
    body jsonb NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    restored_from integer,
    CONSTRAINT protocol_versions_restored_from_check CHECK (((restored_from IS NULL) OR (restored_from > 0))),
    CONSTRAINT protocol_versions_version_check CHECK ((version >= 1))
);

-- Name: protocol_version_rows; Type: VIEW; Schema: public; Owner: -

CREATE VIEW public.protocol_version_rows AS
 SELECT v.protocol_id,
    v.version,
    v.name,
    v.medium,
    v.active_low,
    v.body,
    v.restored_from,
    v.created_by,
    u.username AS created_by_name,
    ( SELECT count(*) AS count
           FROM public.solutions s
          WHERE (((s.lifecycle)::text <> 'draft'::text) AND (s.protocol_pins @> jsonb_build_array(jsonb_build_object('protocol_id', (v.protocol_id)::text, 'version', v.version))))) AS referenced_by,
    v.created_at
   FROM (public.protocol_versions v
     LEFT JOIN public.users u ON ((u.id = v.created_by)));

-- Name: robot_instances; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.robot_instances (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    model_id uuid NOT NULL,
    serial_number character varying(100) NOT NULL,
    capabilities_override jsonb,
    capability_params_override jsonb,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    seed_pose jsonb,
    organization_id uuid,
    type_swapped_from jsonb
);

-- Name: COLUMN robot_instances.type_swapped_from; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.robot_instances.type_swapped_from IS '{ id, name, at, by } of the model this unit pointed at before its last 「모델 교체」 (ADR-069). NULL = never swapped. Overwritten by the next swap — no undo.';

-- Name: sw_instances; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.sw_instances (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    organization_id uuid,
    host_name character varying(200) NOT NULL,
    host_address character varying(255),
    source character varying(20) DEFAULT 'Manual'::character varying NOT NULL,
    state character varying(20) DEFAULT 'Unknown'::character varying NOT NULL,
    installed_at timestamp with time zone,
    last_seen_at timestamp with time zone,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    robot_instance_id uuid,
    equipment_id uuid,
    artifact_id uuid NOT NULL,
    host_kind character varying(20),
    agent_id character varying(64),
    agent_instance_id uuid,
    host_info jsonb,
    host_info_revision character varying(64),
    host_info_seen_at timestamp with time zone,
    restart_policy character varying(30) DEFAULT 'on_failure'::character varying NOT NULL,
    enrolled_at timestamp with time zone,
    solution_host boolean DEFAULT false NOT NULL,
    held_by_server character varying(200),
    clock_management character varying(12) DEFAULT 'solution'::character varying NOT NULL,
    time_role jsonb,
    time_role_error text,
    time_synced boolean,
    time_source character varying(200),
    time_checked_at timestamp with time zone,
    agent_owner_token text,
    service_url text,
    console_url text,
    autostart_enabled boolean,
    autostart_delay_secs integer,
    autostart_order integer,
    autostart_after_agent_restart boolean,
    CONSTRAINT sw_instances_agent_not_self CHECK (((agent_instance_id IS NULL) OR (agent_instance_id <> id))),
    CONSTRAINT sw_instances_autostart_delay_secs_check CHECK (((autostart_delay_secs >= 0) AND (autostart_delay_secs <= 3600))),
    CONSTRAINT sw_instances_autostart_order_check CHECK (((autostart_order >= 0) AND (autostart_order <= 9999))),
    CONSTRAINT sw_instances_clock_management_check CHECK (((clock_management)::text = ANY ((ARRAY['solution'::character varying, 'site_it'::character varying])::text[]))),
    CONSTRAINT sw_instances_host_info_only_on_agents CHECK (((host_info IS NULL) OR (agent_id IS NOT NULL))),
    CONSTRAINT sw_instances_host_kind_check CHECK (((host_kind IS NULL) OR ((host_kind)::text = ANY ((ARRAY['Server'::character varying, 'Robot'::character varying, 'Equipment'::character varying])::text[])))),
    CONSTRAINT sw_instances_inherited_org_is_empty CHECK (((agent_instance_id IS NULL) OR (organization_id IS NULL))),
    CONSTRAINT sw_instances_kind_matches_binding CHECK ((((robot_instance_id IS NULL) OR ((host_kind)::text = 'Robot'::text)) AND ((equipment_id IS NULL) OR ((host_kind)::text = 'Equipment'::text)))),
    CONSTRAINT sw_instances_one_machine CHECK ((num_nonnulls(robot_instance_id, equipment_id) <= 1)),
    CONSTRAINT sw_instances_restart_policy_check CHECK (((restart_policy)::text = ANY ((ARRAY['off'::character varying, 'on_failure'::character varying, 'on_failure_rollback'::character varying])::text[]))),
    CONSTRAINT sw_instances_source_check CHECK (((source)::text = ANY ((ARRAY['Manual'::character varying, 'Discovered'::character varying])::text[]))),
    CONSTRAINT sw_instances_state_check CHECK (((state)::text = ANY ((ARRAY['Unknown'::character varying, 'Running'::character varying, 'Stopped'::character varying, 'Unresponsive'::character varying, 'Unreachable'::character varying, 'CrashLoop'::character varying])::text[])))
);

-- Name: COLUMN sw_instances.host_info; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.sw_instances.host_info IS 'GetHostInfo 응답 원문 (TASK-167 ③-b). 정체를 잃은 호스트를 알아보는 재료 — 감독자 행에만 붙는다.';

-- Name: COLUMN sw_instances.host_info_revision; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.sw_instances.host_info_revision IS '위 값의 짧은 해시. agent 가 만들고, 바뀌면 다시 당긴다.';

-- Name: sw_packages; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.sw_packages (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    name character varying(200) NOT NULL,
    target_device_type character varying(100) NOT NULL,
    description text,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    manufacturer_id uuid,
    autostart_enabled boolean DEFAULT false NOT NULL,
    autostart_delay_secs integer DEFAULT 0 NOT NULL,
    autostart_order integer DEFAULT 0 NOT NULL,
    autostart_after_agent_restart boolean DEFAULT false NOT NULL,
    CONSTRAINT sw_packages_autostart_delay_secs_check CHECK (((autostart_delay_secs >= 0) AND (autostart_delay_secs <= 3600))),
    CONSTRAINT sw_packages_autostart_order_check CHECK (((autostart_order >= 0) AND (autostart_order <= 9999)))
);

-- Name: sw_release_artifacts; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.sw_release_artifacts (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    release_id uuid NOT NULL,
    os character varying(20) NOT NULL,
    package_hash character varying(64) NOT NULL,
    signature character varying(128) NOT NULL,
    file_size_bytes bigint,
    storage_path character varying(500) NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT sw_release_artifacts_os_check CHECK (((os)::text = ANY ((ARRAY['linux'::character varying, 'windows'::character varying, 'macos'::character varying])::text[])))
);

-- Name: sw_releases; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.sw_releases (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    version character varying(50) NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    package_id uuid NOT NULL
);

-- Name: sw_instances_list; Type: VIEW; Schema: public; Owner: -

CREATE VIEW public.sw_instances_list AS
 SELECT i.id,
    i.artifact_id,
    COALESCE(ag.organization_id, i.organization_id) AS organization_id,
    (i.agent_instance_id IS NOT NULL) AS organization_inherited,
    i.agent_instance_id,
    i.host_name,
    i.host_address,
    i.host_kind,
    i.agent_id,
    i.source,
    i.state,
    i.installed_at,
    i.last_seen_at,
    i.created_at,
    i.updated_at,
    i.robot_instance_id,
    i.equipment_id,
    a.release_id,
    a.os,
    a.package_hash,
    r.package_id,
    p.name AS package_name,
    r.version AS release_version,
    p.target_device_type,
    p.manufacturer_id AS package_manufacturer_id,
    COALESCE(ago.name, o.name) AS organization_name,
    rb.serial_number AS robot_serial_number,
    e.name AS equipment_name,
    i.restart_policy,
    i.service_url,
    i.console_url,
        CASE
            WHEN (i.agent_instance_id IS NOT NULL) THEN jsonb_build_object('enabled', COALESCE(i.autostart_enabled, p.autostart_enabled), 'start_delay_secs', COALESCE(i.autostart_delay_secs, p.autostart_delay_secs), 'start_order', COALESCE(i.autostart_order, p.autostart_order), 'after_agent_restart', COALESCE(i.autostart_after_agent_restart, p.autostart_after_agent_restart))
            ELSE NULL::jsonb
        END AS autostart,
    array_remove(ARRAY[
        CASE
            WHEN (i.autostart_enabled IS NOT NULL) THEN 'enabled'::text
            ELSE NULL::text
        END,
        CASE
            WHEN (i.autostart_delay_secs IS NOT NULL) THEN 'start_delay_secs'::text
            ELSE NULL::text
        END,
        CASE
            WHEN (i.autostart_order IS NOT NULL) THEN 'start_order'::text
            ELSE NULL::text
        END,
        CASE
            WHEN (i.autostart_after_agent_restart IS NOT NULL) THEN 'after_agent_restart'::text
            ELSE NULL::text
        END], NULL::text) AS autostart_overridden
   FROM ((((((((public.sw_instances i
     JOIN public.sw_release_artifacts a ON ((a.id = i.artifact_id)))
     JOIN public.sw_releases r ON ((r.id = a.release_id)))
     JOIN public.sw_packages p ON ((p.id = r.package_id)))
     LEFT JOIN public.sw_instances ag ON ((ag.id = i.agent_instance_id)))
     LEFT JOIN public.organizations ago ON ((ago.id = ag.organization_id)))
     LEFT JOIN public.organizations o ON ((o.id = i.organization_id)))
     LEFT JOIN public.robot_instances rb ON ((rb.id = i.robot_instance_id)))
     LEFT JOIN public.equipments e ON ((e.id = i.equipment_id)));

-- Name: robot_instance_rows; Type: VIEW; Schema: public; Owner: -

CREATE VIEW public.robot_instance_rows AS
 SELECT id,
    model_id,
    serial_number,
    capabilities_override,
    capability_params_override,
    seed_pose,
    organization_id,
    COALESCE(( SELECT jsonb_agg(jsonb_build_object('solution_id', s.id, 'solution_name', s.name, 'lifecycle', s.lifecycle) ORDER BY s.lifecycle, s.name) AS jsonb_agg
           FROM public.solutions s
          WHERE (s.robot_assignments @> jsonb_build_array(jsonb_build_object('instances', jsonb_build_array((r.id)::text))))), '[]'::jsonb) AS placements,
    COALESCE(( SELECT jsonb_agg(jsonb_build_object('package_name', l.package_name, 'version', l.release_version, 'state', l.state) ORDER BY l.package_name) AS jsonb_agg
           FROM public.sw_instances_list l
          WHERE (l.robot_instance_id = r.id)), '[]'::jsonb) AS software,
    created_at,
    updated_at,
    type_swapped_from
   FROM public.robot_instances r;

-- Name: robot_model_payload_limits; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.robot_model_payload_limits (
    robot_model_id uuid NOT NULL,
    payload_id uuid NOT NULL,
    drive_limits jsonb NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL
);

-- Name: TABLE robot_model_payload_limits; Type: COMMENT; Schema: public; Owner: -

COMMENT ON TABLE public.robot_model_payload_limits IS 'A robot model''s own limits and bands for one payload (ADR-099 D2): stand above the payload''s pinned numbers and tags, and replace gross-mass scaling on the axes they set.';

-- Name: robot_models; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.robot_models (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    name character varying(200) NOT NULL,
    robot_type character varying(30),
    capabilities jsonb DEFAULT '[]'::jsonb NOT NULL,
    capability_params jsonb DEFAULT '{}'::jsonb NOT NULL,
    kinematics_model character varying(30),
    localization_strategy character varying(30),
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    manufacturer_id uuid,
    width_mm integer,
    depth_mm integer,
    height_mm integer,
    max_payload_kg double precision,
    battery character varying(100),
    comm character varying(100),
    robot_kind character varying(20) DEFAULT 'amr'::character varying NOT NULL,
    payload_slots jsonb DEFAULT '{"cols": 0, "rows": 0, "cells": [], "levels": 0}'::jsonb NOT NULL,
    reach_mm integer,
    drive character varying(40),
    multi_load boolean DEFAULT false NOT NULL,
    is_system boolean DEFAULT false NOT NULL,
    serial_prefix character varying(40),
    turning_radius_mm integer,
    runtime_min integer,
    charge_time_min integer,
    path_deviation_mm integer,
    heading_deviation_deg integer,
    curve_radius_floor_mm integer DEFAULT 50 NOT NULL,
    drive_profile jsonb DEFAULT '{}'::jsonb NOT NULL,
    body_mass_kg double precision,
    support_width_mm integer,
    deck_height_mm integer,
    body_cog_height_mm integer,
    stability_margin double precision,
    CONSTRAINT robot_models_body_cog_height_mm_check CHECK (((body_cog_height_mm IS NULL) OR (body_cog_height_mm > 0))),
    CONSTRAINT robot_models_body_mass_kg_check CHECK (((body_mass_kg IS NULL) OR (body_mass_kg > (0)::double precision))),
    CONSTRAINT robot_models_charge_time_min_check CHECK (((charge_time_min IS NULL) OR (charge_time_min > 0))),
    CONSTRAINT robot_models_curve_radius_floor_mm_check CHECK ((curve_radius_floor_mm > 0)),
    CONSTRAINT robot_models_deck_height_mm_check CHECK (((deck_height_mm IS NULL) OR (deck_height_mm >= 0))),
    CONSTRAINT robot_models_depth_mm_check CHECK (((depth_mm IS NULL) OR (depth_mm > 0))),
    CONSTRAINT robot_models_heading_deviation_deg_check CHECK (((heading_deviation_deg IS NULL) OR ((heading_deviation_deg >= 1) AND (heading_deviation_deg <= 180)))),
    CONSTRAINT robot_models_height_mm_check CHECK (((height_mm IS NULL) OR (height_mm > 0))),
    CONSTRAINT robot_models_max_payload_kg_check CHECK (((max_payload_kg IS NULL) OR (max_payload_kg >= (0)::double precision))),
    CONSTRAINT robot_models_path_deviation_mm_check CHECK (((path_deviation_mm IS NULL) OR (path_deviation_mm > 0))),
    CONSTRAINT robot_models_reach_mm_check CHECK (((reach_mm IS NULL) OR (reach_mm > 0))),
    CONSTRAINT robot_models_robot_kind_check CHECK (((robot_kind)::text = ANY ((ARRAY['agv'::character varying, 'amr'::character varying, 'forklift'::character varying, 'cobot'::character varying, 'manipulator'::character varying, 'humanoid'::character varying, 'quadruped'::character varying])::text[]))),
    CONSTRAINT robot_models_runtime_min_check CHECK (((runtime_min IS NULL) OR (runtime_min > 0))),
    CONSTRAINT robot_models_stability_margin_check CHECK (((stability_margin IS NULL) OR ((stability_margin > (0)::double precision) AND (stability_margin <= (1)::double precision)))),
    CONSTRAINT robot_models_support_width_mm_check CHECK (((support_width_mm IS NULL) OR (support_width_mm > 0))),
    CONSTRAINT robot_models_turning_radius_mm_check CHECK (((turning_radius_mm IS NULL) OR (turning_radius_mm > 0))),
    CONSTRAINT robot_models_width_mm_check CHECK (((width_mm IS NULL) OR (width_mm > 0)))
);

-- Name: COLUMN robot_models.robot_kind; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.robot_models.robot_kind IS 'One of seven (0056): agv · amr · forklift (mobile) · cobot · manipulator (fixed) · humanoid · quadruped. The family decides the instance fields (seed pose vs install pose) and the drive options.';

-- Name: COLUMN robot_models.drive; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.robot_models.drive IS 'Drive type from the kind''s allowed set (D2): mobile = differential · steering · mecanum · omni, humanoid = bipedal, quadruped = quadrupedal; NULL for fixed kinds.';

-- Name: COLUMN robot_models.multi_load; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.robot_models.multi_load IS 'Carries more than one payload at a time. Off = payload_slots holds at most one cell.';

-- Name: COLUMN robot_models.is_system; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.robot_models.is_system IS 'Seeded generic model ("vendor not decided yet", ADR-069): undeletable; a unit on a real model is not swapped back to one. No seed rows yet — the set of generic robots is still to be decided.';

-- Name: COLUMN robot_models.serial_prefix; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.robot_models.serial_prefix IS 'Serial prefix for units of this model (D6). NULL = the solution-wide default (solution_settings batch.default_prefix.robot). Prefill order: model > setting.';

-- Name: COLUMN robot_models.turning_radius_mm; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.robot_models.turning_radius_mm IS 'Minimum turning radius, mm — steering drives only (TASK-165 S2). NULL = not entered.';

-- Name: COLUMN robot_models.runtime_min; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.robot_models.runtime_min IS 'Working time on a full battery, minutes (TASK-165 S4). NULL = not entered.';

-- Name: COLUMN robot_models.charge_time_min; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.robot_models.charge_time_min IS 'Time to fill an empty battery, minutes (TASK-165 S4). NULL = not entered.';

-- Name: COLUMN robot_models.path_deviation_mm; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.robot_models.path_deviation_mm IS 'Farthest a driving robot may be from its leg''s line, mm (TASK-222 S8). NULL = not entered.';

-- Name: COLUMN robot_models.heading_deviation_deg; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.robot_models.heading_deviation_deg IS 'Largest heading error on a leg that holds a heading, degrees (TASK-222 S8). NULL = not entered.';

-- Name: COLUMN robot_models.curve_radius_floor_mm; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.robot_models.curve_radius_floor_mm IS 'Tightest radius a curved link may bend to for this model, mm. 50 unless set.';

-- Name: COLUMN robot_models.drive_profile; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.robot_models.drive_profile IS 'The site''s tuned empty profile, per axis (ADR-099 D9): a motion-kernel `Axes`. Absent axis = the hardware''s.';

-- Name: COLUMN robot_models.body_mass_kg; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.robot_models.body_mass_kg IS 'Mass without a load, kg. Gross-mass scaling is left out while NULL.';

-- Name: COLUMN robot_models.support_width_mm; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.robot_models.support_width_mm IS 'Track between the outermost supporting wheels, mm (tipping).';

-- Name: COLUMN robot_models.deck_height_mm; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.robot_models.deck_height_mm IS 'Height of the surface a load sits on, mm (tipping).';

-- Name: COLUMN robot_models.body_cog_height_mm; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.robot_models.body_cog_height_mm IS 'Height of the empty body''s centre of gravity, mm (tipping).';

-- Name: COLUMN robot_models.stability_margin; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.robot_models.stability_margin IS 'Share of the theoretical tipping and sliding limits to drive by, in (0, 1]. NULL = the motion kernel''s default.';

-- Name: robot_model_rows; Type: VIEW; Schema: public; Owner: -

CREATE VIEW public.robot_model_rows AS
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
          WHERE ((a.value ->> 'model_id'::text) = (m.id)::text)) AS solution_count
   FROM public.robot_models m;

-- Name: VIEW robot_model_rows; Type: COMMENT; Schema: public; Owner: -

COMMENT ON VIEW public.robot_model_rows IS 'TASK-188: `robot_models` plus `instance_count` and `solution_count` (rosters naming the model). List, get and the delete refusal read this; writes go to `robot_models`.';

-- Name: simulation_jobs; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.simulation_jobs (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    solution_id uuid NOT NULL,
    name character varying(200) NOT NULL,
    active boolean DEFAULT false NOT NULL,
    rate double precision DEFAULT 1.0 NOT NULL,
    seed bigint DEFAULT 1 NOT NULL,
    cancel_rate double precision DEFAULT 0.0 NOT NULL,
    version integer DEFAULT 1 NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT simulation_jobs_cancel_rate_range CHECK (((cancel_rate >= (0)::double precision) AND (cancel_rate <= (1)::double precision))),
    CONSTRAINT simulation_jobs_rate_positive CHECK ((rate > (0)::double precision)),
    CONSTRAINT simulation_jobs_seed_non_negative CHECK ((seed >= 0))
);

-- Name: simulation_reservations; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.simulation_reservations (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    job_id uuid NOT NULL,
    name character varying(200) NOT NULL,
    origin character varying(200) NOT NULL,
    destination character varying(200) NOT NULL,
    payload_type character varying(200) NOT NULL,
    period_secs bigint NOT NULL,
    jitter_secs bigint DEFAULT 0 NOT NULL,
    priority integer DEFAULT 0 NOT NULL,
    limit_count bigint,
    paused boolean DEFAULT false NOT NULL,
    extra_json jsonb,
    steps jsonb DEFAULT '[]'::jsonb NOT NULL,
    "position" integer DEFAULT 0 NOT NULL,
    version integer DEFAULT 1 NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT simulation_reservations_jitter_non_negative CHECK ((jitter_secs >= 0)),
    CONSTRAINT simulation_reservations_limit_non_negative CHECK (((limit_count IS NULL) OR (limit_count >= 0))),
    CONSTRAINT simulation_reservations_period_positive CHECK ((period_secs > 0)),
    CONSTRAINT simulation_reservations_priority_non_negative CHECK ((priority >= 0))
);

-- Name: solution_override_delivery; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.solution_override_delivery (
    solution_id uuid NOT NULL,
    generation bigint DEFAULT 0 NOT NULL,
    delivered bigint DEFAULT 0 NOT NULL,
    failure character varying(20),
    attempted_at timestamp with time zone,
    CONSTRAINT solution_override_delivery_failure_known CHECK (((failure IS NULL) OR ((failure)::text = ANY ((ARRAY['unreachable'::character varying, 'refused'::character varying, 'no_fleet'::character varying])::text[]))))
);

-- Name: solution_overrides; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.solution_overrides (
    solution_id uuid NOT NULL,
    kind character varying(20) NOT NULL,
    object_id character varying(200) NOT NULL,
    enabled boolean NOT NULL,
    reason text,
    changed_by uuid,
    changed_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT solution_overrides_kind_known CHECK (((kind)::text = ANY ((ARRAY['zone'::character varying, 'node'::character varying, 'link'::character varying, 'port'::character varying, 'equipment'::character varying, 'robot'::character varying])::text[])))
);

-- Name: TABLE solution_overrides; Type: COMMENT; Schema: public; Owner: -

COMMENT ON TABLE public.solution_overrides IS 'ADR-068: the live layer of `enabled`. Effective value = this row if present, else the design value from the world pack. Deleting a row returns the object to its design value.';

-- Name: COLUMN solution_overrides.object_id; Type: COMMENT; Schema: public; Owner: -

COMMENT ON COLUMN public.solution_overrides.object_id IS 'Overlay object id (editor-minted UUID), composite port id (`{item}-{port}`), or robot instance id.';

-- Name: solution_rows; Type: VIEW; Schema: public; Owner: -

CREATE VIEW public.solution_rows AS
 SELECT s.id,
    s.name,
    s.map_id,
    s.map_version_id,
    s.world_pack_hash,
    s.robot_assignments,
    s.policy_json,
    s.sw_package_ids,
    s.sw_release_pins,
    s.state,
    s.lifecycle,
    s.environment_profile,
    s.organization_id,
    s.protocol_pins,
    s.work_instruction_pins,
    s.job_template_pins,
    s.work_instruction_ids,
    s.job_template_ids,
    s.payload_ids,
    s.sim_order_sw_instance_id,
    s.sim_robot_sw_instance_id,
    s.fleet_sw_instance_id,
    s.fleet_backup_sw_instance_id,
    s.gate_waivers,
    s.created_at,
    s.updated_at,
    s.version,
    m.name AS map_name,
    pinned.version_no AS map_version_no,
    latest.version_no AS map_latest_version_no
   FROM (((public.solutions s
     JOIN public.maps m ON ((m.id = s.map_id)))
     LEFT JOIN public.map_versions pinned ON ((pinned.id = s.map_version_id)))
     CROSS JOIN LATERAL ( SELECT max(v.version_no) AS version_no
           FROM public.map_versions v
          WHERE (v.map_id = s.map_id)) latest);

-- Name: solution_settings; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.solution_settings (
    key character varying(100) NOT NULL,
    value jsonb NOT NULL,
    updated_by uuid,
    updated_at timestamp with time zone DEFAULT now() NOT NULL
);

-- Name: sw_packages_list; Type: VIEW; Schema: public; Owner: -

CREATE VIEW public.sw_packages_list AS
 SELECT p.id,
    p.name,
    p.target_device_type,
    p.description,
    p.manufacturer_id,
    mo.name AS manufacturer_name,
    p.created_at,
    p.updated_at,
    ( SELECT count(*) AS count
           FROM public.sw_releases r
          WHERE (r.package_id = p.id)) AS release_count,
    ( SELECT r.version
           FROM public.sw_releases r
          WHERE (r.package_id = p.id)
          ORDER BY r.created_at DESC, r.version DESC
         LIMIT 1) AS latest_version,
    ( SELECT count(*) AS count
           FROM ((public.sw_instances i
             JOIN public.sw_release_artifacts a ON ((a.id = i.artifact_id)))
             JOIN public.sw_releases r ON ((r.id = a.release_id)))
          WHERE (r.package_id = p.id)) AS instance_count,
    ( SELECT COALESCE(string_agg(DISTINCT (a.os)::text, ','::text ORDER BY (a.os)::text), ''::text) AS "coalesce"
           FROM (public.sw_release_artifacts a
             JOIN public.sw_releases r ON ((r.id = a.release_id)))
          WHERE (r.package_id = p.id)) AS os_list,
    jsonb_build_object('enabled', p.autostart_enabled, 'start_delay_secs', p.autostart_delay_secs, 'start_order', p.autostart_order, 'after_agent_restart', p.autostart_after_agent_restart) AS autostart
   FROM (public.sw_packages p
     LEFT JOIN public.organizations mo ON ((mo.id = p.manufacturer_id)));

-- Name: sw_releases_list; Type: VIEW; Schema: public; Owner: -

CREATE VIEW public.sw_releases_list AS
 SELECT r.id,
    r.package_id,
    r.version,
    r.created_at,
    p.name AS package_name,
    p.target_device_type,
    count(a.id) AS artifact_count,
    COALESCE(string_agg((a.os)::text, ','::text ORDER BY (a.os)::text), ''::text) AS os_list,
    (COALESCE(sum(a.file_size_bytes), (0)::numeric))::bigint AS total_size_bytes
   FROM ((public.sw_releases r
     JOIN public.sw_packages p ON ((p.id = r.package_id)))
     LEFT JOIN public.sw_release_artifacts a ON ((a.release_id = r.id)))
  GROUP BY r.id, r.package_id, r.version, r.created_at, p.name, p.target_device_type;

-- Name: sw_update_signals; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.sw_update_signals (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    robot_serial text NOT NULL,
    robot_instance_id uuid NOT NULL,
    release_id text NOT NULL,
    signaled_at timestamp with time zone DEFAULT now() NOT NULL,
    status text DEFAULT 'pending'::text NOT NULL,
    failure_reason text,
    attempted_at timestamp with time zone,
    completed_at timestamp with time zone,
    fleet_reported_at timestamp with time zone,
    hold_ticket uuid,
    CONSTRAINT sw_update_signals_status CHECK ((status = ANY (ARRAY['pending'::text, 'installing'::text, 'installed'::text, 'failed'::text, 'cancelled'::text])))
);

-- Name: TABLE sw_update_signals; Type: COMMENT; Schema: public; Owner: -

COMMENT ON TABLE public.sw_update_signals IS 'Fleet→Solution 업데이트 준비 신호의 감사 로그 (TASK-064 ④-c-①). 방향만 세운다 — 설치는 ④-c-②.';

-- Name: sw_update_signals_list; Type: VIEW; Schema: public; Owner: -

CREATE VIEW public.sw_update_signals_list AS
 SELECT s.id,
    s.robot_serial,
    s.robot_instance_id,
    s.release_id,
    p.name AS package_name,
    r.version AS release_version,
    s.status,
    s.failure_reason,
    s.signaled_at,
    s.attempted_at,
    s.completed_at,
    s.fleet_reported_at,
    s.signaled_at AS created_at
   FROM ((public.sw_update_signals s
     LEFT JOIN public.sw_releases r ON (((r.id)::text = lower(btrim(s.release_id)))))
     LEFT JOIN public.sw_packages p ON ((p.id = r.package_id)));

-- Name: work_instruction_packs; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.work_instruction_packs (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    name character varying(200) NOT NULL,
    pack_hash character varying(64) NOT NULL,
    zone_binding jsonb,
    pack_data bytea,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    organization_id uuid,
    version integer DEFAULT 1 NOT NULL
);

-- Name: work_instruction_rows; Type: VIEW; Schema: public; Owner: -

CREATE VIEW public.work_instruction_rows AS
 SELECT p.id,
    p.name,
    p.pack_hash,
    p.version,
    p.zone_binding,
    p.organization_id,
    refs.total AS referenced_by_count,
    refs.live AS referenced_by_live,
    refs.draft AS referenced_by_draft,
    p.created_at,
    p.updated_at
   FROM (public.work_instruction_packs p
     CROSS JOIN LATERAL ( SELECT count(*) AS total,
            count(*) FILTER (WHERE ((s.lifecycle)::text <> 'draft'::text)) AS live,
            count(*) FILTER (WHERE ((s.lifecycle)::text = 'draft'::text)) AS draft
           FROM public.solutions s
          WHERE ((s.work_instruction_pins @> jsonb_build_array(jsonb_build_object('pack_id', (p.id)::text))) OR (s.work_instruction_ids @> jsonb_build_array((p.id)::text)))) refs);

-- Name: work_instruction_versions; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.work_instruction_versions (
    pack_id uuid NOT NULL,
    version integer NOT NULL,
    name character varying(200) NOT NULL,
    pack_hash character varying(64) NOT NULL,
    steps jsonb DEFAULT '[]'::jsonb NOT NULL,
    zone_binding jsonb,
    created_by uuid,
    restored_from integer,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    CONSTRAINT work_instruction_versions_restored_from_check CHECK (((restored_from IS NULL) OR (restored_from > 0))),
    CONSTRAINT work_instruction_versions_version_check CHECK ((version >= 1))
);

-- Name: work_instruction_version_rows; Type: VIEW; Schema: public; Owner: -

CREATE VIEW public.work_instruction_version_rows AS
 SELECT v.pack_id,
    v.version,
    v.name,
    v.pack_hash,
    v.steps,
    v.zone_binding,
    v.restored_from,
    v.created_by,
    u.username AS created_by_name,
    ( SELECT count(*) AS count
           FROM public.solutions s
          WHERE (((s.lifecycle)::text <> 'draft'::text) AND (s.work_instruction_pins @> jsonb_build_array(jsonb_build_object('pack_id', (v.pack_id)::text, 'version', v.version))))) AS referenced_by,
    v.created_at
   FROM (public.work_instruction_versions v
     LEFT JOIN public.users u ON ((u.id = v.created_by)));

-- Name: world_packs; Type: TABLE; Schema: public; Owner: -

CREATE TABLE public.world_packs (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    map_id uuid NOT NULL,
    world_pack_hash character varying(64) NOT NULL,
    manifest jsonb NOT NULL,
    world_ir jsonb NOT NULL,
    meta_mapping jsonb,
    pack_data bytea,
    created_at timestamp with time zone DEFAULT now() NOT NULL
);

-- Name: audit_log id; Type: DEFAULT; Schema: public; Owner: -

ALTER TABLE ONLY public.audit_log ALTER COLUMN id SET DEFAULT nextval('public.audit_log_id_seq'::regclass);

-- Name: fleet_pair_events id; Type: DEFAULT; Schema: public; Owner: -

ALTER TABLE ONLY public.fleet_pair_events ALTER COLUMN id SET DEFAULT nextval('public.fleet_pair_events_id_seq'::regclass);

-- Name: audit_log audit_log_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.audit_log
    ADD CONSTRAINT audit_log_pkey PRIMARY KEY (id);

-- Name: clock_sync_results clock_sync_results_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.clock_sync_results
    ADD CONSTRAINT clock_sync_results_pkey PRIMARY KEY (run_id, instance_id);

-- Name: clock_sync_runs clock_sync_runs_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.clock_sync_runs
    ADD CONSTRAINT clock_sync_runs_pkey PRIMARY KEY (id);

-- Name: equipment_types equipment_types_name_key; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.equipment_types
    ADD CONSTRAINT equipment_types_name_key UNIQUE (name);

-- Name: equipment_types equipment_types_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.equipment_types
    ADD CONSTRAINT equipment_types_pkey PRIMARY KEY (id);

-- Name: equipments equipments_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.equipments
    ADD CONSTRAINT equipments_pkey PRIMARY KEY (id);

-- Name: fleet_pair_events fleet_pair_events_pair_id_generation_host_kind_key; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.fleet_pair_events
    ADD CONSTRAINT fleet_pair_events_pair_id_generation_host_kind_key UNIQUE (pair_id, generation, host, kind);

-- Name: fleet_pair_events fleet_pair_events_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.fleet_pair_events
    ADD CONSTRAINT fleet_pair_events_pkey PRIMARY KEY (id);

-- Name: fleet_pairs fleet_pairs_backup_install_id_key; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.fleet_pairs
    ADD CONSTRAINT fleet_pairs_backup_install_id_key UNIQUE (backup_install_id);

-- Name: fleet_pairs fleet_pairs_main_install_id_key; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.fleet_pairs
    ADD CONSTRAINT fleet_pairs_main_install_id_key UNIQUE (main_install_id);

-- Name: fleet_pairs fleet_pairs_name_key; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.fleet_pairs
    ADD CONSTRAINT fleet_pairs_name_key UNIQUE (name);

-- Name: fleet_pairs fleet_pairs_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.fleet_pairs
    ADD CONSTRAINT fleet_pairs_pkey PRIMARY KEY (id);

-- Name: fleet_pairs fleet_pairs_two_hosts; Type: CHECK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE public.fleet_pairs
    ADD CONSTRAINT fleet_pairs_two_hosts CHECK ((lower((main_host)::text) <> lower((backup_host)::text))) NOT VALID;

-- Name: fleet_sessions fleet_sessions_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.fleet_sessions
    ADD CONSTRAINT fleet_sessions_pkey PRIMARY KEY (solution_id);

-- Name: host_clock_readings host_clock_readings_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.host_clock_readings
    ADD CONSTRAINT host_clock_readings_pkey PRIMARY KEY (instance_id);

-- Name: instruction_steps instruction_steps_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.instruction_steps
    ADD CONSTRAINT instruction_steps_pkey PRIMARY KEY (id);

-- Name: job_template_versions job_template_versions_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.job_template_versions
    ADD CONSTRAINT job_template_versions_pkey PRIMARY KEY (template_id, version);

-- Name: job_templates job_templates_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.job_templates
    ADD CONSTRAINT job_templates_pkey PRIMARY KEY (id);

-- Name: maps layouts_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.maps
    ADD CONSTRAINT layouts_pkey PRIMARY KEY (id);

-- Name: map_version_jobs map_version_jobs_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.map_version_jobs
    ADD CONSTRAINT map_version_jobs_pkey PRIMARY KEY (id);

-- Name: map_versions map_versions_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.map_versions
    ADD CONSTRAINT map_versions_pkey PRIMARY KEY (id);

-- Name: organizations organizations_code_key; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.organizations
    ADD CONSTRAINT organizations_code_key UNIQUE (code);

-- Name: organizations organizations_name_unique; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.organizations
    ADD CONSTRAINT organizations_name_unique UNIQUE (name);

-- Name: organizations organizations_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.organizations
    ADD CONSTRAINT organizations_pkey PRIMARY KEY (id);

-- Name: overlays overlays_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.overlays
    ADD CONSTRAINT overlays_pkey PRIMARY KEY (id);

-- Name: overlays overlays_solution_id_key; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.overlays
    ADD CONSTRAINT overlays_solution_id_key UNIQUE (solution_id);

-- Name: payload_instances payload_instances_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.payload_instances
    ADD CONSTRAINT payload_instances_pkey PRIMARY KEY (id);

-- Name: payload_tag_links payload_tag_links_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.payload_tag_links
    ADD CONSTRAINT payload_tag_links_pkey PRIMARY KEY (payload_id, tag_id);

-- Name: payload_tags payload_tags_name_key; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.payload_tags
    ADD CONSTRAINT payload_tags_name_key UNIQUE (name);

-- Name: payload_tags payload_tags_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.payload_tags
    ADD CONSTRAINT payload_tags_pkey PRIMARY KEY (id);

-- Name: payloads payloads_name_unique; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.payloads
    ADD CONSTRAINT payloads_name_unique UNIQUE (name);

-- Name: payloads payloads_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.payloads
    ADD CONSTRAINT payloads_pkey PRIMARY KEY (id);

-- Name: promotion_gates promotion_gates_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.promotion_gates
    ADD CONSTRAINT promotion_gates_pkey PRIMARY KEY (id);

-- Name: protocol_versions protocol_versions_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.protocol_versions
    ADD CONSTRAINT protocol_versions_pkey PRIMARY KEY (protocol_id, version);

-- Name: protocols protocols_name_per_owner; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.protocols
    ADD CONSTRAINT protocols_name_per_owner UNIQUE NULLS NOT DISTINCT (organization_id, name);

-- Name: protocols protocols_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.protocols
    ADD CONSTRAINT protocols_pkey PRIMARY KEY (id);

-- Name: robot_instances robot_instances_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.robot_instances
    ADD CONSTRAINT robot_instances_pkey PRIMARY KEY (id);

-- Name: robot_model_payload_limits robot_model_payload_limits_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.robot_model_payload_limits
    ADD CONSTRAINT robot_model_payload_limits_pkey PRIMARY KEY (robot_model_id, payload_id);

-- Name: robot_models robot_models_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.robot_models
    ADD CONSTRAINT robot_models_pkey PRIMARY KEY (id);

-- Name: simulation_jobs simulation_jobs_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.simulation_jobs
    ADD CONSTRAINT simulation_jobs_pkey PRIMARY KEY (id);

-- Name: simulation_reservations simulation_reservations_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.simulation_reservations
    ADD CONSTRAINT simulation_reservations_pkey PRIMARY KEY (id);

-- Name: solution_override_delivery solution_override_delivery_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.solution_override_delivery
    ADD CONSTRAINT solution_override_delivery_pkey PRIMARY KEY (solution_id);

-- Name: solution_overrides solution_overrides_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.solution_overrides
    ADD CONSTRAINT solution_overrides_pkey PRIMARY KEY (solution_id, kind, object_id);

-- Name: solution_settings solution_settings_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.solution_settings
    ADD CONSTRAINT solution_settings_pkey PRIMARY KEY (key);

-- Name: solutions solutions_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.solutions
    ADD CONSTRAINT solutions_pkey PRIMARY KEY (id);

-- Name: sw_instances sw_instances_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.sw_instances
    ADD CONSTRAINT sw_instances_pkey PRIMARY KEY (id);

-- Name: sw_releases sw_packages_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.sw_releases
    ADD CONSTRAINT sw_packages_pkey PRIMARY KEY (id);

-- Name: sw_packages sw_packages_pkey1; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.sw_packages
    ADD CONSTRAINT sw_packages_pkey1 PRIMARY KEY (id);

-- Name: sw_release_artifacts sw_release_artifacts_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.sw_release_artifacts
    ADD CONSTRAINT sw_release_artifacts_pkey PRIMARY KEY (id);

-- Name: sw_update_signals sw_update_signals_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.sw_update_signals
    ADD CONSTRAINT sw_update_signals_pkey PRIMARY KEY (id);

-- Name: users users_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.users
    ADD CONSTRAINT users_pkey PRIMARY KEY (id);

-- Name: work_instruction_packs work_instruction_packs_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.work_instruction_packs
    ADD CONSTRAINT work_instruction_packs_pkey PRIMARY KEY (id);

-- Name: work_instruction_versions work_instruction_versions_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.work_instruction_versions
    ADD CONSTRAINT work_instruction_versions_pkey PRIMARY KEY (pack_id, version);

-- Name: world_packs world_packs_pkey; Type: CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.world_packs
    ADD CONSTRAINT world_packs_pkey PRIMARY KEY (id);

-- Name: fleet_pair_events_unnotified_idx; Type: INDEX; Schema: public; Owner: -

CREATE INDEX fleet_pair_events_unnotified_idx ON public.fleet_pair_events USING btree (pair_id, id) WHERE ((notified_at IS NULL) AND (finished_at IS NOT NULL));

-- Name: idx_audit_log_created; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_audit_log_created ON public.audit_log USING btree (created_at);

-- Name: idx_audit_log_target; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_audit_log_target ON public.audit_log USING btree (target_type, target_id);

-- Name: idx_audit_log_user; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_audit_log_user ON public.audit_log USING btree (user_id);

-- Name: idx_equipment_types_kind; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_equipment_types_kind ON public.equipment_types USING btree (kind);

-- Name: idx_equipment_types_manufacturer; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_equipment_types_manufacturer ON public.equipment_types USING btree (manufacturer_id);

-- Name: idx_equipments_organization; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_equipments_organization ON public.equipments USING btree (organization_id);

-- Name: idx_equipments_type; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_equipments_type ON public.equipments USING btree (type_id);

-- Name: idx_instruction_steps_pack_seq; Type: INDEX; Schema: public; Owner: -

CREATE UNIQUE INDEX idx_instruction_steps_pack_seq ON public.instruction_steps USING btree (pack_id, sequence);

-- Name: idx_job_templates_organization; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_job_templates_organization ON public.job_templates USING btree (organization_id);

-- Name: idx_map_version_jobs_map; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_map_version_jobs_map ON public.map_version_jobs USING btree (map_id);

-- Name: idx_map_version_jobs_status; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_map_version_jobs_status ON public.map_version_jobs USING btree (status);

-- Name: idx_map_versions_content_hash; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_map_versions_content_hash ON public.map_versions USING btree (content_hash);

-- Name: idx_map_versions_map; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_map_versions_map ON public.map_versions USING btree (map_id);

-- Name: idx_map_versions_map_content; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_map_versions_map_content ON public.map_versions USING btree (map_id, content_hash);

-- Name: idx_map_versions_map_no; Type: INDEX; Schema: public; Owner: -

CREATE UNIQUE INDEX idx_map_versions_map_no ON public.map_versions USING btree (map_id, version_no);

-- Name: idx_maps_organization; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_maps_organization ON public.maps USING btree (organization_id);

-- Name: idx_overlays_data_gin; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_overlays_data_gin ON public.overlays USING gin (data jsonb_path_ops);

-- Name: idx_payload_instances_organization; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_payload_instances_organization ON public.payload_instances USING btree (organization_id);

-- Name: idx_payload_instances_payload; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_payload_instances_payload ON public.payload_instances USING btree (payload_id);

-- Name: idx_payload_instances_serial; Type: INDEX; Schema: public; Owner: -

CREATE UNIQUE INDEX idx_payload_instances_serial ON public.payload_instances USING btree (serial_number);

-- Name: idx_payload_instances_zone; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_payload_instances_zone ON public.payload_instances USING btree (last_known_zone_id) WHERE (last_known_zone_id IS NOT NULL);

-- Name: idx_promotion_gates_solution; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_promotion_gates_solution ON public.promotion_gates USING btree (solution_id);

-- Name: idx_protocols_medium; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_protocols_medium ON public.protocols USING btree (medium);

-- Name: idx_protocols_organization; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_protocols_organization ON public.protocols USING btree (organization_id);

-- Name: idx_robot_instances_model; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_robot_instances_model ON public.robot_instances USING btree (model_id);

-- Name: idx_robot_instances_organization; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_robot_instances_organization ON public.robot_instances USING btree (organization_id);

-- Name: idx_robot_instances_serial; Type: INDEX; Schema: public; Owner: -

CREATE UNIQUE INDEX idx_robot_instances_serial ON public.robot_instances USING btree (serial_number);

-- Name: idx_robot_models_manufacturer; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_robot_models_manufacturer ON public.robot_models USING btree (manufacturer_id);

-- Name: idx_solutions_fleet_backup_sw_instance; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_solutions_fleet_backup_sw_instance ON public.solutions USING btree (fleet_backup_sw_instance_id) WHERE (fleet_backup_sw_instance_id IS NOT NULL);

-- Name: idx_solutions_fleet_sw_instance; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_solutions_fleet_sw_instance ON public.solutions USING btree (fleet_sw_instance_id) WHERE (fleet_sw_instance_id IS NOT NULL);

-- Name: idx_solutions_map_version; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_solutions_map_version ON public.solutions USING btree (map_version_id);

-- Name: idx_solutions_organization; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_solutions_organization ON public.solutions USING btree (organization_id);

-- Name: idx_solutions_protocol_pins; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_solutions_protocol_pins ON public.solutions USING gin (protocol_pins);

-- Name: idx_solutions_sim_order_sw_instance; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_solutions_sim_order_sw_instance ON public.solutions USING btree (sim_order_sw_instance_id) WHERE (sim_order_sw_instance_id IS NOT NULL);

-- Name: idx_solutions_sim_robot_sw_instance; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_solutions_sim_robot_sw_instance ON public.solutions USING btree (sim_robot_sw_instance_id) WHERE (sim_robot_sw_instance_id IS NOT NULL);

-- Name: idx_sw_instances_agent_id; Type: INDEX; Schema: public; Owner: -

CREATE UNIQUE INDEX idx_sw_instances_agent_id ON public.sw_instances USING btree (agent_id) WHERE (agent_id IS NOT NULL);

-- Name: idx_sw_instances_agent_instance; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_sw_instances_agent_instance ON public.sw_instances USING btree (agent_instance_id);

-- Name: idx_sw_instances_artifact; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_sw_instances_artifact ON public.sw_instances USING btree (artifact_id);

-- Name: idx_sw_instances_equipment; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_sw_instances_equipment ON public.sw_instances USING btree (equipment_id);

-- Name: idx_sw_instances_host_artifact; Type: INDEX; Schema: public; Owner: -

CREATE UNIQUE INDEX idx_sw_instances_host_artifact ON public.sw_instances USING btree (host_name, artifact_id);

-- Name: idx_sw_instances_host_info; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_sw_instances_host_info ON public.sw_instances USING btree (agent_id) WHERE (host_info IS NOT NULL);

-- Name: idx_sw_instances_host_kind; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_sw_instances_host_kind ON public.sw_instances USING btree (host_kind);

-- Name: idx_sw_instances_organization; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_sw_instances_organization ON public.sw_instances USING btree (organization_id);

-- Name: idx_sw_instances_robot; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_sw_instances_robot ON public.sw_instances USING btree (robot_instance_id);

-- Name: idx_sw_packages_manufacturer; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_sw_packages_manufacturer ON public.sw_packages USING btree (manufacturer_id);

-- Name: idx_sw_packages_name; Type: INDEX; Schema: public; Owner: -

CREATE UNIQUE INDEX idx_sw_packages_name ON public.sw_packages USING btree (name);

-- Name: idx_sw_release_artifacts_hash; Type: INDEX; Schema: public; Owner: -

CREATE UNIQUE INDEX idx_sw_release_artifacts_hash ON public.sw_release_artifacts USING btree (package_hash);

-- Name: idx_sw_release_artifacts_release_os; Type: INDEX; Schema: public; Owner: -

CREATE UNIQUE INDEX idx_sw_release_artifacts_release_os ON public.sw_release_artifacts USING btree (release_id, os);

-- Name: idx_sw_releases_package; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_sw_releases_package ON public.sw_releases USING btree (package_id);

-- Name: idx_sw_releases_package_version; Type: INDEX; Schema: public; Owner: -

CREATE UNIQUE INDEX idx_sw_releases_package_version ON public.sw_releases USING btree (package_id, version);

-- Name: idx_sw_update_signals_instance; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_sw_update_signals_instance ON public.sw_update_signals USING btree (robot_instance_id, signaled_at DESC);

-- Name: idx_sw_update_signals_pending; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_sw_update_signals_pending ON public.sw_update_signals USING btree (signaled_at) WHERE (status = 'pending'::text);

-- Name: idx_sw_update_signals_unreported; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_sw_update_signals_unreported ON public.sw_update_signals USING btree (completed_at) WHERE ((status = ANY (ARRAY['installed'::text, 'failed'::text, 'cancelled'::text])) AND (fleet_reported_at IS NULL));

-- Name: idx_users_organization; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_users_organization ON public.users USING btree (organization_id);

-- Name: idx_users_state; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_users_state ON public.users USING btree (state);

-- Name: idx_users_username; Type: INDEX; Schema: public; Owner: -

CREATE UNIQUE INDEX idx_users_username ON public.users USING btree (username);

-- Name: idx_work_instruction_packs_hash; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_work_instruction_packs_hash ON public.work_instruction_packs USING btree (pack_hash);

-- Name: idx_work_instruction_packs_organization; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_work_instruction_packs_organization ON public.work_instruction_packs USING btree (organization_id);

-- Name: idx_world_packs_hash; Type: INDEX; Schema: public; Owner: -

CREATE UNIQUE INDEX idx_world_packs_hash ON public.world_packs USING btree (world_pack_hash);

-- Name: idx_world_packs_map; Type: INDEX; Schema: public; Owner: -

CREATE INDEX idx_world_packs_map ON public.world_packs USING btree (map_id);

-- Name: payload_tag_links_tag; Type: INDEX; Schema: public; Owner: -

CREATE INDEX payload_tag_links_tag ON public.payload_tag_links USING btree (tag_id);

-- Name: robot_model_payload_limits_payload; Type: INDEX; Schema: public; Owner: -

CREATE INDEX robot_model_payload_limits_payload ON public.robot_model_payload_limits USING btree (payload_id);

-- Name: simulation_jobs_one_active; Type: INDEX; Schema: public; Owner: -

CREATE UNIQUE INDEX simulation_jobs_one_active ON public.simulation_jobs USING btree (solution_id) WHERE active;

-- Name: simulation_reservations_job; Type: INDEX; Schema: public; Owner: -

CREATE INDEX simulation_reservations_job ON public.simulation_reservations USING btree (job_id, "position");

-- Name: uniq_solutions_live_per_map; Type: INDEX; Schema: public; Owner: -

CREATE UNIQUE INDEX uniq_solutions_live_per_map ON public.solutions USING btree (map_id) WHERE ((lifecycle)::text = 'live'::text);

-- Name: uq_sw_update_signals_hold_ticket; Type: INDEX; Schema: public; Owner: -

CREATE UNIQUE INDEX uq_sw_update_signals_hold_ticket ON public.sw_update_signals USING btree (hold_ticket) WHERE (hold_ticket IS NOT NULL);

-- Name: audit_log audit_log_user_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.audit_log
    ADD CONSTRAINT audit_log_user_id_fkey FOREIGN KEY (user_id) REFERENCES public.users(id);

-- Name: clock_sync_results clock_sync_results_instance_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.clock_sync_results
    ADD CONSTRAINT clock_sync_results_instance_id_fkey FOREIGN KEY (instance_id) REFERENCES public.sw_instances(id) ON DELETE CASCADE;

-- Name: clock_sync_results clock_sync_results_run_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.clock_sync_results
    ADD CONSTRAINT clock_sync_results_run_id_fkey FOREIGN KEY (run_id) REFERENCES public.clock_sync_runs(id) ON DELETE CASCADE;

-- Name: clock_sync_runs clock_sync_runs_requested_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.clock_sync_runs
    ADD CONSTRAINT clock_sync_runs_requested_by_fkey FOREIGN KEY (requested_by) REFERENCES public.users(id) ON DELETE SET NULL;

-- Name: equipment_types equipment_types_manufacturer_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.equipment_types
    ADD CONSTRAINT equipment_types_manufacturer_id_fkey FOREIGN KEY (manufacturer_id) REFERENCES public.organizations(id) ON DELETE RESTRICT;

-- Name: equipments equipments_organization_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.equipments
    ADD CONSTRAINT equipments_organization_id_fkey FOREIGN KEY (organization_id) REFERENCES public.organizations(id) ON DELETE RESTRICT;

-- Name: equipments equipments_type_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.equipments
    ADD CONSTRAINT equipments_type_id_fkey FOREIGN KEY (type_id) REFERENCES public.equipment_types(id) ON DELETE RESTRICT;

-- Name: fleet_pair_events fleet_pair_events_pair_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.fleet_pair_events
    ADD CONSTRAINT fleet_pair_events_pair_id_fkey FOREIGN KEY (pair_id) REFERENCES public.fleet_pairs(id) ON DELETE CASCADE;

-- Name: fleet_pairs fleet_pairs_backup_install_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.fleet_pairs
    ADD CONSTRAINT fleet_pairs_backup_install_id_fkey FOREIGN KEY (backup_install_id) REFERENCES public.sw_instances(id) ON DELETE RESTRICT;

-- Name: fleet_pairs fleet_pairs_main_install_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.fleet_pairs
    ADD CONSTRAINT fleet_pairs_main_install_id_fkey FOREIGN KEY (main_install_id) REFERENCES public.sw_instances(id) ON DELETE RESTRICT;

-- Name: fleet_sessions fleet_sessions_solution_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.fleet_sessions
    ADD CONSTRAINT fleet_sessions_solution_id_fkey FOREIGN KEY (solution_id) REFERENCES public.solutions(id) ON DELETE CASCADE;

-- Name: host_clock_readings host_clock_readings_instance_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.host_clock_readings
    ADD CONSTRAINT host_clock_readings_instance_id_fkey FOREIGN KEY (instance_id) REFERENCES public.sw_instances(id) ON DELETE CASCADE;

-- Name: instruction_steps instruction_steps_pack_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.instruction_steps
    ADD CONSTRAINT instruction_steps_pack_id_fkey FOREIGN KEY (pack_id) REFERENCES public.work_instruction_packs(id);

-- Name: job_template_versions job_template_versions_created_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.job_template_versions
    ADD CONSTRAINT job_template_versions_created_by_fkey FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL;

-- Name: job_template_versions job_template_versions_template_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.job_template_versions
    ADD CONSTRAINT job_template_versions_template_id_fkey FOREIGN KEY (template_id) REFERENCES public.job_templates(id) ON DELETE CASCADE;

-- Name: job_templates job_templates_organization_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.job_templates
    ADD CONSTRAINT job_templates_organization_id_fkey FOREIGN KEY (organization_id) REFERENCES public.organizations(id) ON DELETE RESTRICT;

-- Name: maps layouts_created_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.maps
    ADD CONSTRAINT layouts_created_by_fkey FOREIGN KEY (created_by) REFERENCES public.users(id);

-- Name: map_version_jobs map_version_jobs_created_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.map_version_jobs
    ADD CONSTRAINT map_version_jobs_created_by_fkey FOREIGN KEY (created_by) REFERENCES public.users(id);

-- Name: map_version_jobs map_version_jobs_map_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.map_version_jobs
    ADD CONSTRAINT map_version_jobs_map_id_fkey FOREIGN KEY (map_id) REFERENCES public.maps(id) ON DELETE CASCADE;

-- Name: map_version_jobs map_version_jobs_map_version_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.map_version_jobs
    ADD CONSTRAINT map_version_jobs_map_version_id_fkey FOREIGN KEY (map_version_id) REFERENCES public.map_versions(id) ON DELETE SET NULL;

-- Name: map_versions map_versions_created_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.map_versions
    ADD CONSTRAINT map_versions_created_by_fkey FOREIGN KEY (created_by) REFERENCES public.users(id);

-- Name: map_versions map_versions_map_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.map_versions
    ADD CONSTRAINT map_versions_map_id_fkey FOREIGN KEY (map_id) REFERENCES public.maps(id) ON DELETE CASCADE;

-- Name: maps maps_organization_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.maps
    ADD CONSTRAINT maps_organization_id_fkey FOREIGN KEY (organization_id) REFERENCES public.organizations(id) ON DELETE RESTRICT;

-- Name: overlays overlays_solution_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.overlays
    ADD CONSTRAINT overlays_solution_id_fkey FOREIGN KEY (solution_id) REFERENCES public.solutions(id) ON DELETE CASCADE;

-- Name: payload_instances payload_instances_organization_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.payload_instances
    ADD CONSTRAINT payload_instances_organization_id_fkey FOREIGN KEY (organization_id) REFERENCES public.organizations(id) ON DELETE RESTRICT;

-- Name: payload_instances payload_instances_payload_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.payload_instances
    ADD CONSTRAINT payload_instances_payload_id_fkey FOREIGN KEY (payload_id) REFERENCES public.payloads(id);

-- Name: payload_tag_links payload_tag_links_payload_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.payload_tag_links
    ADD CONSTRAINT payload_tag_links_payload_id_fkey FOREIGN KEY (payload_id) REFERENCES public.payloads(id) ON DELETE CASCADE;

-- Name: payload_tag_links payload_tag_links_tag_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.payload_tag_links
    ADD CONSTRAINT payload_tag_links_tag_id_fkey FOREIGN KEY (tag_id) REFERENCES public.payload_tags(id) ON DELETE RESTRICT;

-- Name: promotion_gates promotion_gates_approved_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.promotion_gates
    ADD CONSTRAINT promotion_gates_approved_by_fkey FOREIGN KEY (approved_by) REFERENCES public.users(id);

-- Name: promotion_gates promotion_gates_solution_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.promotion_gates
    ADD CONSTRAINT promotion_gates_solution_id_fkey FOREIGN KEY (solution_id) REFERENCES public.solutions(id);

-- Name: protocol_versions protocol_versions_created_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.protocol_versions
    ADD CONSTRAINT protocol_versions_created_by_fkey FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL;

-- Name: protocol_versions protocol_versions_protocol_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.protocol_versions
    ADD CONSTRAINT protocol_versions_protocol_id_fkey FOREIGN KEY (protocol_id) REFERENCES public.protocols(id) ON DELETE CASCADE;

-- Name: protocols protocols_organization_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.protocols
    ADD CONSTRAINT protocols_organization_id_fkey FOREIGN KEY (organization_id) REFERENCES public.organizations(id) ON DELETE RESTRICT;

-- Name: robot_instances robot_instances_model_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.robot_instances
    ADD CONSTRAINT robot_instances_model_id_fkey FOREIGN KEY (model_id) REFERENCES public.robot_models(id);

-- Name: robot_instances robot_instances_organization_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.robot_instances
    ADD CONSTRAINT robot_instances_organization_id_fkey FOREIGN KEY (organization_id) REFERENCES public.organizations(id) ON DELETE RESTRICT;

-- Name: robot_model_payload_limits robot_model_payload_limits_payload_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.robot_model_payload_limits
    ADD CONSTRAINT robot_model_payload_limits_payload_id_fkey FOREIGN KEY (payload_id) REFERENCES public.payloads(id) ON DELETE CASCADE;

-- Name: robot_model_payload_limits robot_model_payload_limits_robot_model_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.robot_model_payload_limits
    ADD CONSTRAINT robot_model_payload_limits_robot_model_id_fkey FOREIGN KEY (robot_model_id) REFERENCES public.robot_models(id) ON DELETE CASCADE;

-- Name: robot_models robot_models_manufacturer_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.robot_models
    ADD CONSTRAINT robot_models_manufacturer_id_fkey FOREIGN KEY (manufacturer_id) REFERENCES public.organizations(id) ON DELETE RESTRICT;

-- Name: simulation_jobs simulation_jobs_solution_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.simulation_jobs
    ADD CONSTRAINT simulation_jobs_solution_id_fkey FOREIGN KEY (solution_id) REFERENCES public.solutions(id) ON DELETE CASCADE;

-- Name: simulation_reservations simulation_reservations_job_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.simulation_reservations
    ADD CONSTRAINT simulation_reservations_job_id_fkey FOREIGN KEY (job_id) REFERENCES public.simulation_jobs(id) ON DELETE CASCADE;

-- Name: solution_override_delivery solution_override_delivery_solution_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.solution_override_delivery
    ADD CONSTRAINT solution_override_delivery_solution_id_fkey FOREIGN KEY (solution_id) REFERENCES public.solutions(id) ON DELETE CASCADE;

-- Name: solution_overrides solution_overrides_changed_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.solution_overrides
    ADD CONSTRAINT solution_overrides_changed_by_fkey FOREIGN KEY (changed_by) REFERENCES public.users(id) ON DELETE SET NULL;

-- Name: solution_overrides solution_overrides_solution_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.solution_overrides
    ADD CONSTRAINT solution_overrides_solution_id_fkey FOREIGN KEY (solution_id) REFERENCES public.solutions(id) ON DELETE CASCADE;

-- Name: solution_settings solution_settings_updated_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.solution_settings
    ADD CONSTRAINT solution_settings_updated_by_fkey FOREIGN KEY (updated_by) REFERENCES public.users(id) ON DELETE SET NULL;

-- Name: solutions solutions_fleet_backup_sw_instance_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.solutions
    ADD CONSTRAINT solutions_fleet_backup_sw_instance_id_fkey FOREIGN KEY (fleet_backup_sw_instance_id) REFERENCES public.sw_instances(id) ON DELETE RESTRICT;

-- Name: solutions solutions_fleet_sw_instance_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.solutions
    ADD CONSTRAINT solutions_fleet_sw_instance_id_fkey FOREIGN KEY (fleet_sw_instance_id) REFERENCES public.sw_instances(id) ON DELETE RESTRICT;

-- Name: solutions solutions_layout_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.solutions
    ADD CONSTRAINT solutions_layout_id_fkey FOREIGN KEY (map_id) REFERENCES public.maps(id);

-- Name: solutions solutions_map_version_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.solutions
    ADD CONSTRAINT solutions_map_version_id_fkey FOREIGN KEY (map_version_id) REFERENCES public.map_versions(id) ON DELETE SET NULL;

-- Name: solutions solutions_organization_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.solutions
    ADD CONSTRAINT solutions_organization_id_fkey FOREIGN KEY (organization_id) REFERENCES public.organizations(id) ON DELETE RESTRICT;

-- Name: solutions solutions_sim_order_sw_instance_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.solutions
    ADD CONSTRAINT solutions_sim_order_sw_instance_id_fkey FOREIGN KEY (sim_order_sw_instance_id) REFERENCES public.sw_instances(id) ON DELETE RESTRICT;

-- Name: solutions solutions_sim_robot_sw_instance_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.solutions
    ADD CONSTRAINT solutions_sim_robot_sw_instance_id_fkey FOREIGN KEY (sim_robot_sw_instance_id) REFERENCES public.sw_instances(id) ON DELETE RESTRICT;

-- Name: solutions solutions_world_pack_hash_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.solutions
    ADD CONSTRAINT solutions_world_pack_hash_fkey FOREIGN KEY (world_pack_hash) REFERENCES public.world_packs(world_pack_hash);

-- Name: sw_instances sw_instances_agent_instance_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.sw_instances
    ADD CONSTRAINT sw_instances_agent_instance_id_fkey FOREIGN KEY (agent_instance_id) REFERENCES public.sw_instances(id) ON DELETE RESTRICT;

-- Name: sw_instances sw_instances_artifact_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.sw_instances
    ADD CONSTRAINT sw_instances_artifact_id_fkey FOREIGN KEY (artifact_id) REFERENCES public.sw_release_artifacts(id) ON DELETE RESTRICT;

-- Name: sw_instances sw_instances_equipment_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.sw_instances
    ADD CONSTRAINT sw_instances_equipment_id_fkey FOREIGN KEY (equipment_id) REFERENCES public.equipments(id) ON DELETE RESTRICT;

-- Name: sw_instances sw_instances_organization_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.sw_instances
    ADD CONSTRAINT sw_instances_organization_id_fkey FOREIGN KEY (organization_id) REFERENCES public.organizations(id) ON DELETE RESTRICT;

-- Name: sw_instances sw_instances_robot_instance_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.sw_instances
    ADD CONSTRAINT sw_instances_robot_instance_id_fkey FOREIGN KEY (robot_instance_id) REFERENCES public.robot_instances(id) ON DELETE RESTRICT;

-- Name: sw_packages sw_packages_manufacturer_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.sw_packages
    ADD CONSTRAINT sw_packages_manufacturer_id_fkey FOREIGN KEY (manufacturer_id) REFERENCES public.organizations(id) ON DELETE RESTRICT;

-- Name: sw_release_artifacts sw_release_artifacts_release_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.sw_release_artifacts
    ADD CONSTRAINT sw_release_artifacts_release_id_fkey FOREIGN KEY (release_id) REFERENCES public.sw_releases(id) ON DELETE CASCADE;

-- Name: sw_releases sw_releases_package_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.sw_releases
    ADD CONSTRAINT sw_releases_package_id_fkey FOREIGN KEY (package_id) REFERENCES public.sw_packages(id) ON DELETE RESTRICT;

-- Name: sw_update_signals sw_update_signals_robot_instance_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.sw_update_signals
    ADD CONSTRAINT sw_update_signals_robot_instance_id_fkey FOREIGN KEY (robot_instance_id) REFERENCES public.robot_instances(id) ON DELETE CASCADE;

-- Name: users users_organization_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.users
    ADD CONSTRAINT users_organization_id_fkey FOREIGN KEY (organization_id) REFERENCES public.organizations(id) ON DELETE RESTRICT;

-- Name: work_instruction_packs work_instruction_packs_organization_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.work_instruction_packs
    ADD CONSTRAINT work_instruction_packs_organization_id_fkey FOREIGN KEY (organization_id) REFERENCES public.organizations(id) ON DELETE RESTRICT;

-- Name: work_instruction_versions work_instruction_versions_created_by_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.work_instruction_versions
    ADD CONSTRAINT work_instruction_versions_created_by_fkey FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL;

-- Name: work_instruction_versions work_instruction_versions_pack_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.work_instruction_versions
    ADD CONSTRAINT work_instruction_versions_pack_id_fkey FOREIGN KEY (pack_id) REFERENCES public.work_instruction_packs(id) ON DELETE CASCADE;

-- Name: world_packs world_packs_map_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -

ALTER TABLE ONLY public.world_packs
    ADD CONSTRAINT world_packs_map_id_fkey FOREIGN KEY (map_id) REFERENCES public.maps(id) ON DELETE CASCADE;

-- System rows

-- public.equipment_types
INSERT INTO public.equipment_types (name, kind, manufacturer_id, spec, is_system, ports, width_mm, depth_mm, height_mm) VALUES
  ('Charger', 'Charger', NULL, $j${}$j$, true, $j${
  "cols": 0,
  "rows": 0,
  "cells": [],
  "levels": 0
}$j$, NULL, NULL, NULL);
INSERT INTO public.equipment_types (name, kind, manufacturer_id, spec, is_system, ports, width_mm, depth_mm, height_mm) VALUES
  ('Conveyor', 'Conveyor', NULL, $j${}$j$, true, $j${
  "cols": 1,
  "rows": 1,
  "cells": [
    {
      "id": "A1",
      "col": 0,
      "row": 0,
      "level": 0
    }
  ],
  "levels": 1
}$j$, NULL, NULL, NULL);
INSERT INTO public.equipment_types (name, kind, manufacturer_id, spec, is_system, ports, width_mm, depth_mm, height_mm) VALUES
  ('Door', 'Door', NULL, $j${}$j$, true, $j${
  "cols": 0,
  "rows": 0,
  "cells": [],
  "levels": 0
}$j$, NULL, NULL, NULL);
INSERT INTO public.equipment_types (name, kind, manufacturer_id, spec, is_system, ports, width_mm, depth_mm, height_mm) VALUES
  ('Elevator', 'Elevator', NULL, $j${}$j$, true, $j${
  "cols": 0,
  "rows": 0,
  "cells": [],
  "levels": 0
}$j$, NULL, NULL, NULL);
INSERT INTO public.equipment_types (name, kind, manufacturer_id, spec, is_system, ports, width_mm, depth_mm, height_mm) VALUES
  ('Shutter', 'Shutter', NULL, $j${}$j$, true, $j${
  "cols": 0,
  "rows": 0,
  "cells": [],
  "levels": 0
}$j$, NULL, NULL, NULL);
INSERT INTO public.equipment_types (name, kind, manufacturer_id, spec, is_system, ports, width_mm, depth_mm, height_mm) VALUES
  ('SwapStation', 'SwapStation', NULL, $j${}$j$, true, $j${
  "cols": 1,
  "rows": 1,
  "cells": [
    {
      "id": "A1",
      "col": 0,
      "row": 0,
      "level": 0
    }
  ],
  "levels": 1
}$j$, NULL, NULL, NULL);
INSERT INTO public.equipment_types (name, kind, manufacturer_id, spec, is_system, ports, width_mm, depth_mm, height_mm) VALUES
  ('Workstation', 'Workstation', NULL, $j${}$j$, true, $j${
  "cols": 1,
  "rows": 1,
  "cells": [
    {
      "id": "A1",
      "col": 0,
      "row": 0,
      "level": 0
    }
  ],
  "levels": 1
}$j$, NULL, NULL, NULL);

-- public.payloads
INSERT INTO public.payloads (name, weight_kg, volume_m3, material, handling_notes, instance_tracking, max_exposure_secs, length_mm, width_mm, height_mm, handling, label_rule, is_system, drive_limits, cog_height_mm) VALUES
  ('범용 운반물 (개체 추적)', NULL, NULL, NULL, NULL, true, NULL, NULL, NULL, NULL, NULL, NULL, true, $j${}$j$, NULL);
INSERT INTO public.payloads (name, weight_kg, volume_m3, material, handling_notes, instance_tracking, max_exposure_secs, length_mm, width_mm, height_mm, handling, label_rule, is_system, drive_limits, cog_height_mm) VALUES
  ('범용 운반물 (추적 안 함)', NULL, NULL, NULL, NULL, false, NULL, NULL, NULL, NULL, NULL, NULL, true, $j${}$j$, NULL);

-- public.protocols
INSERT INTO public.protocols (name, organization_id, is_system, medium, template, direction, active_low, version, body) VALUES
  ('프로브 표준 도어', NULL, true, 'IR', 'door', NULL, false, 1, $j${
  "stages": [
    {
      "name": "초기화",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "로봇 개시",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "개방 요청",
      "expect": [
        "READY"
      ],
      "output": [
        "VALID",
        "OPEN_REQ"
      ],
      "timeout_s": 30
    },
    {
      "name": "개방 확인",
      "expect": [
        "OPENED"
      ],
      "output": [
        "VALID",
        "OPEN_REQ"
      ],
      "timeout_s": 30
    },
    {
      "name": "통과",
      "expect": [
        "OPENED"
      ],
      "output": [
        "VALID",
        "HOLD"
      ],
      "timeout_s": 300
    },
    {
      "name": "폐쇄 요청",
      "expect": [
        "OPENED"
      ],
      "output": [
        "VALID",
        "CLOSE_REQ"
      ],
      "timeout_s": 30
    },
    {
      "name": "폐쇄 확인",
      "expect": [
        "CLOSED"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 30
    },
    {
      "name": "종료",
      "expect": [],
      "output": [],
      "timeout_s": 10
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "READY",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 1,
        "name": "OPENED",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 2,
        "name": "CLOSED",
        "behavior": "STATE_MIRROR"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 1,
        "name": "OPEN_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "HOLD",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "CLOSE_REQ",
        "behavior": "LEVEL_HOLD"
      }
    ]
  }
}$j$);
INSERT INTO public.protocols (name, organization_id, is_system, medium, template, direction, active_low, version, body) VALUES
  ('프로브 표준 충전기', NULL, true, 'IR', 'charger', NULL, false, 3, $j${
  "stages": [
    {
      "name": "초기화",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "도킹·개시",
      "action": "dock",
      "expect": [],
      "output": [
        "VALID",
        "DOCKED"
      ],
      "timeout_s": 60
    },
    {
      "name": "충전 요청",
      "action": "charge_connect",
      "expect": [
        "READY"
      ],
      "output": [
        "VALID",
        "CHG_REQ"
      ],
      "timeout_s": 30
    },
    {
      "name": "충전 중",
      "expect": [
        "CHARGING"
      ],
      "output": [
        "VALID",
        "CHG_REQ"
      ],
      "timeout_s": 3600
    },
    {
      "name": "충전 완료",
      "action": "charge_disconnect",
      "expect": [
        "CHG_DONE"
      ],
      "output": [
        "VALID",
        "CHG_REQ"
      ],
      "timeout_s": 60
    },
    {
      "name": "분리",
      "expect": [
        "HO_AVBL"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 30
    },
    {
      "name": "종료",
      "action": "undock",
      "expect": [],
      "output": [],
      "timeout_s": 60
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "READY",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 1,
        "name": "CHARGING",
        "role": "charging",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 2,
        "name": "CHG_DONE",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "HO_AVBL",
        "behavior": "LEVEL_HOLD"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 1,
        "name": "DOCKED",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 2,
        "name": "CHG_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      }
    ]
  }
}$j$);
INSERT INTO public.protocols (name, organization_id, is_system, medium, template, direction, active_low, version, body) VALUES
  ('프로브 표준 신호 없는 이재', NULL, true, 'NONE', 'custom', NULL, false, 1, $j${
  "stages": [
    {
      "name": "로봇 도킹",
      "action": "dock",
      "expect": [],
      "output": [],
      "timeout_s": 300
    },
    {
      "name": "로봇 이재",
      "action": "transfer",
      "expect": [],
      "output": [],
      "timeout_s": 60
    },
    {
      "name": "로봇 이재 완료",
      "action": "transfer_done",
      "expect": [],
      "output": [],
      "timeout_s": 60
    },
    {
      "name": "로봇 언도킹",
      "action": "undock",
      "expect": [],
      "output": [],
      "timeout_s": 300
    }
  ],
  "signals": {
    "equipment_to_robot": [],
    "robot_to_equipment": []
  }
}$j$);
INSERT INTO public.protocols (name, organization_id, is_system, medium, template, direction, active_low, version, body) VALUES
  ('프로브 표준 양방향 IR', NULL, true, 'IR', 'bidirectional', 'both', false, 2, $j${
  "stages": [
    {
      "name": "초기화",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "로봇 준비",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "role": "material",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "role": "pause",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ]
  },
  "branches": [
    {
      "key": "load",
      "name": "적재",
      "when": [
        "L_REQ"
      ],
      "stages": [
        {
          "name": "설비 준비",
          "expect": [
            "L_REQ"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 180,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "로봇 도킹",
          "action": "dock",
          "expect": [
            "L_REQ"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 300,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "설비 받기 준비",
          "expect": [
            "L_REQ",
            "RCV"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 60,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "로봇 놓기",
          "action": "transfer",
          "expect": [
            "L_REQ",
            "RCV"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "SEND"
          ],
          "timeout_s": 60,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "설비 받기 완료",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "SEND"
          ],
          "timeout_s": 300
        },
        {
          "name": "로봇 놓기 완료",
          "action": "transfer_done",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 60
        },
        {
          "name": "로봇 언도킹",
          "action": "undock",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 300
        },
        {
          "name": "설비 종료",
          "expect": [
            "MAT"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 10
        },
        {
          "name": "로봇 종료",
          "expect": [],
          "output": [],
          "timeout_s": 10
        }
      ]
    },
    {
      "key": "transfer",
      "name": "이재",
      "when": [
        "U_REQ"
      ],
      "stages": [
        {
          "name": "설비 준비",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 180
        },
        {
          "name": "로봇 도킹",
          "action": "dock",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 300
        },
        {
          "name": "로봇 받기 준비",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 60
        },
        {
          "name": "설비 보내기",
          "action": "transfer",
          "expect": [
            "U_REQ",
            "MAT",
            "SEND"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 60
        },
        {
          "name": "설비 보내기 완료",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 300,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "로봇 받기 완료",
          "action": "transfer_done",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 60,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "로봇 언도킹",
          "action": "undock",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 300,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "설비 종료",
          "expect": [],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 10,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "로봇 종료",
          "expect": [],
          "output": [],
          "timeout_s": 10,
          "expect_off": [
            "MAT"
          ]
        }
      ]
    }
  ]
}$j$);
INSERT INTO public.protocols (name, organization_id, is_system, medium, template, direction, active_low, version, body) VALUES
  ('프로브 표준 이재 IR', NULL, true, 'IR', 'transfer', 'equipment_to_robot', false, 2, $j${
  "stages": [
    {
      "name": "초기화",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "로봇 준비",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "설비 준비",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 180
    },
    {
      "name": "로봇 도킹",
      "action": "dock",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 300
    },
    {
      "name": "로봇 받기 준비",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 60
    },
    {
      "name": "설비 보내기",
      "action": "transfer",
      "expect": [
        "U_REQ",
        "MAT",
        "SEND"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 60
    },
    {
      "name": "설비 보내기 완료",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 300,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "로봇 받기 완료",
      "action": "transfer_done",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 60,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "로봇 언도킹",
      "action": "undock",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 300,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "설비 종료",
      "expect": [],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 10,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "로봇 종료",
      "expect": [],
      "output": [],
      "timeout_s": 10,
      "expect_off": [
        "MAT"
      ]
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "role": "material",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "role": "pause",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ]
  }
}$j$);
INSERT INTO public.protocols (name, organization_id, is_system, medium, template, direction, active_low, version, body) VALUES
  ('프로브 표준 적재 IR', NULL, true, 'IR', 'load', 'robot_to_equipment', false, 2, $j${
  "stages": [
    {
      "name": "초기화",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "로봇 준비",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "설비 준비",
      "expect": [
        "L_REQ"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 180,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "로봇 도킹",
      "action": "dock",
      "expect": [
        "L_REQ"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 300,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "설비 받기 준비",
      "expect": [
        "L_REQ",
        "RCV"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 60,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "로봇 놓기",
      "action": "transfer",
      "expect": [
        "L_REQ",
        "RCV"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "SEND"
      ],
      "timeout_s": 60,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "설비 받기 완료",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "SEND"
      ],
      "timeout_s": 300
    },
    {
      "name": "로봇 놓기 완료",
      "action": "transfer_done",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "로봇 언도킹",
      "action": "undock",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 300
    },
    {
      "name": "설비 종료",
      "expect": [
        "MAT"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 10
    },
    {
      "name": "로봇 종료",
      "expect": [],
      "output": [],
      "timeout_s": 10
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "role": "material",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "role": "pause",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ]
  }
}$j$);
INSERT INTO public.protocols (name, organization_id, is_system, medium, template, direction, active_low, version, body) VALUES
  ('프로브 표준 양방향 RF', NULL, true, 'RF', 'bidirectional', 'both', false, 2, $j${
  "stages": [
    {
      "name": "초기화",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "로봇 준비",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "role": "material",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "role": "pause",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ]
  },
  "branches": [
    {
      "key": "load",
      "name": "적재",
      "when": [
        "L_REQ"
      ],
      "stages": [
        {
          "name": "설비 준비",
          "expect": [
            "L_REQ"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 180,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "로봇 도킹",
          "action": "dock",
          "expect": [
            "L_REQ"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 300,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "설비 받기 준비",
          "expect": [
            "L_REQ",
            "RCV"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 60,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "로봇 놓기",
          "action": "transfer",
          "expect": [
            "L_REQ",
            "RCV"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "SEND"
          ],
          "timeout_s": 60,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "설비 받기 완료",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "SEND"
          ],
          "timeout_s": 300
        },
        {
          "name": "로봇 놓기 완료",
          "action": "transfer_done",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 60
        },
        {
          "name": "로봇 언도킹",
          "action": "undock",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 300
        },
        {
          "name": "설비 종료",
          "expect": [
            "MAT"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 10
        },
        {
          "name": "로봇 종료",
          "expect": [],
          "output": [],
          "timeout_s": 10
        }
      ]
    },
    {
      "key": "transfer",
      "name": "이재",
      "when": [
        "U_REQ"
      ],
      "stages": [
        {
          "name": "설비 준비",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 180
        },
        {
          "name": "로봇 도킹",
          "action": "dock",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 300
        },
        {
          "name": "로봇 받기 준비",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 60
        },
        {
          "name": "설비 보내기",
          "action": "transfer",
          "expect": [
            "U_REQ",
            "MAT",
            "SEND"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 60
        },
        {
          "name": "설비 보내기 완료",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 300,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "로봇 받기 완료",
          "action": "transfer_done",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 60,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "로봇 언도킹",
          "action": "undock",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 300,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "설비 종료",
          "expect": [],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 10,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "로봇 종료",
          "expect": [],
          "output": [],
          "timeout_s": 10,
          "expect_off": [
            "MAT"
          ]
        }
      ]
    }
  ]
}$j$);
INSERT INTO public.protocols (name, organization_id, is_system, medium, template, direction, active_low, version, body) VALUES
  ('프로브 표준 이재 RF', NULL, true, 'RF', 'transfer', 'equipment_to_robot', false, 2, $j${
  "stages": [
    {
      "name": "초기화",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "로봇 준비",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "설비 준비",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 180
    },
    {
      "name": "로봇 도킹",
      "action": "dock",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 300
    },
    {
      "name": "로봇 받기 준비",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 60
    },
    {
      "name": "설비 보내기",
      "action": "transfer",
      "expect": [
        "U_REQ",
        "MAT",
        "SEND"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 60
    },
    {
      "name": "설비 보내기 완료",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 300,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "로봇 받기 완료",
      "action": "transfer_done",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 60,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "로봇 언도킹",
      "action": "undock",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 300,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "설비 종료",
      "expect": [],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 10,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "로봇 종료",
      "expect": [],
      "output": [],
      "timeout_s": 10,
      "expect_off": [
        "MAT"
      ]
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "role": "material",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "role": "pause",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ]
  }
}$j$);
INSERT INTO public.protocols (name, organization_id, is_system, medium, template, direction, active_low, version, body) VALUES
  ('프로브 표준 적재 RF', NULL, true, 'RF', 'load', 'robot_to_equipment', false, 2, $j${
  "stages": [
    {
      "name": "초기화",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "로봇 준비",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "설비 준비",
      "expect": [
        "L_REQ"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 180,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "로봇 도킹",
      "action": "dock",
      "expect": [
        "L_REQ"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 300,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "설비 받기 준비",
      "expect": [
        "L_REQ",
        "RCV"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 60,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "로봇 놓기",
      "action": "transfer",
      "expect": [
        "L_REQ",
        "RCV"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "SEND"
      ],
      "timeout_s": 60,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "설비 받기 완료",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "SEND"
      ],
      "timeout_s": 300
    },
    {
      "name": "로봇 놓기 완료",
      "action": "transfer_done",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "로봇 언도킹",
      "action": "undock",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 300
    },
    {
      "name": "설비 종료",
      "expect": [
        "MAT"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 10
    },
    {
      "name": "로봇 종료",
      "expect": [],
      "output": [],
      "timeout_s": 10
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "role": "material",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "role": "pause",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ]
  }
}$j$);

-- public.robot_models
INSERT INTO public.robot_models (name, robot_type, capabilities, capability_params, kinematics_model, localization_strategy, manufacturer_id, width_mm, depth_mm, height_mm, max_payload_kg, battery, comm, robot_kind, payload_slots, reach_mm, drive, multi_load, is_system, serial_prefix, turning_radius_mm, runtime_min, charge_time_min, path_deviation_mm, heading_deviation_deg, curve_radius_floor_mm, drive_profile, body_mass_kg, support_width_mm, deck_height_mm, body_cog_height_mm, stability_margin) VALUES
  ('범용 지게차', NULL, $j$[]$j$, $j${}$j$, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, 'forklift', $j${
  "cols": 1,
  "rows": 1,
  "cells": [
    {
      "id": "A1",
      "col": 0,
      "row": 0,
      "level": 0
    }
  ],
  "levels": 1
}$j$, NULL, NULL, false, true, NULL, NULL, NULL, NULL, NULL, NULL, 50, $j${}$j$, NULL, NULL, NULL, NULL, NULL);
INSERT INTO public.robot_models (name, robot_type, capabilities, capability_params, kinematics_model, localization_strategy, manufacturer_id, width_mm, depth_mm, height_mm, max_payload_kg, battery, comm, robot_kind, payload_slots, reach_mm, drive, multi_load, is_system, serial_prefix, turning_radius_mm, runtime_min, charge_time_min, path_deviation_mm, heading_deviation_deg, curve_radius_floor_mm, drive_profile, body_mass_kg, support_width_mm, deck_height_mm, body_cog_height_mm, stability_margin) VALUES
  ('범용 협동로봇', NULL, $j$[]$j$, $j${}$j$, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, 'cobot', $j${
  "cols": 1,
  "rows": 1,
  "cells": [
    {
      "id": "A1",
      "col": 0,
      "row": 0,
      "level": 0
    }
  ],
  "levels": 1
}$j$, NULL, NULL, false, true, NULL, NULL, NULL, NULL, NULL, NULL, 50, $j${}$j$, NULL, NULL, NULL, NULL, NULL);
INSERT INTO public.robot_models (name, robot_type, capabilities, capability_params, kinematics_model, localization_strategy, manufacturer_id, width_mm, depth_mm, height_mm, max_payload_kg, battery, comm, robot_kind, payload_slots, reach_mm, drive, multi_load, is_system, serial_prefix, turning_radius_mm, runtime_min, charge_time_min, path_deviation_mm, heading_deviation_deg, curve_radius_floor_mm, drive_profile, body_mass_kg, support_width_mm, deck_height_mm, body_cog_height_mm, stability_margin) VALUES
  ('범용 휴머노이드', NULL, $j$[]$j$, $j${}$j$, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, 'humanoid', $j${
  "cols": 1,
  "rows": 1,
  "cells": [
    {
      "id": "A1",
      "col": 0,
      "row": 0,
      "level": 0
    }
  ],
  "levels": 1
}$j$, NULL, 'bipedal', false, true, NULL, NULL, NULL, NULL, NULL, NULL, 50, $j${}$j$, NULL, NULL, NULL, NULL, NULL);
INSERT INTO public.robot_models (name, robot_type, capabilities, capability_params, kinematics_model, localization_strategy, manufacturer_id, width_mm, depth_mm, height_mm, max_payload_kg, battery, comm, robot_kind, payload_slots, reach_mm, drive, multi_load, is_system, serial_prefix, turning_radius_mm, runtime_min, charge_time_min, path_deviation_mm, heading_deviation_deg, curve_radius_floor_mm, drive_profile, body_mass_kg, support_width_mm, deck_height_mm, body_cog_height_mm, stability_margin) VALUES
  ('범용 매니퓰레이터', NULL, $j$[]$j$, $j${}$j$, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, 'manipulator', $j${
  "cols": 1,
  "rows": 1,
  "cells": [
    {
      "id": "A1",
      "col": 0,
      "row": 0,
      "level": 0
    }
  ],
  "levels": 1
}$j$, NULL, NULL, false, true, NULL, NULL, NULL, NULL, NULL, NULL, 50, $j${}$j$, NULL, NULL, NULL, NULL, NULL);
INSERT INTO public.robot_models (name, robot_type, capabilities, capability_params, kinematics_model, localization_strategy, manufacturer_id, width_mm, depth_mm, height_mm, max_payload_kg, battery, comm, robot_kind, payload_slots, reach_mm, drive, multi_load, is_system, serial_prefix, turning_radius_mm, runtime_min, charge_time_min, path_deviation_mm, heading_deviation_deg, curve_radius_floor_mm, drive_profile, body_mass_kg, support_width_mm, deck_height_mm, body_cog_height_mm, stability_margin) VALUES
  ('범용 4족보행', NULL, $j$[]$j$, $j${}$j$, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, 'quadruped', $j${
  "cols": 1,
  "rows": 1,
  "cells": [
    {
      "id": "A1",
      "col": 0,
      "row": 0,
      "level": 0
    }
  ],
  "levels": 1
}$j$, NULL, 'quadrupedal', false, true, NULL, NULL, NULL, NULL, NULL, NULL, 50, $j${}$j$, NULL, NULL, NULL, NULL, NULL);
INSERT INTO public.robot_models (name, robot_type, capabilities, capability_params, kinematics_model, localization_strategy, manufacturer_id, width_mm, depth_mm, height_mm, max_payload_kg, battery, comm, robot_kind, payload_slots, reach_mm, drive, multi_load, is_system, serial_prefix, turning_radius_mm, runtime_min, charge_time_min, path_deviation_mm, heading_deviation_deg, curve_radius_floor_mm, drive_profile, body_mass_kg, support_width_mm, deck_height_mm, body_cog_height_mm, stability_margin) VALUES
  ('범용 AGV', NULL, $j$[]$j$, $j${}$j$, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, 'agv', $j${
  "cols": 1,
  "rows": 1,
  "cells": [
    {
      "id": "A1",
      "col": 0,
      "row": 0,
      "level": 0
    }
  ],
  "levels": 1
}$j$, NULL, NULL, false, true, NULL, NULL, NULL, NULL, NULL, NULL, 50, $j${}$j$, NULL, NULL, NULL, NULL, NULL);
INSERT INTO public.robot_models (name, robot_type, capabilities, capability_params, kinematics_model, localization_strategy, manufacturer_id, width_mm, depth_mm, height_mm, max_payload_kg, battery, comm, robot_kind, payload_slots, reach_mm, drive, multi_load, is_system, serial_prefix, turning_radius_mm, runtime_min, charge_time_min, path_deviation_mm, heading_deviation_deg, curve_radius_floor_mm, drive_profile, body_mass_kg, support_width_mm, deck_height_mm, body_cog_height_mm, stability_margin) VALUES
  ('범용 AMR', NULL, $j$[]$j$, $j${}$j$, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, 'amr', $j${
  "cols": 1,
  "rows": 1,
  "cells": [
    {
      "id": "A1",
      "col": 0,
      "row": 0,
      "level": 0
    }
  ],
  "levels": 1
}$j$, NULL, NULL, false, true, NULL, NULL, NULL, NULL, NULL, NULL, 50, $j${}$j$, NULL, NULL, NULL, NULL, NULL);

-- public.solution_settings
INSERT INTO public.solution_settings (key, value, updated_by) VALUES
  ('batch.default_prefix.equipment', $j$"EQP-"$j$, NULL);
INSERT INTO public.solution_settings (key, value, updated_by) VALUES
  ('batch.default_prefix.payload', $j$"PLD-"$j$, NULL);
INSERT INTO public.solution_settings (key, value, updated_by) VALUES
  ('batch.default_prefix.robot', $j$"RBT-"$j$, NULL);
INSERT INTO public.solution_settings (key, value, updated_by) VALUES
  ('clock.error_ms', $j$5000$j$, NULL);
INSERT INTO public.solution_settings (key, value, updated_by) VALUES
  ('clock.ntp_servers', $j$[]$j$, NULL);
INSERT INTO public.solution_settings (key, value, updated_by) VALUES
  ('clock.source', $j$"self"$j$, NULL);
INSERT INTO public.solution_settings (key, value, updated_by) VALUES
  ('clock.warn_ms', $j$1000$j$, NULL);
INSERT INTO public.solution_settings (key, value, updated_by) VALUES
  ('gate.charger_ratio', $j$0.3$j$, NULL);
INSERT INTO public.solution_settings (key, value, updated_by) VALUES
  ('server.id', to_jsonb(gen_random_uuid()::text), NULL);
INSERT INTO public.solution_settings (key, value, updated_by) VALUES
  ('server.name', $j$"Probe Solution"$j$, NULL);

-- public.protocol_versions
INSERT INTO public.protocol_versions (protocol_id, version, name, medium, active_low, body, created_by, restored_from) VALUES
  ((SELECT id FROM public.protocols WHERE name = '프로브 표준 도어'), 1, '프로브 표준 도어', 'IR', false, $j${
  "stages": [
    {
      "name": "초기화",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "로봇 개시",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "개방 요청",
      "expect": [
        "READY"
      ],
      "output": [
        "VALID",
        "OPEN_REQ"
      ],
      "timeout_s": 30
    },
    {
      "name": "개방 확인",
      "expect": [
        "OPENED"
      ],
      "output": [
        "VALID",
        "OPEN_REQ"
      ],
      "timeout_s": 30
    },
    {
      "name": "통과",
      "expect": [
        "OPENED"
      ],
      "output": [
        "VALID",
        "HOLD"
      ],
      "timeout_s": 300
    },
    {
      "name": "폐쇄 요청",
      "expect": [
        "OPENED"
      ],
      "output": [
        "VALID",
        "CLOSE_REQ"
      ],
      "timeout_s": 30
    },
    {
      "name": "폐쇄 확인",
      "expect": [
        "CLOSED"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 30
    },
    {
      "name": "종료",
      "expect": [],
      "output": [],
      "timeout_s": 10
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "READY",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 1,
        "name": "OPENED",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 2,
        "name": "CLOSED",
        "behavior": "STATE_MIRROR"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 1,
        "name": "OPEN_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "HOLD",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "CLOSE_REQ",
        "behavior": "LEVEL_HOLD"
      }
    ]
  }
}$j$, NULL, NULL);
INSERT INTO public.protocol_versions (protocol_id, version, name, medium, active_low, body, created_by, restored_from) VALUES
  ((SELECT id FROM public.protocols WHERE name = '프로브 표준 충전기'), 1, '프로브 표준 충전기', 'IR', false, $j${
  "stages": [
    {
      "name": "초기화",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "도킹·개시",
      "expect": [],
      "output": [
        "VALID",
        "DOCKED"
      ],
      "timeout_s": 60
    },
    {
      "name": "충전 요청",
      "expect": [
        "READY"
      ],
      "output": [
        "VALID",
        "CHG_REQ"
      ],
      "timeout_s": 30
    },
    {
      "name": "충전 중",
      "expect": [
        "CHARGING"
      ],
      "output": [
        "VALID",
        "CHG_REQ"
      ],
      "timeout_s": 3600
    },
    {
      "name": "충전 완료",
      "expect": [
        "CHG_DONE"
      ],
      "output": [
        "VALID",
        "CHG_REQ"
      ],
      "timeout_s": 60
    },
    {
      "name": "분리",
      "expect": [
        "HO_AVBL"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 30
    },
    {
      "name": "종료",
      "expect": [],
      "output": [],
      "timeout_s": 10
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "READY",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 1,
        "name": "CHARGING",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 2,
        "name": "CHG_DONE",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "HO_AVBL",
        "behavior": "LEVEL_HOLD"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 1,
        "name": "DOCKED",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 2,
        "name": "CHG_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      }
    ]
  }
}$j$, NULL, NULL);
INSERT INTO public.protocol_versions (protocol_id, version, name, medium, active_low, body, created_by, restored_from) VALUES
  ((SELECT id FROM public.protocols WHERE name = '프로브 표준 충전기'), 2, '프로브 표준 충전기', 'IR', false, $j${
  "stages": [
    {
      "name": "초기화",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "도킹·개시",
      "action": "dock",
      "expect": [],
      "output": [
        "VALID",
        "DOCKED"
      ],
      "timeout_s": 60
    },
    {
      "name": "충전 요청",
      "action": "charge_connect",
      "expect": [
        "READY"
      ],
      "output": [
        "VALID",
        "CHG_REQ"
      ],
      "timeout_s": 30
    },
    {
      "name": "충전 중",
      "expect": [
        "CHARGING"
      ],
      "output": [
        "VALID",
        "CHG_REQ"
      ],
      "timeout_s": 3600
    },
    {
      "name": "충전 완료",
      "action": "charge_disconnect",
      "expect": [
        "CHG_DONE"
      ],
      "output": [
        "VALID",
        "CHG_REQ"
      ],
      "timeout_s": 60
    },
    {
      "name": "분리",
      "expect": [
        "HO_AVBL"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 30
    },
    {
      "name": "종료",
      "action": "undock",
      "expect": [],
      "output": [],
      "timeout_s": 10
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "READY",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 1,
        "name": "CHARGING",
        "role": "charging",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 2,
        "name": "CHG_DONE",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "HO_AVBL",
        "behavior": "LEVEL_HOLD"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 1,
        "name": "DOCKED",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 2,
        "name": "CHG_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      }
    ]
  }
}$j$, NULL, NULL);
INSERT INTO public.protocol_versions (protocol_id, version, name, medium, active_low, body, created_by, restored_from) VALUES
  ((SELECT id FROM public.protocols WHERE name = '프로브 표준 충전기'), 3, '프로브 표준 충전기', 'IR', false, $j${
  "stages": [
    {
      "name": "초기화",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "도킹·개시",
      "action": "dock",
      "expect": [],
      "output": [
        "VALID",
        "DOCKED"
      ],
      "timeout_s": 60
    },
    {
      "name": "충전 요청",
      "action": "charge_connect",
      "expect": [
        "READY"
      ],
      "output": [
        "VALID",
        "CHG_REQ"
      ],
      "timeout_s": 30
    },
    {
      "name": "충전 중",
      "expect": [
        "CHARGING"
      ],
      "output": [
        "VALID",
        "CHG_REQ"
      ],
      "timeout_s": 3600
    },
    {
      "name": "충전 완료",
      "action": "charge_disconnect",
      "expect": [
        "CHG_DONE"
      ],
      "output": [
        "VALID",
        "CHG_REQ"
      ],
      "timeout_s": 60
    },
    {
      "name": "분리",
      "expect": [
        "HO_AVBL"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 30
    },
    {
      "name": "종료",
      "action": "undock",
      "expect": [],
      "output": [],
      "timeout_s": 60
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "READY",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 1,
        "name": "CHARGING",
        "role": "charging",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 2,
        "name": "CHG_DONE",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "HO_AVBL",
        "behavior": "LEVEL_HOLD"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 1,
        "name": "DOCKED",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 2,
        "name": "CHG_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      }
    ]
  }
}$j$, NULL, NULL);
INSERT INTO public.protocol_versions (protocol_id, version, name, medium, active_low, body, created_by, restored_from) VALUES
  ((SELECT id FROM public.protocols WHERE name = '프로브 표준 신호 없는 이재'), 1, '프로브 표준 신호 없는 이재', 'NONE', false, $j${
  "stages": [
    {
      "name": "로봇 도킹",
      "action": "dock",
      "expect": [],
      "output": [],
      "timeout_s": 300
    },
    {
      "name": "로봇 이재",
      "action": "transfer",
      "expect": [],
      "output": [],
      "timeout_s": 60
    },
    {
      "name": "로봇 이재 완료",
      "action": "transfer_done",
      "expect": [],
      "output": [],
      "timeout_s": 60
    },
    {
      "name": "로봇 언도킹",
      "action": "undock",
      "expect": [],
      "output": [],
      "timeout_s": 300
    }
  ],
  "signals": {
    "equipment_to_robot": [],
    "robot_to_equipment": []
  }
}$j$, NULL, NULL);
INSERT INTO public.protocol_versions (protocol_id, version, name, medium, active_low, body, created_by, restored_from) VALUES
  ((SELECT id FROM public.protocols WHERE name = '프로브 표준 양방향 IR'), 1, '프로브 표준 양방향 IR', 'IR', false, $j${
  "stages": [
    {
      "name": "초기화",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "로봇 준비",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "behavior": "FAULT"
      }
    ]
  },
  "branches": [
    {
      "key": "load",
      "name": "적재",
      "when": [
        "L_REQ"
      ],
      "stages": [
        {
          "name": "설비 준비",
          "expect": [
            "L_REQ"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 180
        },
        {
          "name": "로봇 도킹",
          "expect": [
            "L_REQ"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 300
        },
        {
          "name": "설비 받기 준비",
          "expect": [
            "L_REQ",
            "RCV"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 60
        },
        {
          "name": "로봇 놓기",
          "expect": [
            "L_REQ",
            "RCV"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "SEND"
          ],
          "timeout_s": 60
        },
        {
          "name": "설비 받기 완료",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "SEND"
          ],
          "timeout_s": 300
        },
        {
          "name": "로봇 놓기 완료",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 60
        },
        {
          "name": "로봇 언도킹",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 300
        },
        {
          "name": "설비 종료",
          "expect": [
            "MAT"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 10
        },
        {
          "name": "로봇 종료",
          "expect": [],
          "output": [],
          "timeout_s": 10
        }
      ]
    },
    {
      "key": "transfer",
      "name": "이재",
      "when": [
        "U_REQ"
      ],
      "stages": [
        {
          "name": "설비 준비",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 180
        },
        {
          "name": "로봇 도킹",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 300
        },
        {
          "name": "로봇 받기 준비",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 60
        },
        {
          "name": "설비 보내기",
          "expect": [
            "U_REQ",
            "MAT",
            "SEND"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 60
        },
        {
          "name": "설비 보내기 완료",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 300
        },
        {
          "name": "로봇 받기 완료",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 60
        },
        {
          "name": "로봇 언도킹",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 300
        },
        {
          "name": "설비 종료",
          "expect": [],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 10
        },
        {
          "name": "로봇 종료",
          "expect": [],
          "output": [],
          "timeout_s": 10
        }
      ]
    }
  ]
}$j$, NULL, NULL);
INSERT INTO public.protocol_versions (protocol_id, version, name, medium, active_low, body, created_by, restored_from) VALUES
  ((SELECT id FROM public.protocols WHERE name = '프로브 표준 양방향 IR'), 2, '프로브 표준 양방향 IR', 'IR', false, $j${
  "stages": [
    {
      "name": "초기화",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "로봇 준비",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "role": "material",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "role": "pause",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ]
  },
  "branches": [
    {
      "key": "load",
      "name": "적재",
      "when": [
        "L_REQ"
      ],
      "stages": [
        {
          "name": "설비 준비",
          "expect": [
            "L_REQ"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 180,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "로봇 도킹",
          "action": "dock",
          "expect": [
            "L_REQ"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 300,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "설비 받기 준비",
          "expect": [
            "L_REQ",
            "RCV"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 60,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "로봇 놓기",
          "action": "transfer",
          "expect": [
            "L_REQ",
            "RCV"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "SEND"
          ],
          "timeout_s": 60,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "설비 받기 완료",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "SEND"
          ],
          "timeout_s": 300
        },
        {
          "name": "로봇 놓기 완료",
          "action": "transfer_done",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 60
        },
        {
          "name": "로봇 언도킹",
          "action": "undock",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 300
        },
        {
          "name": "설비 종료",
          "expect": [
            "MAT"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 10
        },
        {
          "name": "로봇 종료",
          "expect": [],
          "output": [],
          "timeout_s": 10
        }
      ]
    },
    {
      "key": "transfer",
      "name": "이재",
      "when": [
        "U_REQ"
      ],
      "stages": [
        {
          "name": "설비 준비",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 180
        },
        {
          "name": "로봇 도킹",
          "action": "dock",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 300
        },
        {
          "name": "로봇 받기 준비",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 60
        },
        {
          "name": "설비 보내기",
          "action": "transfer",
          "expect": [
            "U_REQ",
            "MAT",
            "SEND"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 60
        },
        {
          "name": "설비 보내기 완료",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 300,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "로봇 받기 완료",
          "action": "transfer_done",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 60,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "로봇 언도킹",
          "action": "undock",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 300,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "설비 종료",
          "expect": [],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 10,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "로봇 종료",
          "expect": [],
          "output": [],
          "timeout_s": 10,
          "expect_off": [
            "MAT"
          ]
        }
      ]
    }
  ]
}$j$, NULL, NULL);
INSERT INTO public.protocol_versions (protocol_id, version, name, medium, active_low, body, created_by, restored_from) VALUES
  ((SELECT id FROM public.protocols WHERE name = '프로브 표준 이재 IR'), 1, '프로브 표준 이재 IR', 'IR', false, $j${
  "stages": [
    {
      "name": "초기화",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "로봇 준비",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "설비 준비",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 180
    },
    {
      "name": "로봇 도킹",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 300
    },
    {
      "name": "로봇 받기 준비",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 60
    },
    {
      "name": "설비 보내기",
      "expect": [
        "U_REQ",
        "MAT",
        "SEND"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 60
    },
    {
      "name": "설비 보내기 완료",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 300
    },
    {
      "name": "로봇 받기 완료",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "로봇 언도킹",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 300
    },
    {
      "name": "설비 종료",
      "expect": [],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 10
    },
    {
      "name": "로봇 종료",
      "expect": [],
      "output": [],
      "timeout_s": 10
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "behavior": "FAULT"
      }
    ]
  }
}$j$, NULL, NULL);
INSERT INTO public.protocol_versions (protocol_id, version, name, medium, active_low, body, created_by, restored_from) VALUES
  ((SELECT id FROM public.protocols WHERE name = '프로브 표준 이재 IR'), 2, '프로브 표준 이재 IR', 'IR', false, $j${
  "stages": [
    {
      "name": "초기화",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "로봇 준비",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "설비 준비",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 180
    },
    {
      "name": "로봇 도킹",
      "action": "dock",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 300
    },
    {
      "name": "로봇 받기 준비",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 60
    },
    {
      "name": "설비 보내기",
      "action": "transfer",
      "expect": [
        "U_REQ",
        "MAT",
        "SEND"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 60
    },
    {
      "name": "설비 보내기 완료",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 300,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "로봇 받기 완료",
      "action": "transfer_done",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 60,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "로봇 언도킹",
      "action": "undock",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 300,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "설비 종료",
      "expect": [],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 10,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "로봇 종료",
      "expect": [],
      "output": [],
      "timeout_s": 10,
      "expect_off": [
        "MAT"
      ]
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "role": "material",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "role": "pause",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ]
  }
}$j$, NULL, NULL);
INSERT INTO public.protocol_versions (protocol_id, version, name, medium, active_low, body, created_by, restored_from) VALUES
  ((SELECT id FROM public.protocols WHERE name = '프로브 표준 적재 IR'), 1, '프로브 표준 적재 IR', 'IR', false, $j${
  "stages": [
    {
      "name": "초기화",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "로봇 준비",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "설비 준비",
      "expect": [
        "L_REQ"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 180
    },
    {
      "name": "로봇 도킹",
      "expect": [
        "L_REQ"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 300
    },
    {
      "name": "설비 받기 준비",
      "expect": [
        "L_REQ",
        "RCV"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 60
    },
    {
      "name": "로봇 놓기",
      "expect": [
        "L_REQ",
        "RCV"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "SEND"
      ],
      "timeout_s": 60
    },
    {
      "name": "설비 받기 완료",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "SEND"
      ],
      "timeout_s": 300
    },
    {
      "name": "로봇 놓기 완료",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "로봇 언도킹",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 300
    },
    {
      "name": "설비 종료",
      "expect": [
        "MAT"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 10
    },
    {
      "name": "로봇 종료",
      "expect": [],
      "output": [],
      "timeout_s": 10
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "behavior": "FAULT"
      }
    ]
  }
}$j$, NULL, NULL);
INSERT INTO public.protocol_versions (protocol_id, version, name, medium, active_low, body, created_by, restored_from) VALUES
  ((SELECT id FROM public.protocols WHERE name = '프로브 표준 적재 IR'), 2, '프로브 표준 적재 IR', 'IR', false, $j${
  "stages": [
    {
      "name": "초기화",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "로봇 준비",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "설비 준비",
      "expect": [
        "L_REQ"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 180,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "로봇 도킹",
      "action": "dock",
      "expect": [
        "L_REQ"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 300,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "설비 받기 준비",
      "expect": [
        "L_REQ",
        "RCV"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 60,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "로봇 놓기",
      "action": "transfer",
      "expect": [
        "L_REQ",
        "RCV"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "SEND"
      ],
      "timeout_s": 60,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "설비 받기 완료",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "SEND"
      ],
      "timeout_s": 300
    },
    {
      "name": "로봇 놓기 완료",
      "action": "transfer_done",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "로봇 언도킹",
      "action": "undock",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 300
    },
    {
      "name": "설비 종료",
      "expect": [
        "MAT"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 10
    },
    {
      "name": "로봇 종료",
      "expect": [],
      "output": [],
      "timeout_s": 10
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "role": "material",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "role": "pause",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ]
  }
}$j$, NULL, NULL);
INSERT INTO public.protocol_versions (protocol_id, version, name, medium, active_low, body, created_by, restored_from) VALUES
  ((SELECT id FROM public.protocols WHERE name = '프로브 표준 양방향 RF'), 1, '프로브 표준 양방향 RF', 'RF', false, $j${
  "stages": [
    {
      "name": "초기화",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "로봇 준비",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "behavior": "FAULT"
      }
    ]
  },
  "branches": [
    {
      "key": "load",
      "name": "적재",
      "when": [
        "L_REQ"
      ],
      "stages": [
        {
          "name": "설비 준비",
          "expect": [
            "L_REQ"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 180
        },
        {
          "name": "로봇 도킹",
          "expect": [
            "L_REQ"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 300
        },
        {
          "name": "설비 받기 준비",
          "expect": [
            "L_REQ",
            "RCV"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 60
        },
        {
          "name": "로봇 놓기",
          "expect": [
            "L_REQ",
            "RCV"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "SEND"
          ],
          "timeout_s": 60
        },
        {
          "name": "설비 받기 완료",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "SEND"
          ],
          "timeout_s": 300
        },
        {
          "name": "로봇 놓기 완료",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 60
        },
        {
          "name": "로봇 언도킹",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 300
        },
        {
          "name": "설비 종료",
          "expect": [
            "MAT"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 10
        },
        {
          "name": "로봇 종료",
          "expect": [],
          "output": [],
          "timeout_s": 10
        }
      ]
    },
    {
      "key": "transfer",
      "name": "이재",
      "when": [
        "U_REQ"
      ],
      "stages": [
        {
          "name": "설비 준비",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 180
        },
        {
          "name": "로봇 도킹",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 300
        },
        {
          "name": "로봇 받기 준비",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 60
        },
        {
          "name": "설비 보내기",
          "expect": [
            "U_REQ",
            "MAT",
            "SEND"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 60
        },
        {
          "name": "설비 보내기 완료",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 300
        },
        {
          "name": "로봇 받기 완료",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 60
        },
        {
          "name": "로봇 언도킹",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 300
        },
        {
          "name": "설비 종료",
          "expect": [],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 10
        },
        {
          "name": "로봇 종료",
          "expect": [],
          "output": [],
          "timeout_s": 10
        }
      ]
    }
  ]
}$j$, NULL, NULL);
INSERT INTO public.protocol_versions (protocol_id, version, name, medium, active_low, body, created_by, restored_from) VALUES
  ((SELECT id FROM public.protocols WHERE name = '프로브 표준 양방향 RF'), 2, '프로브 표준 양방향 RF', 'RF', false, $j${
  "stages": [
    {
      "name": "초기화",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "로봇 준비",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "role": "material",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "role": "pause",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ]
  },
  "branches": [
    {
      "key": "load",
      "name": "적재",
      "when": [
        "L_REQ"
      ],
      "stages": [
        {
          "name": "설비 준비",
          "expect": [
            "L_REQ"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 180,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "로봇 도킹",
          "action": "dock",
          "expect": [
            "L_REQ"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 300,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "설비 받기 준비",
          "expect": [
            "L_REQ",
            "RCV"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 60,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "로봇 놓기",
          "action": "transfer",
          "expect": [
            "L_REQ",
            "RCV"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "SEND"
          ],
          "timeout_s": 60,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "설비 받기 완료",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "SEND"
          ],
          "timeout_s": 300
        },
        {
          "name": "로봇 놓기 완료",
          "action": "transfer_done",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 60
        },
        {
          "name": "로봇 언도킹",
          "action": "undock",
          "expect": [
            "L_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 300
        },
        {
          "name": "설비 종료",
          "expect": [
            "MAT"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 10
        },
        {
          "name": "로봇 종료",
          "expect": [],
          "output": [],
          "timeout_s": 10
        }
      ]
    },
    {
      "key": "transfer",
      "name": "이재",
      "when": [
        "U_REQ"
      ],
      "stages": [
        {
          "name": "설비 준비",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 180
        },
        {
          "name": "로봇 도킹",
          "action": "dock",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ"
          ],
          "timeout_s": 300
        },
        {
          "name": "로봇 받기 준비",
          "expect": [
            "U_REQ",
            "MAT"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 60
        },
        {
          "name": "설비 보내기",
          "action": "transfer",
          "expect": [
            "U_REQ",
            "MAT",
            "SEND"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 60
        },
        {
          "name": "설비 보내기 완료",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID",
            "TR_REQ",
            "RCV"
          ],
          "timeout_s": 300,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "로봇 받기 완료",
          "action": "transfer_done",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID"
          ],
          "timeout_s": 60,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "로봇 언도킹",
          "action": "undock",
          "expect": [
            "U_REQ"
          ],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 300,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "설비 종료",
          "expect": [],
          "output": [
            "VALID",
            "COMPT"
          ],
          "timeout_s": 10,
          "expect_off": [
            "MAT"
          ]
        },
        {
          "name": "로봇 종료",
          "expect": [],
          "output": [],
          "timeout_s": 10,
          "expect_off": [
            "MAT"
          ]
        }
      ]
    }
  ]
}$j$, NULL, NULL);
INSERT INTO public.protocol_versions (protocol_id, version, name, medium, active_low, body, created_by, restored_from) VALUES
  ((SELECT id FROM public.protocols WHERE name = '프로브 표준 이재 RF'), 1, '프로브 표준 이재 RF', 'RF', false, $j${
  "stages": [
    {
      "name": "초기화",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "로봇 준비",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "설비 준비",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 180
    },
    {
      "name": "로봇 도킹",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 300
    },
    {
      "name": "로봇 받기 준비",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 60
    },
    {
      "name": "설비 보내기",
      "expect": [
        "U_REQ",
        "MAT",
        "SEND"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 60
    },
    {
      "name": "설비 보내기 완료",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 300
    },
    {
      "name": "로봇 받기 완료",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "로봇 언도킹",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 300
    },
    {
      "name": "설비 종료",
      "expect": [],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 10
    },
    {
      "name": "로봇 종료",
      "expect": [],
      "output": [],
      "timeout_s": 10
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "behavior": "FAULT"
      }
    ]
  }
}$j$, NULL, NULL);
INSERT INTO public.protocol_versions (protocol_id, version, name, medium, active_low, body, created_by, restored_from) VALUES
  ((SELECT id FROM public.protocols WHERE name = '프로브 표준 이재 RF'), 2, '프로브 표준 이재 RF', 'RF', false, $j${
  "stages": [
    {
      "name": "초기화",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "로봇 준비",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "설비 준비",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 180
    },
    {
      "name": "로봇 도킹",
      "action": "dock",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 300
    },
    {
      "name": "로봇 받기 준비",
      "expect": [
        "U_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 60
    },
    {
      "name": "설비 보내기",
      "action": "transfer",
      "expect": [
        "U_REQ",
        "MAT",
        "SEND"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 60
    },
    {
      "name": "설비 보내기 완료",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "RCV"
      ],
      "timeout_s": 300,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "로봇 받기 완료",
      "action": "transfer_done",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 60,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "로봇 언도킹",
      "action": "undock",
      "expect": [
        "U_REQ"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 300,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "설비 종료",
      "expect": [],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 10,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "로봇 종료",
      "expect": [],
      "output": [],
      "timeout_s": 10,
      "expect_off": [
        "MAT"
      ]
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "role": "material",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "role": "pause",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ]
  }
}$j$, NULL, NULL);
INSERT INTO public.protocol_versions (protocol_id, version, name, medium, active_low, body, created_by, restored_from) VALUES
  ((SELECT id FROM public.protocols WHERE name = '프로브 표준 적재 RF'), 1, '프로브 표준 적재 RF', 'RF', false, $j${
  "stages": [
    {
      "name": "초기화",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "로봇 준비",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "설비 준비",
      "expect": [
        "L_REQ"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 180
    },
    {
      "name": "로봇 도킹",
      "expect": [
        "L_REQ"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 300
    },
    {
      "name": "설비 받기 준비",
      "expect": [
        "L_REQ",
        "RCV"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 60
    },
    {
      "name": "로봇 놓기",
      "expect": [
        "L_REQ",
        "RCV"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "SEND"
      ],
      "timeout_s": 60
    },
    {
      "name": "설비 받기 완료",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "SEND"
      ],
      "timeout_s": 300
    },
    {
      "name": "로봇 놓기 완료",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "로봇 언도킹",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 300
    },
    {
      "name": "설비 종료",
      "expect": [
        "MAT"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 10
    },
    {
      "name": "로봇 종료",
      "expect": [],
      "output": [],
      "timeout_s": 10
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "behavior": "FAULT"
      }
    ]
  }
}$j$, NULL, NULL);
INSERT INTO public.protocol_versions (protocol_id, version, name, medium, active_low, body, created_by, restored_from) VALUES
  ((SELECT id FROM public.protocols WHERE name = '프로브 표준 적재 RF'), 2, '프로브 표준 적재 RF', 'RF', false, $j${
  "stages": [
    {
      "name": "초기화",
      "expect": [],
      "output": [],
      "timeout_s": 10
    },
    {
      "name": "로봇 준비",
      "expect": [],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "설비 준비",
      "expect": [
        "L_REQ"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 180,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "로봇 도킹",
      "action": "dock",
      "expect": [
        "L_REQ"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 300,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "설비 받기 준비",
      "expect": [
        "L_REQ",
        "RCV"
      ],
      "output": [
        "VALID",
        "TR_REQ"
      ],
      "timeout_s": 60,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "로봇 놓기",
      "action": "transfer",
      "expect": [
        "L_REQ",
        "RCV"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "SEND"
      ],
      "timeout_s": 60,
      "expect_off": [
        "MAT"
      ]
    },
    {
      "name": "설비 받기 완료",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "TR_REQ",
        "SEND"
      ],
      "timeout_s": 300
    },
    {
      "name": "로봇 놓기 완료",
      "action": "transfer_done",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID"
      ],
      "timeout_s": 60
    },
    {
      "name": "로봇 언도킹",
      "action": "undock",
      "expect": [
        "L_REQ",
        "MAT"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 300
    },
    {
      "name": "설비 종료",
      "expect": [
        "MAT"
      ],
      "output": [
        "VALID",
        "COMPT"
      ],
      "timeout_s": 10
    },
    {
      "name": "로봇 종료",
      "expect": [],
      "output": [],
      "timeout_s": 10
    }
  ],
  "signals": {
    "equipment_to_robot": [
      {
        "bit": 0,
        "name": "L_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 1,
        "name": "U_REQ",
        "behavior": "REQ"
      },
      {
        "bit": 2,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "MAT",
        "role": "material",
        "behavior": "STATE_MIRROR"
      },
      {
        "bit": 5,
        "name": "PAUSE",
        "role": "pause",
        "behavior": "FAULT"
      },
      {
        "bit": 6,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ],
    "robot_to_equipment": [
      {
        "bit": 0,
        "name": "PORT",
        "behavior": "DONT_CARE"
      },
      {
        "bit": 1,
        "name": "VALID",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 2,
        "name": "TR_REQ",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 3,
        "name": "SEND",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 4,
        "name": "RCV",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 5,
        "name": "COMPT",
        "behavior": "LEVEL_HOLD"
      },
      {
        "bit": 6,
        "name": "PAUSE",
        "behavior": "FAULT"
      },
      {
        "bit": 7,
        "name": "ERROR",
        "role": "error",
        "behavior": "FAULT"
      }
    ]
  }
}$j$, NULL, NULL);
