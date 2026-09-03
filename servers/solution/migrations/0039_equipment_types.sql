-- 0039 — equipment reference tier (ADR-062, TASK-173 S1).
--
-- Equipment becomes three layers: type (reference, global) -> instance
-- (global, `equipments`) -> placement (solution overlay, S2). This migration
-- creates the type tier and points every instance at a type.
--
-- Before: `equipments.equipment_type` was a free string naming one of the
-- seven code-constant kinds, and `manufacturer_id` sat on the instance because
-- there was no model tier (#146). After: the seven kinds become **system
-- type rows** (generic, undeletable), the manufacturer moves to the type, and
-- the instance keeps only what differs per unit.
--
-- Backfill is deliberately conservative — dev data only, nothing is thrown
-- away: instances with a manufacturer get a `(kind, manufacturer)` type of
-- their own, the rest fall to the generic system type of their kind, and any
-- kind string outside the seven gets a non-system type named after it.

CREATE TABLE equipment_types (
    id              UUID         PRIMARY KEY DEFAULT gen_random_uuid(),
    name            VARCHAR(200) NOT NULL UNIQUE,
    -- One of the code-constant kinds (`equipment_kinds.rs`) for the seeded
    -- rows; free text is tolerated so a site can name a kind the catalogue
    -- does not know yet (escape hatch — the client renders such kinds with
    -- the raw-JSON spec editor).
    kind            VARCHAR(30)  NOT NULL,
    -- Manufacturer = organization in its other role (ADR-030 Amendment 1).
    manufacturer_id UUID         REFERENCES organizations(id) ON DELETE RESTRICT,
    -- Shared spec of the model, shaped by the kind's JSON Schema.
    spec            JSONB        NOT NULL DEFAULT '{}',
    -- Seeded generic rows: cannot be deleted, `kind` cannot change.
    is_system       BOOLEAN      NOT NULL DEFAULT false,
    created_at      TIMESTAMPTZ  NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ  NOT NULL DEFAULT now()
);
CREATE INDEX idx_equipment_types_kind         ON equipment_types (kind);
CREATE INDEX idx_equipment_types_manufacturer ON equipment_types (manufacturer_id);

INSERT INTO equipment_types (name, kind, is_system) VALUES
    ('Charger',     'Charger',     true),
    ('SwapStation', 'SwapStation', true),
    ('Shutter',     'Shutter',     true),
    ('Door',        'Door',        true),
    ('Conveyor',    'Conveyor',    true),
    ('Elevator',    'Elevator',    true),
    ('Workstation', 'Workstation', true);

ALTER TABLE equipments ADD COLUMN type_id UUID REFERENCES equipment_types(id) ON DELETE RESTRICT;

-- Backfill 1: instances that named a manufacturer get a type per
-- (kind, manufacturer) so that fact survives the column move.
INSERT INTO equipment_types (name, kind, manufacturer_id)
SELECT DISTINCT ON (e.equipment_type, e.manufacturer_id)
       e.equipment_type || ' · ' || o.name, e.equipment_type, e.manufacturer_id
FROM equipments e
JOIN organizations o ON o.id = e.manufacturer_id
WHERE e.manufacturer_id IS NOT NULL
ORDER BY e.equipment_type, e.manufacturer_id
ON CONFLICT (name) DO NOTHING;

UPDATE equipments e
SET type_id = t.id
FROM equipment_types t
WHERE e.type_id IS NULL
  AND e.manufacturer_id IS NOT NULL
  AND t.manufacturer_id = e.manufacturer_id
  AND t.kind = e.equipment_type;

-- Backfill 2: the generic system row of the same kind (kind strings were
-- written in both cases historically — `Charger` by the console, `charger`
-- by the world IR — so match case-insensitively).
UPDATE equipments e
SET type_id = t.id
FROM equipment_types t
WHERE e.type_id IS NULL
  AND t.is_system
  AND lower(t.kind) = lower(e.equipment_type);

-- Backfill 3: kinds the catalogue does not know keep their name as a
-- non-system type.
INSERT INTO equipment_types (name, kind)
SELECT DISTINCT e.equipment_type, e.equipment_type
FROM equipments e
WHERE e.type_id IS NULL
ON CONFLICT (name) DO NOTHING;

UPDATE equipments e
SET type_id = t.id
FROM equipment_types t
WHERE e.type_id IS NULL
  AND t.name = e.equipment_type;

ALTER TABLE equipments ALTER COLUMN type_id SET NOT NULL;
CREATE INDEX idx_equipments_type ON equipments (type_id);

DROP INDEX IF EXISTS idx_equipments_manufacturer;
ALTER TABLE equipments
    DROP COLUMN manufacturer_id,
    DROP COLUMN equipment_type;

-- Read models. The instance row carries its type's kind under the old column
-- name so `filter[equipment_type]=Charger` keeps working; the type row carries
-- how many instances point at it (the master list shows that count).
CREATE VIEW equipment_rows AS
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
       e.created_at,
       e.updated_at
FROM equipments e
JOIN equipment_types t ON t.id = e.type_id;

CREATE VIEW equipment_type_rows AS
SELECT t.id,
       t.name,
       t.kind,
       t.manufacturer_id,
       t.spec,
       t.is_system,
       (SELECT count(*) FROM equipments e WHERE e.type_id = t.id) AS instance_count,
       t.created_at,
       t.updated_at
FROM equipment_types t;
