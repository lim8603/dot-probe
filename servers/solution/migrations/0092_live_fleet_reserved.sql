-- 0092 — the live fleet belongs to its background (ADR-082).
--
-- Before: a clone copied its source's fleet installs, so the clone of a live
-- solution — a draft that simulates — named the live fleet: its simulation would
-- run on the fleet real robots connect to.
--
-- After: a clone names no fleet, a draft may not choose a live solution's
-- installs, and a promotion takes the fleet of the live solution it displaces.
-- Drafts that name a live solution's installs today let them go here, the way a
-- promotion lets the simulators go, with an audit row each so the change is on the
-- solution's history.

WITH cleared AS (
    UPDATE solutions d
       SET fleet_sw_instance_id = NULL, fleet_backup_sw_instance_id = NULL,
           version = d.version + 1, updated_at = now()
      FROM solutions d0
     WHERE d0.id = d.id
       AND d.lifecycle = 'draft'
       AND EXISTS (
           SELECT 1 FROM solutions l
            WHERE l.lifecycle = 'live' AND l.id <> d.id
              AND (d.fleet_sw_instance_id IN (l.fleet_sw_instance_id, l.fleet_backup_sw_instance_id)
                   OR d.fleet_backup_sw_instance_id IN (l.fleet_sw_instance_id, l.fleet_backup_sw_instance_id)))
    RETURNING d.id, d0.fleet_sw_instance_id AS main, d0.fleet_backup_sw_instance_id AS backup
)
INSERT INTO audit_log (user_id, action, target_type, target_id, detail)
SELECT NULL, 'solution.fleet_released', 'solution', id,
       jsonb_build_object('main', main, 'backup', backup,
                          'reason', 'a draft does not run on a live fleet')
  FROM cleared;

-- The pairs only those drafts named go with the next save that prunes, as any
-- pair nobody names does.
