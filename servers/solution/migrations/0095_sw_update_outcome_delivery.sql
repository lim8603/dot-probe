-- 0095 — a software update's outcome stays owed to the fleet until it answers.
--
-- The fleet holds a robot at its service point from the readiness signal until
-- it hears how the update ended. An outcome the fleet never heard keeps the
-- robot held with nobody told, so every outcome (installed, failed, abandoned)
-- is sent until the fleet answers, and `fleet_reported_at` records that answer.
-- NULL = still owed; the install worker resends those rows on every tick.
--
-- `abandoned` is the outcome a person chooses when an install failed (or never
-- started) and the robot should go back to work without the update.

ALTER TABLE sw_update_signals
    DROP CONSTRAINT sw_update_signals_status;

ALTER TABLE sw_update_signals
    ADD CONSTRAINT sw_update_signals_status
    CHECK (status IN ('pending', 'installing', 'installed', 'failed', 'abandoned'));

ALTER TABLE sw_update_signals
    -- When the fleet answered for this row's outcome. NULL while the row is not
    -- settled, and again whenever its outcome has to be told anew.
    ADD COLUMN fleet_reported_at TIMESTAMPTZ;

-- Installs settled before this column existed were reported once, best-effort,
-- when they finished; they are taken as heard. Failed rows stay owed: the fleet
-- was never told of a failure, and the robot may still be held for it.
UPDATE sw_update_signals
   SET fleet_reported_at = completed_at
 WHERE status = 'installed';

-- The worker's resend scan: settled outcomes the fleet has not answered for,
-- oldest first.
CREATE INDEX idx_sw_update_signals_unreported
    ON sw_update_signals (completed_at)
    WHERE status IN ('installed', 'failed', 'abandoned') AND fleet_reported_at IS NULL;

-- The update history the console lists: each row with the package and version
-- its release names. The release id arrives as text from the fleet, so a value
-- that names no release keeps its row with empty package columns.
-- `created_at` mirrors `signaled_at` so the list contract's default sort key
-- exists on this view too.
CREATE VIEW sw_update_signals_list AS
SELECT s.id,
       s.robot_serial,
       s.robot_instance_id,
       s.release_id,
       p.name      AS package_name,
       r.version   AS release_version,
       s.status,
       s.failure_reason,
       s.signaled_at,
       s.attempted_at,
       s.completed_at,
       s.fleet_reported_at,
       s.signaled_at AS created_at
  FROM sw_update_signals s
  LEFT JOIN sw_releases r ON r.id::text = lower(btrim(s.release_id))
  LEFT JOIN sw_packages p ON p.id = r.package_id;
