-- 0096 — a software update is named by the fleet's hold ticket (ADR-084 D3).
--
-- The fleet repeats its readiness signal until it hears the outcome, and the
-- outcome travels the other way on an independent call, so a repeat sent before
-- the outcome can land after it. (robot, release) cannot tell that late repeat
-- from the next update of the same release, nor an old outcome from a newer
-- hold. The ticket can: the fleet's hold task id, the same on every repeat and
-- on every outcome for that hold, and kept across a fleet restart.
--
-- NULL = a row a fleet without tickets signalled (before this column, or an
-- older fleet); those keep the (robot, release) rule.

ALTER TABLE sw_update_signals
    ADD COLUMN hold_ticket UUID;

-- One row per hold: a repeat finds its row instead of making a second one.
CREATE UNIQUE INDEX uq_sw_update_signals_hold_ticket
    ON sw_update_signals (hold_ticket)
    WHERE hold_ticket IS NOT NULL;
