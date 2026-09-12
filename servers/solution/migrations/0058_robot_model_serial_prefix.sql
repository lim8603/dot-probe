-- 0058 — a robot model may carry its own serial prefix (design 3rd revision
-- D6, TASK-180 S10). The batch-create dialog is prefilled model > solution
-- setting (`batch.default_prefix.robot`); an empty column means "use the
-- setting". Equipment and payload types keep the setting only.

ALTER TABLE robot_models ADD COLUMN serial_prefix VARCHAR(40);

COMMENT ON COLUMN robot_models.serial_prefix IS
    'Serial prefix for units of this model (D6). NULL = the solution-wide default '
    '(solution_settings batch.default_prefix.robot). Prefill order: model > setting.';
