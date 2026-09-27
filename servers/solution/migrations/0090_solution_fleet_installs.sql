-- 0090 — a solution names the fleet installs it runs on, and a redundant pair
-- belongs to its two installs (ADR-082).
--
-- Before: every solution went to the one fleet this server was configured with
-- (`FLEET_GRPC_URL`), and `fleet_pairs` knew only two host names. A site with a
-- fleet per floor had nothing that said which fleet a solution runs on.
--
-- After: a solution points at its fleet install the way it points at its
-- simulators (0059). With redundancy on it points at a second install, the
-- backup, and the {main, backup} pair keeps one `fleet_pairs` row that every
-- solution choosing the same two shares: the lease, its generation and the
-- standby database state outlive a switch to a new version of the solution.
-- A solution that names no fleet install runs on the default fleet, as before.

ALTER TABLE solutions
    -- RESTRICT, like the simulator pointers: deleting the install a solution
    -- runs on must fail loudly.
    ADD COLUMN fleet_sw_instance_id UUID REFERENCES sw_instances (id) ON DELETE RESTRICT,
    -- NULL = redundancy off.
    ADD COLUMN fleet_backup_sw_instance_id UUID REFERENCES sw_instances (id) ON DELETE RESTRICT,
    ADD CONSTRAINT solutions_fleet_backup_needs_a_main CHECK (
        fleet_backup_sw_instance_id IS NULL
        OR (fleet_sw_instance_id IS NOT NULL
            AND fleet_backup_sw_instance_id <> fleet_sw_instance_id)
    );

COMMENT ON COLUMN solutions.fleet_sw_instance_id IS
    'Fleet install this solution runs on (ADR-082); with redundancy on, the main. NULL = the default fleet.';
COMMENT ON COLUMN solutions.fleet_backup_sw_instance_id IS
    'Backup fleet install when redundancy is on (ADR-082); NULL = redundancy off.';

-- Starting a solution asks which other solution uses the same install.
CREATE INDEX idx_solutions_fleet_sw_instance ON solutions (fleet_sw_instance_id)
    WHERE fleet_sw_instance_id IS NOT NULL;
CREATE INDEX idx_solutions_fleet_backup_sw_instance ON solutions (fleet_backup_sw_instance_id)
    WHERE fleet_backup_sw_instance_id IS NOT NULL;

-- Where the install is reached when the host address and default port are not
-- it: a changed port, or an address the browser reaches differently. NULL =
-- derived from the host address.
ALTER TABLE sw_instances
    ADD COLUMN service_url TEXT,
    ADD COLUMN console_url TEXT;

-- A pair has a main and a backup now, so its columns say which: `host_a` and
-- `host_b` (0087) and each host's database (0089) are renamed after them. A pair
-- made through the pair API lists its first host as the main.
ALTER TABLE fleet_pairs RENAME COLUMN host_a TO main_host;
ALTER TABLE fleet_pairs RENAME COLUMN host_b TO backup_host;
ALTER TABLE fleet_pairs RENAME COLUMN db_a TO main_db;
ALTER TABLE fleet_pairs RENAME COLUMN db_b TO backup_db;
ALTER TABLE fleet_pairs RENAME COLUMN db_a_taken TO main_db_taken;
ALTER TABLE fleet_pairs RENAME COLUMN db_b_taken TO backup_db_taken;
ALTER TABLE fleet_pairs RENAME COLUMN db_a_error TO main_db_error;
ALTER TABLE fleet_pairs RENAME COLUMN db_b_error TO backup_db_error;

-- A pair made from installs names them; one made through the pair API keeps
-- both NULL. An install belongs to one pair at most: each column is UNIQUE
-- here, and the save that makes pairs refuses an install already in another
-- pair's other column. The first lease goes to the main unless it stays silent.
ALTER TABLE fleet_pairs
    ADD COLUMN main_install_id UUID UNIQUE REFERENCES sw_instances (id) ON DELETE RESTRICT,
    ADD COLUMN backup_install_id UUID UNIQUE REFERENCES sw_instances (id) ON DELETE RESTRICT,
    ADD CONSTRAINT fleet_pairs_installs_together CHECK (
        (main_install_id IS NULL) = (backup_install_id IS NULL)
        AND main_install_id <> backup_install_id
    );

COMMENT ON COLUMN fleet_pairs.main_install_id IS
    'Main fleet install of a pair made by a solution save (ADR-082); main_host is its host. NULL for a pair made through the pair API.';
COMMENT ON COLUMN fleet_pairs.backup_install_id IS
    'Backup fleet install of a pair made by a solution save (ADR-082); backup_host is its host.';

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
    i.console_url
FROM sw_instances i
JOIN sw_release_artifacts a ON a.id = i.artifact_id
JOIN sw_releases r ON r.id = a.release_id
JOIN sw_packages p ON p.id = r.package_id
LEFT JOIN sw_instances ag ON ag.id = i.agent_instance_id
LEFT JOIN organizations ago ON ago.id = ag.organization_id
LEFT JOIN organizations o ON o.id = i.organization_id
LEFT JOIN robot_instances rb ON rb.id = i.robot_instance_id
LEFT JOIN equipments e ON e.id = i.equipment_id;

-- `solution_rows` lists its columns (0065), so the two new ones are added here.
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
       s.fleet_sw_instance_id,
       s.fleet_backup_sw_instance_id,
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
