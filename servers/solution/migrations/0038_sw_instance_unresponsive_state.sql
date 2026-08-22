-- 0038 — add the 5th software-instance state: 'Unresponsive' (B46, TASK-160).
--
-- Until now the ledger's state was one of four (0029): Unknown / Running /
-- Stopped / Unreachable. 'Unreachable' carried two facts at once — "the agent
-- cannot be reached" and "the agent is fine but the program it launched is no
-- longer answering" — and a screen cannot open force-kill on the second while it
-- is indistinguishable from the first. B46 has the agent consult the OS process
-- list to split them: a launched process still alive in the OS but silent to the
-- lower-axis `Alive` probe reports as 'Unresponsive'. This widens the CHECK to
-- admit it. No data migration — no row can hold the new value until an agent
-- reports it.

ALTER TABLE sw_instances DROP CONSTRAINT sw_instances_state_check;

ALTER TABLE sw_instances
    ADD CONSTRAINT sw_instances_state_check
    CHECK (state IN ('Unknown', 'Running', 'Stopped', 'Unresponsive', 'Unreachable'));
