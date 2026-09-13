-- 0065 — what a solution list row says about its background (TASK-178 S1-a).
--
-- The list gives each solution one line: organization · background name @ vN ·
-- robots. `solutions` holds the pinned version's id — not its number, and not
-- the background's name — so the screen would have had to fetch every
-- background and every version list to spell one line out.
--
-- `map_latest_version_no` is the newest published number of the same
-- background. Pinned < latest is what the list calls 「업데이트 가능」: a newer
-- drawing exists and this solution is not built on it. The pin never moves by
-- itself (ADR-020 §4); the flag only says someone could re-pin.
--
-- Columns are listed, not `s.*`: Postgres expands `*` when the view is
-- created, so a column added to `solutions` later would silently be missing
-- here. Listing them turns that into a visible edit.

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
