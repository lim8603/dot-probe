-- 0057 — the generic → real type swap becomes one axis for the three unit
-- tiers (ADR-069, TASK-180 S8).
--
-- Robot models and payload types get the generic marker equipment types have
-- had since 0039 (`is_system`): a seeded row that stands for "vendor not
-- decided yet", undeletable, and never a swap *target* for a unit that already
-- points at a real type. No rows are seeded here — which generic robots and
-- payloads ship is a master-data decision still open; the column makes the
-- rule enforceable the moment one is.
--
-- The three unit tables record the swap: `type_swapped_from` =
-- `{ id, name, at, by }` of the type the unit pointed at before its last swap.
-- One record, not a list — the ADR has no undo (swap again instead).

ALTER TABLE robot_models ADD COLUMN is_system BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE payloads     ADD COLUMN is_system BOOLEAN NOT NULL DEFAULT false;

COMMENT ON COLUMN robot_models.is_system IS
    'Seeded generic model ("vendor not decided yet", ADR-069): undeletable; a unit on a real model '
    'is not swapped back to one. No seed rows yet — the set of generic robots is still to be decided.';
COMMENT ON COLUMN payloads.is_system IS
    'Seeded generic payload type (ADR-069): undeletable; a unit on a real type is not swapped back '
    'to one. No seed rows yet.';

ALTER TABLE robot_instances   ADD COLUMN type_swapped_from JSONB;
ALTER TABLE payload_instances ADD COLUMN type_swapped_from JSONB;
ALTER TABLE equipments        ADD COLUMN type_swapped_from JSONB;

COMMENT ON COLUMN robot_instances.type_swapped_from IS
    '{ id, name, at, by } of the model this unit pointed at before its last 「모델 교체」 (ADR-069). '
    'NULL = never swapped. Overwritten by the next swap — no undo.';
COMMENT ON COLUMN payload_instances.type_swapped_from IS
    '{ id, name, at, by } of the payload type before the last 「타입 교체」 (ADR-069). NULL = never swapped.';
COMMENT ON COLUMN equipments.type_swapped_from IS
    '{ id, name, at, by } of the equipment type before the last 「타입 교체」 (ADR-069). NULL = never swapped.';

-- The read models carry the record. CREATE OR REPLACE may only append
-- columns, so it rides at the end of each list (0050 · 0055 bodies restated).
CREATE OR REPLACE VIEW robot_instance_rows AS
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
       r.updated_at,
       r.type_swapped_from
FROM robot_instances r;

CREATE OR REPLACE VIEW equipment_rows AS
WITH placed AS (
    SELECT e.id,
           COALESCE(
               (SELECT jsonb_agg(jsonb_build_object(
                           'solution_id',   s.id,
                           'solution_name', s.name,
                           'map_id',        s.map_id,
                           'lifecycle',     s.lifecycle)
                       ORDER BY s.lifecycle, s.name)
                FROM overlays o
                JOIN solutions s ON s.id = o.solution_id
                WHERE o.data->'equipments' @> jsonb_build_array(jsonb_build_object('equipment_id', e.id::text))),
               '[]'::jsonb) AS placements
    FROM equipments e
)
SELECT e.id,
       e.name,
       e.type_id,
       t.name            AS type_name,
       t.kind            AS equipment_type,
       t.manufacturer_id,
       t.is_system       AS type_is_system,
       e.properties,
       e.capabilities,
       e.organization_id,
       e.ports,
       (jsonb_array_length(e.ports)
        <> jsonb_array_length(COALESCE(t.ports->'cells', '[]'::jsonb))) AS ports_mismatch,
       p.placements,
       (jsonb_array_length(p.placements) > 0) AS placed,
       e.created_at,
       e.updated_at,
       e.type_swapped_from
FROM equipments e
JOIN equipment_types t ON t.id = e.type_id
JOIN placed p ON p.id = e.id;
