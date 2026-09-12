-- 0056 — robot kinds become the seven the form offers, plus `drive` and
-- `multi_load` (design 3rd revision 4.x · D2 · D3, TASK-180 S7).
--
-- Before: `robot_kind` was a coarse family (mobile · fixed · humanoid ·
-- quadruped) and the vendor-ish label lived in free-text `robot_type`
-- ("AMR", "AGV", …) — two fields for one question. After: **one combo of
-- seven** — agv · amr · forklift · cobot · manipulator · humanoid · quadruped —
-- and the family is derived from it in code (`robot_models::family_of`).
-- `robot_type` stays as an optional label for whoever still sends it.
--
-- `drive` is the drive type the kind allows (mobile = differential · steering
-- · mecanum · omni / fixed = none / humanoid = bipedal / quadruped =
-- quadrupedal). `multi_load` = the model carries more than one payload at a
-- time; off means the slot array is at most one cell.

ALTER TABLE robot_models DROP CONSTRAINT IF EXISTS robot_models_robot_kind_check;

-- The two old families map to their most common member; the site renames
-- what differs (the form now offers the seven).
UPDATE robot_models SET robot_kind = 'amr'   WHERE robot_kind = 'mobile';
UPDATE robot_models SET robot_kind = 'cobot' WHERE robot_kind = 'fixed';

ALTER TABLE robot_models
    ALTER COLUMN robot_kind SET DEFAULT 'amr',
    ADD CONSTRAINT robot_models_robot_kind_check CHECK (robot_kind IN
        ('agv', 'amr', 'forklift', 'cobot', 'manipulator', 'humanoid', 'quadruped')),
    ADD COLUMN drive      VARCHAR(40),
    ADD COLUMN multi_load BOOLEAN NOT NULL DEFAULT false,
    ALTER COLUMN robot_type DROP NOT NULL;

UPDATE robot_models
SET multi_load = true
WHERE jsonb_array_length(COALESCE(payload_slots->'cells', '[]'::jsonb)) > 1;

COMMENT ON COLUMN robot_models.robot_kind IS
    'One of seven (0056): agv · amr · forklift (mobile) · cobot · manipulator (fixed) · humanoid · quadruped. '
    'The family decides the instance fields (seed pose vs install pose) and the drive options.';
COMMENT ON COLUMN robot_models.drive IS
    'Drive type from the kind''s allowed set (D2): mobile = differential · steering · mecanum · omni, '
    'humanoid = bipedal, quadruped = quadrupedal; NULL for fixed kinds.';
COMMENT ON COLUMN robot_models.multi_load IS
    'Carries more than one payload at a time. Off = payload_slots holds at most one cell.';
