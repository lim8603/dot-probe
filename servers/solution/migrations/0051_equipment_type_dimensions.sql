-- 0051 — equipment types: physical envelope W/D/H (TASK-176 equipment slice ·
-- design 2nd revision A, #191).
--
-- The same shape as `robot_models` 0047: one integer column per axis, unit in
-- the column name, client renders the tag. Kind-specific specs (charger output,
-- belt width …) stay in `spec` (Master #188 — electrical spec is the site
-- drawing's, media is the protocol's; neither is a type column). Old rows read
-- as NULL / 「없음」.

ALTER TABLE equipment_types
    ADD COLUMN width_mm  INTEGER CHECK (width_mm  IS NULL OR width_mm  > 0),
    ADD COLUMN depth_mm  INTEGER CHECK (depth_mm  IS NULL OR depth_mm  > 0),
    ADD COLUMN height_mm INTEGER CHECK (height_mm IS NULL OR height_mm > 0);

-- The view is a plain projection of the table; recreate it with the new columns.
DROP VIEW equipment_type_rows;
CREATE VIEW equipment_type_rows AS
SELECT t.id,
       t.name,
       t.kind,
       t.manufacturer_id,
       t.spec,
       t.ports,
       t.width_mm,
       t.depth_mm,
       t.height_mm,
       t.is_system,
       (SELECT count(*) FROM equipments e WHERE e.type_id = t.id) AS instance_count,
       t.created_at,
       t.updated_at
FROM equipment_types t;
