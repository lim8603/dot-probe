-- 0078 — a solution declares which payload types it carries (TASK-165 S3 ·
-- ADR-075 `payload_handling_covered`).
--
-- The declaration is what makes two gate checks judgeable: whether the roster
-- can handle what is carried (a pallet needs a forklift), and how wide a robot
-- is once loaded (the S2 geometry envelope). Shape follows the other master
-- declarations on the solution (0073): a JSONB array of id strings, no FK —
-- Postgres cannot key array elements, and the delete guard below is the real
-- protection. Payload types are not versioned, so there is no pin column.
ALTER TABLE solutions
    ADD COLUMN IF NOT EXISTS payload_ids JSONB NOT NULL DEFAULT '[]'::jsonb;

COMMENT ON COLUMN solutions.payload_ids IS
    'Declared payload types `["<uuid>", …]` (TASK-165 S3) — what this solution carries; the gate judges handling and loaded width against it.';

-- `solution_rows` lists its columns rather than `s.*` (0065) so that a new
-- column is an edit someone has to make instead of a silent 500.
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
       s.gate_waivers,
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

-- A declared payload type cannot be deleted from under the solution — the
-- same guard a robot model has against its rosters (`solution_count`, 0070).
DROP VIEW IF EXISTS payload_rows;
CREATE VIEW payload_rows AS
SELECT p.*,
       (SELECT count(*) FROM payload_instances i WHERE i.payload_id = p.id) AS instance_count,
       (SELECT count(*) FROM solutions s
         WHERE s.payload_ids @> jsonb_build_array(p.id::text))           AS solution_count
FROM payloads p;

COMMENT ON VIEW payload_rows IS
    'TASK-188: `payloads` plus `instance_count` and `solution_count` (solutions declaring the type, 0078). List, get and the delete refusal read this; writes go to `payloads`.';
