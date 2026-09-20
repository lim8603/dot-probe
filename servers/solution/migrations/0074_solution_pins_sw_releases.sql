-- B47 — the SW pin goes back to being a version pin.
--
-- ADR-020 §87 defines the Run Bundle manifest as "배경 버전@해시 + 오버레이 +
-- 트래픽 정책 + 로봇 배정 + **SW 패키지 버전들**", and rests the replay guarantee
-- on it. That held when `sw_package_ids` was written (0012): back then
-- `sw_packages` was the table that carried the version.
--
-- 0031 split the three tiers — family (`sw_packages`) → release
-- (`sw_releases`) → instance (`sw_instances`) — and renamed the versioned
-- table out from under the pin. Nothing changed in `solutions`, so the pin
-- silently became a pointer to a family with no version at all. The screen
-- drew `p.version` until `tsc -b` caught it, and since then it has shown a
-- bare name: honest, but unable to answer "which version was this frozen at".
--
-- The fix is the shape the other three master-data domains already use
-- (0073, ADR-063 결정 6): the solution **declares** (`sw_package_ids`, family)
-- and promotion **freezes** (`sw_release_pins`, that family's newest release
-- at that moment). A declaration stays readable as the intent — "this runs on
-- fleet-control" — while the pin answers "on 1.9.0".
--
-- Pin shape `[{ package_id, release_id, version }]`: the family id is carried
-- so the screen can name it from the dictionary it already holds, and the
-- version string is carried so a deleted release still says what ran.
ALTER TABLE solutions
    ADD COLUMN IF NOT EXISTS sw_release_pins JSONB NOT NULL DEFAULT '[]'::jsonb;

-- `solution_rows` flattens the whole solution row into the list type, so a
-- column the view does not carry makes the list 500 (0065 lists its columns
-- rather than `s.*` to make this a visible edit).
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
