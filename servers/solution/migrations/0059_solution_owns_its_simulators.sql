-- 0059 — the solution owns the simulators it starts (ADR-070 결정 2, TASK-180 S13).
--
-- Before: nothing in the ledger said which simulator a solution runs. The order
-- simulator learned its solution from `SyncSimulation` (ADR-043) and the robot
-- simulator did not exist as a row at all — `FLEET_STUB_ROBOTS=2` conjured two
-- inside the fleet process. So "start this solution in simulation mode" had no
-- object to act on, and the live/simulation split had nothing to hang on.
--
-- After: two nullable FKs to `sw_instances` (the installed-software ledger —
-- one row per install on one host). The concept design's SOL-SLN-003 makes the
-- solution the thing that sends the **start request** to both servers, so the
-- solution is where the "which one" belongs.
--
-- Why one FK for the robot simulator and not many: one simulation server process
-- carries N virtual robots (concept design SIM-002). Splitting it into a process
-- per robot would mean a port per robot for the drive view, a ledger row per
-- robot, and an agent supervising N of them — none of which matches a real site,
-- where one robot is one host (ADR-070 결정 6, Master #197).
--
-- The profile rule is enforced in code, not by a CHECK: `environment_profile`
-- can change (BR-SOL-02) and a constraint spanning three columns would refuse
-- the intermediate state of a two-step edit. `solutions::update` clears both on
-- a move to LIVE and refuses setting them while LIVE.

ALTER TABLE solutions
    -- RESTRICT, like every other pointer into this ledger: deleting the install
    -- a solution starts must fail loudly, not leave the solution pointing at a
    -- hole it only discovers at start time.
    ADD COLUMN sim_order_sw_instance_id UUID REFERENCES sw_instances (id) ON DELETE RESTRICT,
    ADD COLUMN sim_robot_sw_instance_id UUID REFERENCES sw_instances (id) ON DELETE RESTRICT;

COMMENT ON COLUMN solutions.sim_order_sw_instance_id IS
    'Order simulator this solution starts (ADR-070). NULL for a LIVE-profile solution — '
    'starting in simulation mode with this empty is refused (concept design 8.2 Step 5).';
COMMENT ON COLUMN solutions.sim_robot_sw_instance_id IS
    'Robot (drive) simulation server this solution starts (ADR-070). One row, not one per '
    'robot: the server carries N virtual robots (SIM-002). NULL for a LIVE-profile solution.';

-- Lookups run the other way (which solutions start this install?) when someone
-- tries to delete or force-stop an instance, so index both.
CREATE INDEX idx_solutions_sim_order_sw_instance ON solutions (sim_order_sw_instance_id)
    WHERE sim_order_sw_instance_id IS NOT NULL;
CREATE INDEX idx_solutions_sim_robot_sw_instance ON solutions (sim_robot_sw_instance_id)
    WHERE sim_robot_sw_instance_id IS NOT NULL;

-- Existing rows: every LIVE-profile solution must already satisfy the rule
-- (both NULL), and it does — the columns were just created. Simulation-profile
-- rows are left empty; they name their simulators the next time they are edited,
-- and a start without them is refused with a message that says which is missing.
