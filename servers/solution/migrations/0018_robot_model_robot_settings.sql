-- What a robot model sets on its robots beside the deviation limits and the drive, by
-- group, in the shape the fleet hands over and the robots take. A key not there is a
-- value the model does not set: the robot runs by its own file's. Written by its own
-- route alone, so a save of the model's other columns leaves it as it stands. See
-- ADR-088.

ALTER TABLE public.robot_models
    ADD COLUMN robot_settings jsonb DEFAULT '{}'::jsonb NOT NULL;

COMMENT ON COLUMN public.robot_models.robot_settings IS 'The settings the model sets on its robots, by group; a key not there is not set. See ADR-088.';
