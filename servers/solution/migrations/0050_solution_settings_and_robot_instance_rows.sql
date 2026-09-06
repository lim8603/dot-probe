-- 0050 — solution-wide settings and robot instance rows (TASK-176 ⑨ · design A
-- instance table, Master #190).
--
-- `solution_settings` is a key/value table for values that belong to the whole
-- solution server rather than to one row of master data. The first three keys
-- are the batch-creation serial prefixes (Master verdict 8: the operator types
-- a prefix, a caller that cannot ask uses the setting). Keys are whitelisted in
-- code (`entities::settings::KNOWN`); the table does not know what a key means.
--
-- `robot_instance_rows` gives a robot instance its two derived columns the
-- design table shows — where it is assigned (`placements`, from the solutions
-- whose live assignment rows name it) and what runs on it (`software`, from the
-- software instances bound to it). Both read-only; the base table is unchanged.

CREATE TABLE solution_settings (
    key        VARCHAR(100) PRIMARY KEY,
    value      JSONB        NOT NULL,
    updated_by UUID         REFERENCES users(id) ON DELETE SET NULL,
    updated_at TIMESTAMPTZ  NOT NULL DEFAULT now()
);

INSERT INTO solution_settings (key, value) VALUES
    ('batch.default_prefix.robot',     '"RBT-"'::jsonb),
    ('batch.default_prefix.equipment', '"EQP-"'::jsonb),
    ('batch.default_prefix.payload',   '"PLD-"'::jsonb);

CREATE VIEW robot_instance_rows AS
SELECT r.id,
       r.model_id,
       r.serial_number,
       r.capabilities_override,
       r.capability_params_override,
       r.seed_pose,
       r.organization_id,
       COALESCE(
           (SELECT jsonb_agg(jsonb_build_object(
                       'solution_id',   s.id,
                       'solution_name', s.name,
                       'lifecycle',     s.lifecycle)
                   ORDER BY s.lifecycle, s.name)
            FROM solutions s
            WHERE s.robot_assignments @> jsonb_build_array(
                      jsonb_build_object('instances', jsonb_build_array(r.id::text)))),
           '[]'::jsonb)      AS placements,
       COALESCE(
           (SELECT jsonb_agg(jsonb_build_object(
                       'package_name', l.package_name,
                       'version',      l.release_version,
                       'state',        l.state)
                   ORDER BY l.package_name)
            FROM sw_instances_list l
            WHERE l.robot_instance_id = r.id),
           '[]'::jsonb)      AS software,
       r.created_at,
       r.updated_at
FROM robot_instances r;
