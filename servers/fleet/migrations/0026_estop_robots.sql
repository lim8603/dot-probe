-- A stop of the whole fleet is released and resumed also while no robot has been
-- named to the fleet yet, just after it started. The robots it stopped are told
-- so once they come, so the row keeps who they are (ADR-088).
ALTER TABLE ledger.estop_latch
    -- The robots of the fleet while a stop of all of them stood; empty on a stop
    -- of one robot, and on a row an earlier build wrote.
    ADD COLUMN robots       uuid[] NOT NULL DEFAULT '{}',
    -- The order the releases and resumes were made in, which a clock set back does
    -- not tell; null on a row an earlier build wrote.
    ADD COLUMN released_seq bigint,
    ADD COLUMN resumed_seq  bigint;

CREATE SEQUENCE ledger.estop_deeds;

-- A fleet older than this one reads a ledger of it wrong rather than not at all, so
-- it does not take it over (ADR-077 Amendment 1): it takes the last stop for the only
-- one and lets go the robots of those before, and it passes over what an order's
-- bindings say of a changed destination and of a payload being put away, so it
-- delivers to the first destination and reports a withdrawn order done.
UPDATE ledger.compat SET min_reader = GREATEST(min_reader, 26);
