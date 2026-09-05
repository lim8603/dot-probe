-- 0047 — master-data additions from the design 2nd-revision request (TASK-176,
-- ADR-066, #188).
--
-- Robot models: physical envelope (W/D/H mm, max payload kg), free-vocabulary
-- battery/comm, a coarse `robot_kind`, and `payload_slots` — a CellArray (ADR-066)
-- of what the robot can carry. Equipment types: `ports` — the same CellArray,
-- declaring the port layout a placement is instantiated with. Users: `contact`.
--
-- Numbers and units are stored separately (column name carries the unit); the
-- client renders the unit tag. Old rows read as NULL / no slots.

ALTER TABLE robot_models
    ADD COLUMN width_mm       INTEGER CHECK (width_mm  IS NULL OR width_mm  > 0),
    ADD COLUMN depth_mm       INTEGER CHECK (depth_mm  IS NULL OR depth_mm  > 0),
    ADD COLUMN height_mm      INTEGER CHECK (height_mm IS NULL OR height_mm > 0),
    ADD COLUMN max_payload_kg DOUBLE PRECISION CHECK (max_payload_kg IS NULL OR max_payload_kg >= 0),
    ADD COLUMN battery        VARCHAR(100),
    ADD COLUMN comm           VARCHAR(100),
    -- mobile (AGV · AMR · forklift-type) · fixed (cobot · industrial arm) ·
    -- humanoid · quadruped. `robot_type` stays the vendor/model-level label.
    ADD COLUMN robot_kind     VARCHAR(20) NOT NULL DEFAULT 'mobile'
        CHECK (robot_kind IN ('mobile', 'fixed', 'humanoid', 'quadruped')),
    ADD COLUMN payload_slots  JSONB NOT NULL
        DEFAULT '{"rows":0,"cols":0,"levels":0,"cells":[]}'::jsonb;

ALTER TABLE equipment_types
    ADD COLUMN ports JSONB NOT NULL
        DEFAULT '{"rows":0,"cols":0,"levels":0,"cells":[]}'::jsonb;

-- Kind defaults for the seeded generic types: one port where material is
-- handed over, none where it is not. Sites edit their own types.
UPDATE equipment_types
SET ports = '{"rows":1,"cols":1,"levels":1,"cells":[{"id":"A1","row":0,"col":0,"level":0}]}'::jsonb
WHERE is_system AND kind IN ('Conveyor', 'Workstation', 'SwapStation');

-- The view is a plain projection of the table; recreate it with the new column.
DROP VIEW equipment_type_rows;
CREATE VIEW equipment_type_rows AS
SELECT t.id,
       t.name,
       t.kind,
       t.manufacturer_id,
       t.spec,
       t.ports,
       t.is_system,
       (SELECT count(*) FROM equipments e WHERE e.type_id = t.id) AS instance_count,
       t.created_at,
       t.updated_at
FROM equipment_types t;

ALTER TABLE users ADD COLUMN contact VARCHAR(300);
