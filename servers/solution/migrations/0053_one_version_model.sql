-- 0053 — master data shares one version model (ADR-065 + Amendment 1,
-- TASK-177 S0 #192): head + snapshots + pins for protocols, work
-- instructions and job templates, the way backgrounds already work.
--
-- A version row says who published it and where it came from — a saved edit,
-- a restore (`restored_from` = the version re-published) — and how many
-- non-draft solutions pin exactly that version. Nobody writes a note.

-- ── protocols: snapshots gain publisher + origin ─────────────────────────────
ALTER TABLE protocol_versions
    ADD COLUMN created_by    UUID REFERENCES users (id) ON DELETE SET NULL,
    ADD COLUMN restored_from INT CHECK (restored_from IS NULL OR restored_from > 0);

CREATE VIEW protocol_version_rows AS
SELECT v.protocol_id,
       v.version,
       v.name,
       v.medium,
       v.active_low,
       v.body,
       v.restored_from,
       v.created_by,
       u.username AS created_by_name,
       (SELECT count(*) FROM solutions s
         WHERE s.lifecycle <> 'draft'
           AND s.protocol_pins @> jsonb_build_array(
                 jsonb_build_object('protocol_id', v.protocol_id::text, 'version', v.version)))
           AS referenced_by,
       v.created_at
FROM protocol_versions v
LEFT JOIN users u ON u.id = v.created_by;

-- ── solutions: pins for the two domains that had none ────────────────────────
-- `[{ "pack_id": "<uuid>", "version": n }]` / `[{ "template_id": "<uuid>", "version": n }]`.
-- Nothing writes them yet — a solution does not reference a work instruction or
-- a job template anywhere (orders do, at run time). The columns exist so the
-- reference count, `/pins` and the edit rule are one shape across the four
-- domains; the writer arrives with the order axis (TASK-060 · TASK-178).
ALTER TABLE solutions
    ADD COLUMN work_instruction_pins JSONB NOT NULL DEFAULT '[]'::jsonb,
    ADD COLUMN job_template_pins     JSONB NOT NULL DEFAULT '[]'::jsonb;

-- ── work instructions: approval workflow → head + snapshots ──────────────────
CREATE TABLE work_instruction_versions (
    pack_id       UUID         NOT NULL REFERENCES work_instruction_packs (id) ON DELETE CASCADE,
    version       INT          NOT NULL CHECK (version >= 1),
    name          VARCHAR(200) NOT NULL,
    pack_hash     VARCHAR(64)  NOT NULL,
    -- `[{ "step_type", "parameters" }]` in sequence order — the content the hash covers.
    steps         JSONB        NOT NULL DEFAULT '[]'::jsonb,
    zone_binding  JSONB,
    created_by    UUID         REFERENCES users (id) ON DELETE SET NULL,
    restored_from INT          CHECK (restored_from IS NULL OR restored_from > 0),
    created_at    TIMESTAMPTZ  NOT NULL DEFAULT now(),
    PRIMARY KEY (pack_id, version)
);

ALTER TABLE work_instruction_packs ADD COLUMN version INT NOT NULL DEFAULT 1;

-- Family → head. The newest pack of a family (by creation) becomes the head;
-- every pack of the family becomes a snapshot v1..vn in creation order; a job
-- template step that referenced an older pack now references the head; the
-- older packs go. "Superseded" is what "not the head" already means.
DO $$
DECLARE
    fam RECORD;
    pk  RECORD;
    head_id UUID;
    n INT;
BEGIN
    FOR fam IN SELECT family_id FROM work_instruction_packs GROUP BY family_id LOOP
        SELECT id INTO head_id FROM work_instruction_packs
         WHERE family_id = fam.family_id ORDER BY created_at DESC, id DESC LIMIT 1;
        n := 0;
        FOR pk IN SELECT * FROM work_instruction_packs
                   WHERE family_id = fam.family_id ORDER BY created_at ASC, id ASC LOOP
            n := n + 1;
            INSERT INTO work_instruction_versions
                (pack_id, version, name, pack_hash, steps, zone_binding, created_by, created_at)
            SELECT head_id, n, pk.name, pk.pack_hash,
                   COALESCE((SELECT jsonb_agg(jsonb_build_object('step_type', s.step_type,
                                                                 'parameters', s.parameters)
                                              ORDER BY s.sequence)
                               FROM instruction_steps s WHERE s.pack_id = pk.id), '[]'::jsonb),
                   pk.zone_binding, pk.approved_by, COALESCE(pk.approved_at, pk.updated_at);
            IF pk.id <> head_id THEN
                UPDATE job_templates
                   SET mission_skeleton = (
                       SELECT COALESCE(jsonb_agg(
                                CASE WHEN st->>'pack_id' = pk.id::text
                                     THEN jsonb_set(st, '{pack_id}', to_jsonb(head_id::text))
                                     ELSE st END ORDER BY ord), '[]'::jsonb)
                         FROM jsonb_array_elements(mission_skeleton) WITH ORDINALITY t(st, ord))
                 WHERE jsonb_typeof(mission_skeleton) = 'array'
                   AND mission_skeleton @> jsonb_build_array(jsonb_build_object('pack_id', pk.id::text));
                DELETE FROM instruction_steps WHERE pack_id = pk.id;
                DELETE FROM work_instruction_packs WHERE id = pk.id;
            END IF;
        END LOOP;
        UPDATE work_instruction_packs SET version = n WHERE id = head_id;
    END LOOP;
END $$;

DROP INDEX IF EXISTS idx_work_instruction_packs_family;
ALTER TABLE work_instruction_packs
    DROP COLUMN approval_state,
    DROP COLUMN approved_by,
    DROP COLUMN approved_at,
    DROP COLUMN family_id;

-- The read surface: no `pack_data` blob, plus who references the head.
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
) refs;

