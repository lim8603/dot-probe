-- 0102 — the start options on the list rows (ADR-048 Amendment 8).
--
-- The console reads many rows at once: the install list shows each install's effective value,
-- an install's detail names its neighbours on the same host in start order, and a package's
-- save confirmation names the installs that keep their own value. One read per row would not
-- scale to a 200-robot site, so the lists carry the values.
--
-- `sw_packages_list.autostart` is the package-wide value. `sw_instances_list.autostart` is what
-- the host agent gets — each override where set, the package value otherwise — and NULL where no
-- agent starts the install: the agent row itself and a row registered with no agent.
-- `autostart_overridden` names the overridden fields with the API's field names.
--
-- Both views only gain columns at the end, so `CREATE OR REPLACE` keeps their dependants.

CREATE OR REPLACE VIEW sw_packages_list AS
SELECT
    p.id,
    p.name,
    p.target_device_type,
    p.description,
    p.manufacturer_id,
    mo.name AS manufacturer_name,
    p.created_at,
    p.updated_at,
    (SELECT COUNT(*) FROM sw_releases r WHERE r.package_id = p.id)          AS release_count,
    (SELECT r.version FROM sw_releases r WHERE r.package_id = p.id
      ORDER BY r.created_at DESC, r.version DESC LIMIT 1)                   AS latest_version,
    (SELECT COUNT(*)
       FROM sw_instances i
       JOIN sw_release_artifacts a ON a.id = i.artifact_id
       JOIN sw_releases r ON r.id = a.release_id
      WHERE r.package_id = p.id)                                           AS instance_count,
    (SELECT COALESCE(STRING_AGG(DISTINCT a.os, ',' ORDER BY a.os), '')
       FROM sw_release_artifacts a
       JOIN sw_releases r ON r.id = a.release_id
      WHERE r.package_id = p.id)                                           AS os_list,
    jsonb_build_object(
        'enabled',             p.autostart_enabled,
        'start_delay_secs',    p.autostart_delay_secs,
        'start_order',         p.autostart_order,
        'after_agent_restart', p.autostart_after_agent_restart
    )                                                                      AS autostart
FROM sw_packages p
LEFT JOIN organizations mo ON mo.id = p.manufacturer_id;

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
    i.restart_policy,
    i.service_url,
    i.console_url,
    CASE WHEN i.agent_instance_id IS NOT NULL THEN jsonb_build_object(
        'enabled',             COALESCE(i.autostart_enabled, p.autostart_enabled),
        'start_delay_secs',    COALESCE(i.autostart_delay_secs, p.autostart_delay_secs),
        'start_order',         COALESCE(i.autostart_order, p.autostart_order),
        'after_agent_restart', COALESCE(i.autostart_after_agent_restart,
                                        p.autostart_after_agent_restart)
    ) END AS autostart,
    ARRAY_REMOVE(ARRAY[
        CASE WHEN i.autostart_enabled IS NOT NULL THEN 'enabled' END,
        CASE WHEN i.autostart_delay_secs IS NOT NULL THEN 'start_delay_secs' END,
        CASE WHEN i.autostart_order IS NOT NULL THEN 'start_order' END,
        CASE WHEN i.autostart_after_agent_restart IS NOT NULL THEN 'after_agent_restart' END
    ], NULL)::TEXT[] AS autostart_overridden
FROM sw_instances i
JOIN sw_release_artifacts a ON a.id = i.artifact_id
JOIN sw_releases r ON r.id = a.release_id
JOIN sw_packages p ON p.id = r.package_id
LEFT JOIN sw_instances ag ON ag.id = i.agent_instance_id
LEFT JOIN organizations ago ON ago.id = ag.organization_id
LEFT JOIN organizations o ON o.id = i.organization_id
LEFT JOIN robot_instances rb ON rb.id = i.robot_instance_id
LEFT JOIN equipments e ON e.id = i.equipment_id;
