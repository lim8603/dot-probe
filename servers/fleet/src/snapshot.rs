//! The Fleet's digital-twin view of a robot (ADR-015 §2).

use probe_fleet_interface::{
    EmergencyStopRelease, ReportedAlarm, RobotFaultState, RobotModeState, RobotRunState,
    RobotStateUpdated,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::health::{HealthGrade, RobotHealthSnapshot};

/// The latest server-side view of a robot, updated each tick during Reconcile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "the lint's remedy is a state enum, and collapsing these into one is \
              exactly the defect TASK-166 split apart: localized / paused / \
              field_violation / reported answer four independent questions with \
              four different authors (the robot's localizer, the hold, the \
              scanner, the network). Any enum over them would have to enumerate \
              the product of four axes."
)]
pub struct RobotSnapshot {
    /// Robot identifier (boundary `Uuid`).
    pub robot_id: Uuid,
    /// 2D position x (meters).
    pub x: f64,
    /// 2D position y (meters).
    pub y: f64,
    /// Orientation (radians).
    pub theta: f64,
    /// Whether `x`/`y`/`theta` are resolved against the site map (이월 A4-a).
    ///
    /// `false` until the robot's first localized report. The fields above are
    /// zeroed placeholders while that holds, and the origin is a real place on
    /// the map — so consumers must read this before drawing the pose.
    pub localized: bool,
    /// Linear velocity (m/s).
    pub velocity: f64,
    /// Reported operating mode — what the physical key says (TASK-166).
    ///
    /// Software cannot change this; the selector is lockable by IEC 60204-1
    /// §9.2.3.5. It is the first thing [`is_available`](Self::is_available) reads.
    pub mode: RobotModeState,
    /// What the robot is doing.
    pub run_state: RobotRunState,
    /// Whether the robot is held (interrupt or its own pause flag).
    pub paused: bool,
    /// Reported abnormality.
    pub fault: RobotFaultState,
    /// Who must release the emergency stop, when one is active (TASK-166 ③).
    ///
    /// Invariant: `Some` exactly when [`fault`](Self::fault) is
    /// [`EmergencyStop`](RobotFaultState::EmergencyStop).
    pub estop_release: Option<EmergencyStopRelease>,
    /// A protective field is violated — someone is standing in front of the
    /// robot. **An observation, not an abnormality**: it does not enter any
    /// judgement, and it is not on the wire yet (no screen consumes it).
    pub field_violation: bool,
    /// Whether this robot has ever reported.
    ///
    /// The communication axis, held by its own name (TASK-166 ③ ⓓ). Until this
    /// slice the fact lived inside [`HealthGrade::Offline`], so the health grade
    /// was answering two questions — *"is it well"* and *"are we hearing from
    /// it"* — and the roster read the second one out of a field named for the
    /// first. That is the same conflation this Task split the mode out of.
    pub reported: bool,
    /// The previous value of each axis, kept so consumers can read a **transition**
    /// rather than only a level (Master #148).
    ///
    /// Held by the ledger, not by the report: an adapter states current facts and
    /// **history is the receiver's memory** — an adapter that asserted its own past
    /// would be a second source of truth for it. [`apply_state`](Self::apply_state)
    /// moves current into previous on every fold.
    ///
    /// Edges are what several decisions actually need: an emergency stop should
    /// raise an event once (not every poll), and *"the key came back to automatic"*
    /// is not the same fact as *"the key is automatic"* — IEC 60204-1 §9.2.3.5 says
    /// selecting a mode must not by itself start the machine, so resuming work on a
    /// returning key is a decision, not a consequence.
    pub prev_mode: RobotModeState,
    /// Previous [`run_state`](Self::run_state).
    pub prev_run_state: RobotRunState,
    /// Previous [`paused`](Self::paused).
    pub prev_paused: bool,
    /// Previous [`fault`](Self::fault).
    pub prev_fault: RobotFaultState,
    /// Health, read atomically (RSK-011).
    pub health: RobotHealthSnapshot,
    /// The task this robot is currently executing, if any.
    pub current_task: Option<Uuid>,
    /// The mission the robot reports it is executing (ADR-051 D2, TASK-170 S3).
    ///
    /// Carried beside [`current_task`](Self::current_task) so the fleet can
    /// reconstruct the `mission_robot` binding on reconnect even when the robot is
    /// momentarily between tasks. `None` when idle or the adapter does not report
    /// it (VDA5050 has no mission concept).
    pub reported_mission: Option<Uuid>,
    /// Tasks of its current mission the robot reports it has already finished
    /// (ADR-051 D2, TASK-170 S3) — the robot's latest assertion, used once on a
    /// restart to advance the fleet's mission frontier. Empty in the common case.
    pub reported_completed: Vec<Uuid>,
    /// The robot's **current** active-alarm set (B20, ADR-054) — the detail
    /// behind [`fault`](Self::fault). Mirrored verbatim from the report each fold;
    /// the fleet reconciles it into its `AlarmManager` in `begin_tick`.
    pub reported_alarms: Vec<ReportedAlarm>,
}

