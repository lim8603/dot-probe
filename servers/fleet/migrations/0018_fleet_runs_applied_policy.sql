-- The policy text the run's last hand-over brought, as it came (TASK-252). The
-- next boot reads the latest one before any hand-over, to decide whether to
-- quarantine what the runs before it kept dying with. Only adds, so an older
-- fleet reads the ledger as before.
ALTER TABLE ledger.fleet_runs ADD COLUMN applied_policy text;
