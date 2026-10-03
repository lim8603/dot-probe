-- 0098 — a software update a person stops is `cancelled`, not `abandoned`
-- (ADR-048 Amendment 7).
--
-- Stopping an update is a person's choice, and it ends the fleet's hold as a
-- cancellation rather than a failure. The status takes the same name the
-- console and the fleet use for it.

ALTER TABLE sw_update_signals
    DROP CONSTRAINT sw_update_signals_status;

UPDATE sw_update_signals
   SET status = 'cancelled'
 WHERE status = 'abandoned';

ALTER TABLE sw_update_signals
    ADD CONSTRAINT sw_update_signals_status
    CHECK (status IN ('pending', 'installing', 'installed', 'failed', 'cancelled'));

DROP INDEX idx_sw_update_signals_unreported;

CREATE INDEX idx_sw_update_signals_unreported
    ON sw_update_signals (completed_at)
    WHERE status IN ('installed', 'failed', 'cancelled') AND fleet_reported_at IS NULL;
