-- The host agent an update's install was sent to (`sw_instances.agent_id`), so
-- that an install whose end was not heard is asked after there and nowhere else:
-- the robot's software may be tied to another agent meanwhile. Not a foreign key:
-- the agent's row may be removed, and that is no word that the install ended.
-- NULL = nothing was sent yet.
ALTER TABLE sw_update_signals ADD COLUMN agent_id text;
