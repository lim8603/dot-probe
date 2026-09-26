-- 0080 — the restart option and the crash-loop state.
--
-- What the host agent does when a program it started dies on its own is the
-- operator's option per install: off / on_failure (the default) /
-- on_failure_rollback. Solution owns it and sends it to the agent. An agent that
-- stopped restarting a program that kept dying reports 'CrashLoop'.

ALTER TABLE sw_instances DROP CONSTRAINT sw_instances_state_check;

ALTER TABLE sw_instances
    ADD CONSTRAINT sw_instances_state_check
    CHECK (state IN ('Unknown', 'Running', 'Stopped', 'Unresponsive', 'Unreachable', 'CrashLoop'));

ALTER TABLE sw_instances
    ADD COLUMN restart_policy VARCHAR(30) NOT NULL DEFAULT 'on_failure'
    CHECK (restart_policy IN ('off', 'on_failure', 'on_failure_rollback'));

CREATE OR REPLACE VIEW sw_instances_list AS
SELECT
    i.id,
    i.artifact_id,
    COALESCE(ag.organization_id, i.organization_id) AS organization_id,
    (i.agent_instance_id IS NOT NULL)               AS organization_inherited,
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
    a.release_id         AS release_id,
    a.os                 AS os,
    a.package_hash       AS package_hash,
    r.package_id         AS package_id,
    p.name               AS package_name,
    r.version            AS release_version,
    p.target_device_type AS target_device_type,
    p.manufacturer_id    AS package_manufacturer_id,
    COALESCE(ago.name, o.name) AS organization_name,
    rb.serial_number     AS robot_serial_number,
    e.name               AS equipment_name,
    i.restart_policy
FROM sw_instances i
JOIN sw_release_artifacts a ON a.id = i.artifact_id
JOIN sw_releases r ON r.id = a.release_id
JOIN sw_packages p ON p.id = r.package_id
LEFT JOIN sw_instances ag ON ag.id = i.agent_instance_id
LEFT JOIN organizations ago ON ago.id = ag.organization_id
LEFT JOIN organizations o ON o.id = i.organization_id
LEFT JOIN robot_instances rb ON rb.id = i.robot_instance_id
LEFT JOIN equipments e ON e.id = i.equipment_id;