impl RobotSnapshot {
    /// An initial snapshot for a freshly-registered robot (offline until its
    /// first state report).
    #[must_use]
    pub fn initial(robot_id: Uuid) -> Self {
        Self {
            robot_id,
            x: 0.0,
            y: 0.0,
            theta: 0.0,
            // Never reported — not "standing at the origin".
            localized: false,
            velocity: 0.0,
            // Never reported — we have not been told which way the key is turned,
            // and "not told" must not read as "automatic" (TASK-166).
            mode: RobotModeState::Unknown,
            run_state: RobotRunState::Initializing,
            paused: false,
            fault: RobotFaultState::None,
            estop_release: None,
            field_violation: false,
            // Never heard from. Every other field above is a placeholder until
            // this turns true, which is what the roster reads before it reads
            // anything else.
            reported: false,
            // Nothing has changed yet, so previous equals current — a consumer
            // reading an edge sees none, which is the truth before the first report.
            prev_mode: RobotModeState::Unknown,
            prev_run_state: RobotRunState::Initializing,
            prev_paused: false,
            prev_fault: RobotFaultState::None,
            health: RobotHealthSnapshot::offline(),
            current_task: None,
            reported_mission: None,
            reported_completed: Vec::new(),
            reported_alarms: Vec::new(),
        }
    }

    /// Fold a reported state update into the snapshot, recomputing health.
    pub fn apply_state(&mut self, state: &RobotStateUpdated) {
        self.x = state.x;
        self.y = state.y;
        self.theta = state.theta;
        self.localized = state.localized;
        self.velocity = state.velocity;

        // Current becomes previous before the new report lands, so every fold
        // leaves one step of history behind it.
        self.prev_mode = self.mode;
        self.prev_run_state = self.run_state;
        self.prev_paused = self.paused;
        self.prev_fault = self.fault;

        self.mode = state.mode;
        self.run_state = state.run_state;
        self.paused = state.paused;
        self.fault = state.fault;
        self.estop_release = state.estop_release;
        self.field_violation = state.field_violation;
        self.reported = true;
        self.health = RobotHealthSnapshot {
            grade: grade_for(state.fault, state.battery),
            battery: state.battery,
        };

        // A restart empties `current_task` — it is set only by the robot's
        // `TaskStarted` event, which a mid-task robot does not re-emit. When the
        // report names the task the robot is executing, fill that gap so the fleet
        // can reconstruct the binding on reconnect (ADR-051 D2). **Only a gap**:
        // an executing task the event stream already established is not overwritten,
        // and a lagging report that omits the field does not clear it — that stays
        // the `TaskCompleted`/`TaskFailed` events' job (`session.rs`).
        if self.current_task.is_none()
            && let Some(task) = state.executing_task
        {
            self.current_task = Some(task);
        }

        // Mission progress the robot asserts (ADR-051 D2, TASK-170 S3). Unlike
        // `current_task` these mirror the latest report verbatim: `reported_mission`
        // is a gap-fill (a lagging report that omits it must not lose the mission
        // the fleet is reconciling against), while `reported_completed` overwrites
        // — it is the robot's current claim of what it has finished, and the fleet
        // side applies it idempotently, so carrying the newest list is right and an
        // empty list simply means "nothing new to reconcile this tick".
        if self.reported_mission.is_none()
            && let Some(mission) = state.executing_mission
        {
            self.reported_mission = Some(mission);
        }
        self.reported_completed.clone_from(&state.completed_tasks);
        // The robot's current alarm set — mirrored verbatim (like
        // `reported_completed`), because it is the robot's latest assertion of
        // what is active, and the fleet reconciles it against its `AlarmManager`
        // each tick (B20, ADR-054). An empty list means "no active alarms now",
        // which is a real fact the reconcile must see (it clears stale ones).
        self.reported_alarms.clone_from(&state.alarms);
    }

