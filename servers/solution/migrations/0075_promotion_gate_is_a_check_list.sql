-- ADR-075 — the promotion gate is a check list.
--
-- Five booleans could not say what was checked: three of them (`replay`,
-- `benchmark`, `contract_test`) were written `true` by `promote` with no
-- engine behind them, and the two real ones had grown to hold six checks
-- between them with one string for every reason. The field list Master
-- gave in #209 has eighteen items and will keep growing, so the record
-- becomes a list: one element per check, with its group, severity and one
-- of four statuses — `passed`, `failed`, `skipped` (no engine or no data,
-- never a green light), `waived` (this solution excused this one check).
--
-- Element shape: { key, group, severity, status, detail, waiver_reason }.
ALTER TABLE promotion_gates
    ADD COLUMN IF NOT EXISTS checks JSONB NOT NULL DEFAULT '[]'::jsonb;

-- Old rows keep what they recorded. The three vacuous flags were never a
-- verdict, so they migrate as `skipped` rather than as a pass nobody ran.
UPDATE promotion_gates
SET checks = jsonb_build_array(
    jsonb_build_object(
        'key', 'route_connected', 'group', 'route_graph', 'severity', 'blocking',
        'status', CASE WHEN layout_integrity_passed THEN 'passed' ELSE 'failed' END,
        'detail', NULL, 'waiver_reason', NULL),
    jsonb_build_object(
        'key', 'background_assembles', 'group', 'ports_instructions', 'severity', 'blocking',
        'status', CASE WHEN layout_integrity_passed THEN 'passed' ELSE 'failed' END,
        'detail', layout_integrity_detail, 'waiver_reason', NULL),
    jsonb_build_object(
        'key', 'pins_resolve', 'group', 'ports_instructions', 'severity', 'blocking',
        'status', CASE WHEN compatibility_passed THEN 'passed' ELSE 'failed' END,
        'detail', NULL, 'waiver_reason', NULL),
    jsonb_build_object(
        'key', 'replay', 'group', 'simulation', 'severity', 'blocking',
        'status', 'skipped', 'detail', '기록 당시 검사 없음 (MS-006)', 'waiver_reason', NULL),
    jsonb_build_object(
        'key', 'benchmark', 'group', 'simulation', 'severity', 'blocking',
        'status', 'skipped', 'detail', '기록 당시 검사 없음 (MS-006)', 'waiver_reason', NULL),
    jsonb_build_object(
        'key', 'contract', 'group', 'simulation', 'severity', 'blocking',
        'status', 'skipped', 'detail', '기록 당시 검사 없음 (MS-006)', 'waiver_reason', NULL)
)
WHERE checks = '[]'::jsonb;

ALTER TABLE promotion_gates
    DROP COLUMN replay_passed,
    DROP COLUMN benchmark_passed,
    DROP COLUMN contract_test_passed,
    DROP COLUMN compatibility_passed,
    DROP COLUMN layout_integrity_passed,
    DROP COLUMN layout_integrity_detail;

-- A solution may excuse one check (Master #209: "옵션으로 예외 허용") without
-- force-approving the whole gate. Shape: [{ key, reason, waived_by, waived_at }].
ALTER TABLE solutions
    ADD COLUMN IF NOT EXISTS gate_waivers JSONB NOT NULL DEFAULT '[]'::jsonb;

-- `solution_rows` flattens the whole solution row into the list type, so a
-- column the view does not carry makes the list 500 (0065).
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