CREATE VIEW work_instruction_version_rows AS
SELECT v.pack_id,
       v.version,
       v.name,
       v.pack_hash,
       v.steps,
       v.zone_binding,
       v.restored_from,
       v.created_by,
       u.username AS created_by_name,
       (SELECT count(*) FROM solutions s
         WHERE s.lifecycle <> 'draft'
           AND s.work_instruction_pins @> jsonb_build_array(
                 jsonb_build_object('pack_id', v.pack_id::text, 'version', v.version)))
           AS referenced_by,
       v.created_at
FROM work_instruction_versions v
LEFT JOIN users u ON u.id = v.created_by;

-- ── job templates: snapshots (the head's `version` already counts saves) ─────
CREATE TABLE job_template_versions (
    template_id      UUID         NOT NULL REFERENCES job_templates (id) ON DELETE CASCADE,
    version          INT          NOT NULL CHECK (version >= 1),
    name             VARCHAR(200) NOT NULL,
    description      TEXT,
    mission_skeleton JSONB        NOT NULL DEFAULT '[]'::jsonb,
    created_by       UUID         REFERENCES users (id) ON DELETE SET NULL,
    restored_from    INT          CHECK (restored_from IS NULL OR restored_from > 0),
    created_at       TIMESTAMPTZ  NOT NULL DEFAULT now(),
    PRIMARY KEY (template_id, version)
);

-- Every existing head becomes its own current snapshot; earlier saves were
-- never kept, so history starts here.
INSERT INTO job_template_versions (template_id, version, name, description, mission_skeleton, created_at)
SELECT id, version, name, description, mission_skeleton, updated_at FROM job_templates;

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
) refs;

CREATE VIEW job_template_version_rows AS
SELECT v.template_id,
       v.version,
       v.name,
       v.description,
       v.mission_skeleton,
       v.restored_from,
       v.created_by,
       u.username AS created_by_name,
       (SELECT count(*) FROM solutions s
         WHERE s.lifecycle <> 'draft'
           AND s.job_template_pins @> jsonb_build_array(
                 jsonb_build_object('template_id', v.template_id::text, 'version', v.version)))
           AS referenced_by,
       v.created_at
FROM job_template_versions v
LEFT JOIN users u ON u.id = v.created_by;