    /// Whether this fold crossed **into** a fault — the rising edge, not the level.
    ///
    /// A latched fault reports every poll; an event should fire once.
    #[must_use]
    pub fn entered_fault(&self) -> bool {
        !self.fault.is_clear() && self.prev_fault.is_clear()
    }

    /// Whether the key has just come back to automatic.
    ///
    /// Deliberately **not** wired to anything yet: IEC 60204-1 §9.2.3.5 says mode
    /// selection must not by itself start the machine, so what to do on this edge is
    /// a decision (TASK-064 ④), and this is the fact that decision will read.
    #[must_use]
    pub fn returned_to_automatic(&self) -> bool {
        self.mode.is_automatic() && !self.prev_mode.is_automatic()
    }

    /// Whether this robot may be assigned work right now.
    ///
    /// **Three positive facts, no exception list** (Master, TASK-166): the key is
    /// on automatic, the robot reports nothing wrong, and its hands are free.
    /// Every other state simply fails to qualify, so a variant added to either
    /// `#[non_exhaustive]` axis lands on the safe side without anyone remembering
    /// to extend a filter.
    ///
    /// The stakes are not convenience. ISO 3691-4 permits personnel detection to
    /// be **overridden in manual and maintenance modes** — a person may be
    /// standing beside that robot with the guards off, and assigning it work
    /// drives it at them.
    ///
    /// A never-reported robot needs no separate check: its mode is
    /// [`Unknown`](RobotModeState::Unknown), which is not automatic.
    ///
    /// # ⚠ This rule is incomplete: it does not look at the load
    ///
    /// **"No task" is not the same fact as "empty hands"** (Master, #150). A
    /// robot that breaks down mid-transport, or one an operator stops in the
    /// aisle to take the goods off, loses its task while the load — or the
    /// question of where the load went — stays with it. Force-cancelling a
    /// mission clears `current_task` (`session.rs`, on the robot's `TaskFailed`),
    /// so **today this returns `true` for a robot that may still be carrying
    /// something.**
    ///
    /// The missing fourth term is positive like the other three —
    /// `payload.is_absent()`, where neither `Present` nor `Unknown` qualifies —
    /// and it belongs to [ADR-035](../../../.cowork/03_design_artifacts/adrs/ADR-035_Payload_Presence_Determination.md),
    /// which is accepted and unimplemented: the judgement (`PayloadPresence` +
    /// evidence ladder), the release path (an operator clears it from the
    /// console, with an audit trail), and the exception for the recovery task
    /// itself. Also missing is its input — VDA5050 `state.loads` is not in our
    /// state type, the same class of gap as the `safetyState` this slice closed.
    #[must_use]
    pub fn is_available(&self) -> bool {
        self.mode.is_automatic() && self.fault.is_clear() && self.current_task.is_none()
    }
}

