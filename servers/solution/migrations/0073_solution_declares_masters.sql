-- TASK-162 ⓑ — a solution declares which work instructions and job templates
-- it is built on. ADR-065 gave the pins (`work_instruction_pins`,
-- `job_template_pins`) and everything that reads them: the reference sheet,
-- the delete guard, and the branch in `PUT /work-instructions/:id` that decides
-- between saving in place and cutting `version + 1`. Nothing ever wrote them,
-- so that branch has only ever taken the "in place" side in the product.
--
-- The missing half is the *declaration*. Protocols already have one shape for
-- this: the overlay holds the reference and promotion turns it into a pin at
-- the head version (ADR-063 결정 6). Work instructions and job templates have
-- no overlay to hold a reference, so the declaration lives on the solution —
-- ADR-030 결정: 조직 → 작업지시서 → 솔루션 and 조직 → 작업양식 → 솔루션 are two
-- separate routes, and this is where each one lands.
--
-- Shape follows `sw_package_ids`: a JSONB array of id strings, no FK (Postgres
-- cannot key array elements, and the delete guard below is the real protection).
ALTER TABLE solutions
    ADD COLUMN IF NOT EXISTS work_instruction_ids JSONB NOT NULL DEFAULT '[]'::jsonb,
    ADD COLUMN IF NOT EXISTS job_template_ids     JSONB NOT NULL DEFAULT '[]'::jsonb;

-- `solution_rows` flattens the whole solution row into the list type, so the
-- list 500s the moment the table gains a column the view does not carry. 0065
-- lists its columns rather than `s.*` precisely so that this is an edit
-- someone has to make instead of a silence.
DROP VIEW IF EXISTS solution_rows;
CREATE VIEW solution_rows AS
SELECT s.id,
       s.name,
       s.map_id,
       s.map_version_id,
       s.world_pack_hash,
       s.robot_assignments,
       s.policy_json,
       s.sw_package_ids,
       s.state,
       s.lifecycle,
       s.environment_profile,
       s.organization_id,
       s.protocol_pins,
       s.work_instruction_pins,
       s.job_template_pins,
       s.work_instruction_ids,
       s.job_template_ids,
       s.sim_order_sw_instance_id,
       s.sim_robot_sw_instance_id,
       s.created_at,
       s.updated_at,
       s.version,
       m.name            AS map_name,
       pinned.version_no AS map_version_no,
       latest.version_no AS map_latest_version_no
FROM solutions s
JOIN maps m ON m.id = s.map_id
LEFT JOIN map_versions pinned ON pinned.id = s.map_version_id
CROSS JOIN LATERAL (
    SELECT max(v.version_no) AS version_no
    FROM map_versions v
    WHERE v.map_id = s.map_id
) latest;

-- The reference counts now see declarations too. Before this, a draft could
-- never reference either domain (pins are written at promotion), so
-- `referenced_by_draft` was structurally always 0 and the delete guard let a
-- pack go while a draft was built on it. Protocols count the same two ways —
-- placement for a draft, pin for a live one (`protocols::referenced_by`).
DROP VIEW IF EXISTS work_instruction_rows;
CREATE VIEW work_instruction_rows AS
SELECT p.id,
       p.name,
       p.pack_hash,
       p.version,
       p.zone_binding,
       p.organization_id,
       refs.total AS referenced_by_count,
       refs.live  AS referenced_by_live,
       refs.draft AS referenced_by_draft,
       p.created_at,
       p.updated_at
FROM work_instruction_packs p
CROSS JOIN LATERAL (
    SELECT count(*)                                     AS total,
           count(*) FILTER (WHERE lifecycle <> 'draft') AS live,
           count(*) FILTER (WHERE lifecycle = 'draft')  AS draft
      FROM solutions s
     WHERE s.work_instruction_pins @> jsonb_build_array(jsonb_build_object('pack_id', p.id::text))
        OR s.work_instruction_ids  @> jsonb_build_array(p.id::text)
) refs;

DROP VIEW IF EXISTS job_template_rows;
CREATE VIEW job_template_rows AS
SELECT j.id,
       j.name,
       j.description,
       j.mission_skeleton,
       j.organization_id,
       j.version,
       refs.total AS referenced_by_count,
       refs.live  AS referenced_by_live,
       refs.draft AS referenced_by_draft,
       j.created_at,
       j.updated_at
FROM job_templates j
CROSS JOIN LATERAL (
    SELECT count(*)                                     AS total,
           count(*) FILTER (WHERE lifecycle <> 'draft') AS live,
           count(*) FILTER (WHERE lifecycle = 'draft')  AS draft
      FROM solutions s
     WHERE s.job_template_pins @> jsonb_build_array(jsonb_build_object('template_id', j.id::text))
        OR s.job_template_ids  @> jsonb_build_array(j.id::text)
) refs;
