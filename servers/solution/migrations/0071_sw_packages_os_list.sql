-- B67 — the package (family) row carries its supported OS set.
--
-- `os` is declared per release artifact (0031); a release folds its artifacts into
-- `os_list` (`sw_releases_list`). The family had no such column, so the detail banner
-- "manufacturer · target · supported OS" could not fill its third slot. Derived in the
-- view like `release_count` — never a column that could drift from the artifacts.
-- Same shape as the release fold (`STRING_AGG ... ORDER BY os`, '' when nothing), so
-- `parseOsList` on the client reads both.
DROP VIEW sw_packages_list;
CREATE VIEW sw_packages_list AS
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
      WHERE r.package_id = p.id)                                           AS os_list
FROM sw_packages p
LEFT JOIN organizations mo ON mo.id = p.manufacturer_id;