/// Map a robot's reported fault and battery to a Fleet health grade.
///
/// The mode is **not** an input (TASK-166). Before the split this function took
/// the conflated enum, and `ManualControl` fell through to `Nominal` — so a robot
/// under a person's hand read as healthy-and-idle and the Fleet assigned work to
/// it. Health is now about health; whether we may use the robot is
/// [`RobotSnapshot::is_available`].
fn grade_for(fault: RobotFaultState, battery: f64) -> HealthGrade {
    if fault.is_clear() {
        if battery < 0.1 {
            HealthGrade::Degraded
        } else {
            HealthGrade::Nominal
        }
    } else {
        HealthGrade::Critical
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A normal report: automatic key, no fault, the given run state.
    fn state(run_state: RobotRunState, battery: f64) -> RobotStateUpdated {
        let mut s = RobotStateUpdated::new(Uuid::new_v4(), 1.0, 2.0, 0.5, run_state);
        s.set_battery(battery);
        s
    }

    /// The same report with the key turned somewhere other than automatic.
    fn state_in_mode(mode: RobotModeState, battery: f64) -> RobotStateUpdated {
        let mut s = state(RobotRunState::Idle, battery);
        s.mode = mode;
        s
    }

    /// ADR-051 D2 — a restart clears `current_task` (only `TaskStarted` sets it,
    /// and a mid-task robot does not re-emit that event). A state report naming
    /// the task the robot is executing refills the gap so the fleet can rebuild
    /// the binding on reconnect — but it only fills a gap.
    #[test]
    fn a_reported_executing_task_refills_a_clear_current_task_only() {
        let task = Uuid::new_v4();
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        assert_eq!(snap.current_task, None);

        let mut report = state(RobotRunState::Working, 0.9);
        report.executing_task = Some(task);
        snap.apply_state(&report);
        assert_eq!(
            snap.current_task,
            Some(task),
            "the gap is filled from the report"
        );

        // A later report that omits the field must not clear it — clearing is the
        // completion/failure event's job, not a lagging state poll's.
        let mut quiet = state(RobotRunState::Working, 0.9);
        quiet.executing_task = None;
        snap.apply_state(&quiet);
        assert_eq!(
            snap.current_task,
            Some(task),
            "an omitted field never clears"
        );

        // A report naming a different task must not override the known one.
        let other = Uuid::new_v4();
        let mut moved = state(RobotRunState::Working, 0.9);
        moved.executing_task = Some(other);
        snap.apply_state(&moved);
        assert_eq!(
            snap.current_task,
            Some(task),
            "a known task is never overridden"
        );
    }

    #[test]
    fn initial_is_offline_and_unavailable() {
        let snap = RobotSnapshot::initial(Uuid::new_v4());
        assert_eq!(snap.health.grade, HealthGrade::Offline);
        assert!(!snap.is_available());
    }

    /// 이월 A4-a — a freshly registered robot sits at (0, 0, 0) in the struct,
    /// and the origin is a real place on the map. Without this flag the console
    /// cannot tell that pose apart from a robot genuinely parked there, and the
    /// operator's seed pose loses to a number nobody measured.
    #[test]
    fn initial_is_not_localized() {
        assert!(!RobotSnapshot::initial(Uuid::new_v4()).localized);
    }

    #[test]
    fn reported_state_carries_localization_through() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        let mut report = state(RobotRunState::Idle, 0.9);
        report.localized = false;
        snap.apply_state(&report);
        assert!(!snap.localized);

        report.localized = true;
        snap.apply_state(&report);
        assert!(snap.localized);
    }

    #[test]
    fn idle_healthy_robot_is_available() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        snap.apply_state(&state(RobotRunState::Idle, 0.9));
        assert_eq!(snap.health.grade, HealthGrade::Nominal);
        assert!(snap.is_available());
    }

    #[test]
    fn busy_robot_is_unavailable() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        snap.apply_state(&state(RobotRunState::Idle, 0.9));
        snap.current_task = Some(Uuid::new_v4());
        assert!(!snap.is_available());
    }

    #[test]
    fn fault_robot_is_critical() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        let mut report = state(RobotRunState::Idle, 0.9);
        report.fault = RobotFaultState::Fault;
        snap.apply_state(&report);
        assert_eq!(snap.health.grade, HealthGrade::Critical);
        assert!(!snap.is_available());
    }

    #[test]
    fn low_battery_is_degraded_but_available() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        snap.apply_state(&state(RobotRunState::Idle, 0.05));
        assert_eq!(snap.health.grade, HealthGrade::Degraded);
        assert!(snap.is_available());
    }

    // ── TASK-166: work assignment reads the mode ────────────────────

    /// 결함 ⓒ — the defect this Task exists for. A robot whose key a person
    /// turned to manual used to grade `Nominal`, and with no task in hand it was
    /// assignable: the Fleet would drive a robot someone was holding.
    ///
    /// ISO 3691-4 permits personnel detection to be overridden in manual and
    /// maintenance modes, so the guards may be off around exactly these robots.
    #[test]
    fn a_robot_under_human_control_gets_no_work() {
        for mode in [
            RobotModeState::Manual,
            RobotModeState::Maintenance,
            RobotModeState::SemiAutomatic,
            RobotModeState::Unknown,
        ] {
            let mut snap = RobotSnapshot::initial(Uuid::new_v4());
            snap.apply_state(&state_in_mode(mode, 0.9));
            assert!(
                !snap.is_available(),
                "{mode:?} must not be assignable — the key is not on automatic"
            );
        }
    }

    /// Positive contrast: the one combination that does qualify still does.
    /// Without this the negative tests above could pass by refusing everything.
    #[test]
    fn an_automatic_idle_robot_still_gets_work() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        snap.apply_state(&state_in_mode(RobotModeState::Automatic, 0.9));
        assert!(snap.is_available());
    }

    /// A maintenance key is not a fault — the roster must not call it one, or a
    /// person walks over to repair a machine that is already being serviced
    /// (ISO 3691-4 `maintenance mode`). It is simply not assignable.
    #[test]
    fn maintenance_is_not_a_fault() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        snap.apply_state(&state_in_mode(RobotModeState::Maintenance, 0.9));
        assert_eq!(snap.health.grade, HealthGrade::Nominal);
        assert!(snap.fault.is_clear());
        assert!(!snap.is_available());
    }

    // ── TASK-166 ③: the safety state lands ──────────────────────────

    /// ⓐ — an emergency stop from a real vehicle carries its release authority
    /// into the ledger, and the robot leaves the assignment pool.
    #[test]
    fn an_emergency_stop_is_recorded_with_who_must_release_it() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        let mut report = state(RobotRunState::Idle, 0.9);
        report.fault = RobotFaultState::EmergencyStop;
        report.estop_release = Some(EmergencyStopRelease::Remote);
        snap.apply_state(&report);

        assert_eq!(snap.fault, RobotFaultState::EmergencyStop);
        assert_eq!(snap.estop_release, Some(EmergencyStopRelease::Remote));
        assert!(!snap.is_available());
        assert!(snap.entered_fault(), "the rising edge fires once");
    }

    /// A person stepping in front of a robot is traffic, not a failure. The fact
    /// is kept; nothing judges with it.
    #[test]
    fn a_field_violation_does_not_take_the_robot_out_of_service() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        let mut report = state(RobotRunState::Idle, 0.9);
        report.field_violation = true;
        snap.apply_state(&report);

        assert!(snap.field_violation);
        assert!(snap.fault.is_clear());
        assert!(snap.is_available());
    }

    /// ⓓ — the communication fact has its own field now. It used to be readable
    /// only as `HealthGrade::Offline`, which is a health grade answering a
    /// question about the network.
    #[test]
    fn reporting_is_its_own_fact() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        assert!(!snap.reported);
        snap.apply_state(&state(RobotRunState::Idle, 0.9));
        assert!(snap.reported);
    }

    /// The key turns mid-task, so mode and run state move independently — *"manual
    /// while holding a task"* is a real state (Master, ADR-048 ⑥) and the snapshot
    /// has to be able to say it.
    #[test]
    fn mode_and_run_state_are_independent() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        let mut report = state(RobotRunState::Working, 0.9);
        report.mode = RobotModeState::Manual;
        snap.apply_state(&report);
        assert_eq!(snap.mode, RobotModeState::Manual);
        assert_eq!(snap.run_state, RobotRunState::Working);
    }
}
