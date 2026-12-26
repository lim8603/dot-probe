-- One row per emergency stop of the fleet's (ADR-088): which robots it stops, who
-- set, released and resumed it, and the robots not seen to go on since. A row an
-- earlier build wrote leaves the new columns empty, which reads as not known; that
-- build also kept each release as a row of its own, with `engaged` false and no
-- cause, which ends every stop before it.
--
-- `engaged` stays true until the resume, not only until the release: an earlier
-- build takes the last row for the whole latch, and holds the robots until then.
ALTER TABLE ledger.estop_latch
    ADD COLUMN stop_id       uuid        NOT NULL DEFAULT gen_random_uuid(),
    -- The one robot it stops; null = the whole fleet.
    ADD COLUMN robot_id      uuid,
    -- What set it: person, robot, equipment. `actor_sub` and `actor_role` are the
    -- person's; on a release row of an earlier build they are who released.
    ADD COLUMN actor_kind    text,
    ADD COLUMN released_sub  text,
    ADD COLUMN released_role text,
    ADD COLUMN released_at   timestamptz,
    ADD COLUMN resumed_sub   text,
    ADD COLUMN resumed_role  text,
    ADD COLUMN resumed_at    timestamptz,
    -- The resumed robots not seen free of the stop yet.
    ADD COLUMN owed          uuid[]      NOT NULL DEFAULT '{}';

CREATE UNIQUE INDEX estop_latch_stop ON ledger.estop_latch (stop_id);
