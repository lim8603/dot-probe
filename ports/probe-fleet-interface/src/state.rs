use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::types::CapabilityId;

// ── RobotModeState ──────────────────────────────────────────────────

/// A robot's operating mode — **set by a person turning a physical key; software
/// only reads it** (`domain_model` §3.5, TASK-166).
///
/// The vocabulary is not ours. ISO 3691-4 (driverless industrial trucks, which
/// names AMRs explicitly) defines `automatic` / `manual` / `maintenance`, and
/// IEC 60204-1 §9.2.3.5 requires the mode selector to be **lockable in each
/// position** with **each position corresponding to exactly one mode**. That is
/// why this axis is exclusive and why we cannot write to it — there is no
/// "switch it back to automatic" for us to build. Survey:
/// `docs/safety/machine_safety_requirements.md`.
///
/// Until TASK-166 this enum's name promised one axis and its values carried
/// three (mode, run state, fault). The run-state values moved to
/// [`RobotRunState`] and the fault values to [`RobotFaultState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub enum RobotModeState {
    /// Not reported yet. **Not automatic** — "I don't know" must never
    /// impersonate "it is automatic", the same reason `localized` defaults the
    /// way it does. This is the default so a silent producer cannot open work
    /// assignment by omission.
    #[default]
    Unknown,
    /// Automatic. The **only** value that opens work assignment.
    Automatic,
    /// Semi-automatic (hybrid) — moves autonomously but around human
    /// confirmation. ISO 3691-4:2023 covers hybrid trucks and VDA5050 reports it
    /// as `SEMIAUTOMATIC`. Deliberately **not** folded into
    /// [`Automatic`](Self::Automatic): folding is what this Task fixes.
    SemiAutomatic,
    /// Manual — *"all operations under the control of an operator"* (ISO 3691-4).
    /// Personnel detection may be overridden in this mode, so a person can be
    /// standing next to the robot with the guards off.
    Manual,
    /// Maintenance — *"manual operation of truck functions for maintenance
    /// reasons"* (ISO 3691-4). **This is not a fault**; reporting it as one sends
    /// someone to repair a machine that is already being serviced.
    Maintenance,
}

impl RobotModeState {
    /// Whether the robot is under automatic control.
    ///
    /// The work-assignment rule is a single positive test rather than a list of
    /// modes to exclude, so a variant added to this `#[non_exhaustive]` enum
    /// lands on the safe side without anyone remembering to update a filter.
    #[must_use]
    pub const fn is_automatic(self) -> bool {
        matches!(self, Self::Automatic)
    }
}

// ── RobotRunState ───────────────────────────────────────────────────────

/// What a robot is doing right now — the Fleet assigns it, the robot performs it.
///
/// Independent of [`RobotModeState`]: the key turns mid-task, so *"manual while
/// holding a task"* is a real state (Master, ADR-048 ⑥). One field cannot name it,
/// which is why these are separate.
///
/// **Every value is progressive** — it names something in progress (`Idle` reads
/// as *idling*). That is the test for membership (Master #148): `Paused` is a past
/// participle, a condition the robot is *held in* rather than something it is
/// doing, so it rides [`RobotStateUpdated::paused`] as a flag — which is also how
/// VDA5050 models it. `Avoiding` left for a different reason: nothing on this side
/// of the contract could produce it, VDA5050 cannot express it (an avoiding robot
/// is simply `driving`), and the Fleet takes no decision from it. Local obstacle
/// handling lives in `probe-robot`, and the fleet-relevant fact is not *"it is
/// avoiding"* but *"it is not progressing"* — a graded condition, which belongs to
/// the alarm axis (이월 B20).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub enum RobotRunState {
    #[default]
    Initializing,
    Idle,
    Navigating,
    Working,
}

// ── RobotFaultState ─────────────────────────────────────────────────────

/// An abnormality the robot reports.
///
/// Separate from [`RobotModeState`] because a maintenance key is not a failure
/// and an emergency stop is not a mode.
///
/// **One value, not a set.** A robot can hold several abnormalities at once —
/// VDA5050 carries them as `errors[]` for that reason — but this axis answers only
/// *"may we use this robot"*, and that answer is one bit. *"What is wrong"* belongs
/// to the alarm axis (이월 B20), where the grades live.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub enum RobotFaultState {
    #[default]
    None,
    Fault,
    EmergencyStop,
}

impl RobotFaultState {
    /// Whether the robot reports no abnormality.
    #[must_use]
    pub const fn is_clear(self) -> bool {
        matches!(self, Self::None)
    }
}

// ── EmergencyStopRelease ────────────────────────────────────────────────

/// **Who has to release** an active emergency stop (VDA5050 §7.8
/// `safetyState.activeEmergencyStop`, TASK-166 ③).
///
/// Rides beside [`RobotFaultState::EmergencyStop`] rather than inside it. The
/// fault axis answers one question — *"may we use this robot"* — and that answer
/// is one bit; splitting the bit into two variants would put an operational
/// detail into a judgement enum and every reader of the judgement would then have
/// to match two arms to learn nothing new.
///
/// It is carried because the protocol hands it over for free and the two cases
/// are **different operator actions**: a stop pressed on the vehicle is cleared by
/// walking to it, an installation-side one from the remote station.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum EmergencyStopRelease {
    /// Released by a person at the vehicle.
    Manual,
    /// Installation-side stop, released remotely.
    Remote,
}

// ── Alarms (B20, ADR-054) ───────────────────────────────────────────────

/// Alarm severity on the reporting contract (B20, ADR-054).
///
/// A contract-local copy of `probe_robot::AlarmGrade` — this crate deliberately
/// does not depend on the domain (same reason as [`RobotFaultState`]); the fleet
/// translates to the domain enum when it folds a report into its `AlarmManager`.
///
/// **Ordering is load-bearing:** `Critical > Emergency`. `Emergency` is a full
/// stop the robot can recover from; `Critical` means it needs service and will
/// not clear on its own — so it ranks highest even though `Emergency` sounds
/// louder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[non_exhaustive]
pub enum AlarmGrade {
    /// 0.8× speed.
    Caution,
    /// 0.5× speed.
    Warning,
    /// 0.2× speed.
    Danger,
    /// Full stop, recoverable.
    Emergency,
    /// Service required, not auto-recoverable — ranks above `Emergency`.
    Critical,
}

/// How an active alarm clears — **what the operator must do** (B20, ADR-054).
///
/// The half of `SafetyZone` the control plane needs: not the zone taxonomy, but
/// *"do I walk over and press reset, or does it clear itself?"*.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub enum AlarmRecovery {
    /// Clears on its own once the condition passes (soft protective stop, most
    /// graded faults). The default.
    #[default]
    Auto,
    /// Needs a person on site — a latched hardware protective stop released only
    /// by a physical reset button.
    Manual,
    /// Not a recoverable condition in this sense (informational).
    None,
}

/// One active alarm a robot reports (B20, ADR-054) — the detail behind the
/// one-bit [`RobotFaultState`] summary.
///
/// The robot is the authority on its own alarms (it sets its own speed limit and
/// knows whether a stop latched). It reports the **current set** each frame; the
/// fleet reconciles that set into its `AlarmManager`, which is what turns it into
/// `AlarmRaised`/`AlarmCleared` and the standing active-alarm panel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportedAlarm {
    /// Structured alarm code (e.g. `estop_activated`, `motor_overheat`).
    pub code: String,
    /// Severity.
    pub grade: AlarmGrade,
    /// Human-readable message.
    pub message: String,
    /// How it clears — what the operator must do.
    #[serde(default)]
    pub recovery: AlarmRecovery,
}

// ── RobotStateUpdated ───────────────────────────────────────────────────

/// State snapshot pushed from Adapter → Core.
///
/// Contains the current pose, velocity, battery, and operating mode.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RobotStateUpdated {
    pub robot_id: Uuid,
    /// 2D position x (meters).
    pub x: f64,
    /// 2D position y (meters).
    pub y: f64,
    /// Orientation in radians.
    pub theta: f64,
    /// Linear velocity (m/s).
    pub velocity: f64,
    /// Battery level (0.0 – 1.0).
    pub battery: f64,
    /// Whether `x`/`y`/`theta` are resolved against the site map (VDA5050
    /// `agvPosition.localized`, 이월 A4-a).
    ///
    /// `false` means the robot has not localized yet: it still reports numbers
    /// — the protocol has no way not to — but they carry no map meaning. The
    /// distinction has to survive this hop, because a robot that has not
    /// localized reports the **origin**, and the origin is a real place on the
    /// map. Dropping the flag makes "I don't know where I am" indistinguishable
    /// from "I am at (0, 0)".
    ///
    /// Adapters that always know the ground truth (the simulator) report
    /// `true`, which is what [`RobotStateUpdated::new`] sets.
    #[serde(default = "localized_default")]
    pub localized: bool,
    /// Operating mode — what the physical key says (TASK-166).
    ///
    /// Defaults to [`RobotModeState::Unknown`] when absent, because a payload
    /// that never mentioned the mode did not claim the robot was automatic.
    #[serde(default)]
    pub mode: RobotModeState,
    /// What the robot is doing.
    #[serde(default)]
    pub run_state: RobotRunState,
    /// Whether the robot is **held** — by an interrupt we sent or by its own pause
    /// flag (VDA5050 `paused`).
    ///
    /// A flag rather than a [`RobotRunState`] value, for two reasons. It is a
    /// condition the robot is held *in*, not something it is doing — every run
    /// state names something in progress, and `Paused` is a past participle
    /// (Master #148). And keeping it beside the run state preserves **what it was
    /// doing when it stopped**: `run_state: Navigating, paused: true` and
    /// `run_state: Working, paused: true` are different situations that a single
    /// `Paused` value flattened into one.
    #[serde(default)]
    pub paused: bool,
    /// Reported abnormality, if any.
    #[serde(default)]
    pub fault: RobotFaultState,
    /// Who must release the emergency stop, when one is active.
    ///
    /// Invariant: `Some` exactly when [`fault`](Self::fault) is
    /// [`EmergencyStop`](RobotFaultState::EmergencyStop) — the fault axis carries
    /// the judgement, this carries the operator's next action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estop_release: Option<EmergencyStopRelease>,
    /// A protective field (scanner, bumper) is violated — **an observation, not an
    /// abnormality**.
    ///
    /// A vehicle halts this way because a person is standing in front of it, which
    /// is ordinary traffic, not a failure. Folding it into [`fault`](Self::fault)
    /// would file every pedestrian as a broken robot and would take the robot out
    /// of assignment for the length of a walk past it.
    #[serde(default)]
    pub field_violation: bool,
    /// Active capabilities at this moment.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub active_capabilities: Vec<CapabilityId>,
    /// The task the robot is currently executing, when it reports one.
    ///
    /// Lets the fleet **reconstruct the `task_robot` binding after a restart**
    /// (ADR-051 D2): the binding lives only in fleet memory, but the robot keeps
    /// driving its task across a fleet bounce and re-reports it here, so the fleet
    /// re-pins from the report rather than from a dispatch it no longer remembers
    /// sending. `None` when the robot is idle or the adapter does not report it —
    /// the fleet's own `TaskStarted` path still sets the executing task in that
    /// case; this field is what makes the fact **survive a fleet restart**. Maps
    /// to VDA5050 `state.orderId`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executing_task: Option<Uuid>,
    /// The mission the robot reports it is executing, when it names one (ADR-051
    /// D2, TASK-170 S3).
    ///
    /// Lets the fleet reconstruct the `mission_robot` binding and scope reported
    /// progress to a mission after a restart — even when the robot is momentarily
    /// between tasks and [`executing_task`](Self::executing_task) is `None`. Maps
    /// to a conduit `RobotState.executing_mission`; VDA5050 has no mission concept
    /// (an order is a flat node/edge graph), so a VDA5050 robot leaves it `None`.
    /// `None` when idle or unreported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executing_mission: Option<Uuid>,
    /// Tasks of the current mission the robot reports it has **already finished**
    /// (ADR-051 D2, TASK-170 S3).
    ///
    /// The robot holds the execution truth, so after a fleet restart this advances
    /// the fleet's mission frontier: tasks listed here are marked done so their
    /// successors dispatch and the fleet does not re-run work the robot completed
    /// during the outage. Idempotent and forward-only on the fleet side — a task
    /// already done stays done, an unknown task is ignored. Empty in the common
    /// case (nothing to reconcile). A full-fidelity channel (conduit) can carry
    /// it; a VDA5050 robot cannot, and the fleet then leans on `FleetPersist`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub completed_tasks: Vec<Uuid>,
    /// The robot's **current** active-alarm set (B20, ADR-054) — the detail
    /// behind [`fault`](Self::fault).
    ///
    /// A snapshot, not a delta: the fleet reconciles this set into its
    /// `AlarmManager` each frame (new codes raise, dropped codes clear), so the
    /// robot stays the authority on its own alarms. Invariant a report should
    /// hold: non-empty **iff** `fault` is not `None`. Empty in the common case;
    /// a full-fidelity channel (conduit) fills it, a VDA5050 robot can only
    /// approximate (two grades, no recovery kind).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alarms: Vec<ReportedAlarm>,
    /// Optional extra fields (vendor-specific telemetry).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra: Option<serde_json::Value>,
}

/// Serde default for [`RobotStateUpdated::localized`].
///
/// `true`, so a payload written before the field existed still deserializes as
/// "this pose means something" — the reading that every producer at the time
/// intended.
const fn localized_default() -> bool {
    true
}

impl RobotStateUpdated {
    /// A healthy report from an automatic robot at a localized pose.
    ///
    /// The constructor asserts a normal robot — the same optimism it already
    /// applies to `localized` and a full battery. Adapters reporting anything
    /// else set [`mode`](Self::mode) / [`fault`](Self::fault) explicitly
    /// afterwards; the *serde* default is [`RobotModeState::Unknown`], which
    /// is the conservative reading for a payload that stayed silent.
    #[must_use]
    pub fn new(robot_id: Uuid, x: f64, y: f64, theta: f64, run_state: RobotRunState) -> Self {
        debug_assert!(
            (0.0..=1.0).contains(&1.0),
            "battery default is always valid"
        );
        Self {
            robot_id,
            x,
            y,
            theta,
            velocity: 0.0,
            battery: 1.0,
            localized: true,
            mode: RobotModeState::Automatic,
            run_state,
            paused: false,
            fault: RobotFaultState::None,
            estop_release: None,
            field_violation: false,
            active_capabilities: Vec::new(),
            executing_task: None,
            executing_mission: None,
            completed_tasks: Vec::new(),
            alarms: Vec::new(),
            extra: None,
        }
    }

    /// Set battery level, clamping to `[0.0, 1.0]`.
    pub fn set_battery(&mut self, battery: f64) {
        debug_assert!(
            (0.0..=1.0).contains(&battery),
            "battery must be in [0.0, 1.0], got {battery}"
        );
        self.battery = battery.clamp(0.0, 1.0);
    }
}

// ── RobotTaskEvent ──────────────────────────────────────────────────────

/// Task progress event pushed from Adapter → Core.
///
/// Delivered via the event channel; this is how the Core learns about
/// actual execution results (BR-002: `AdapterAck` is receipt only).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[non_exhaustive]
pub enum RobotTaskEvent {
    TaskStarted {
        robot_id: Uuid,
        task_id: Uuid,
    },
    TaskProgress {
        robot_id: Uuid,
        task_id: Uuid,
        /// Progress ratio (0.0 – 1.0).
        progress: f64,
        /// Optional status message.
        #[serde(skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    TaskCompleted {
        robot_id: Uuid,
        task_id: Uuid,
    },
    TaskFailed {
        robot_id: Uuid,
        task_id: Uuid,
        error: String,
    },
}

impl RobotTaskEvent {
    #[must_use]
    pub fn robot_id(&self) -> Uuid {
        match self {
            Self::TaskStarted { robot_id, .. }
            | Self::TaskProgress { robot_id, .. }
            | Self::TaskCompleted { robot_id, .. }
            | Self::TaskFailed { robot_id, .. } => *robot_id,
        }
    }

    /// Progress ratio if this is a `TaskProgress` event, `None` otherwise.
    ///
    /// The value should be in `[0.0, 1.0]` by convention. Use
    /// [`progress_clamped`](Self::progress_clamped) for a guaranteed-range value.
    #[must_use]
    pub fn progress(&self) -> Option<f64> {
        match self {
            Self::TaskProgress { progress, .. } => Some(*progress),
            _ => None,
        }
    }

    /// Clamped progress ratio in `[0.0, 1.0]`, or `None` if not a progress event.
    #[must_use]
    pub fn progress_clamped(&self) -> Option<f64> {
        self.progress().map(|p| p.clamp(0.0, 1.0))
    }

    #[must_use]
    pub fn task_id(&self) -> Uuid {
        match self {
            Self::TaskStarted { task_id, .. }
            | Self::TaskProgress { task_id, .. }
            | Self::TaskCompleted { task_id, .. }
            | Self::TaskFailed { task_id, .. } => *task_id,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tripwire (#105 리뷰): `RobotTaskEvent` 는 `#[non_exhaustive]` 라 fleet
    /// 서버가 미지 variant 를 wildcard 로 흡수한다(`fleet_core` 충전 사이클·임무
    /// 진행, `session` 포워딩). 흡수는 진행성 이벤트에만 보수적이다 — 미래의
    /// **종결성** variant(거부/취소 등)가 조용히 흡수되면 해당 임무가 영구
    /// in-flight 로 남는다. variant 를 추가하면 이 전수 match 가 컴파일을
    /// 깨뜨린다: 위 흡수 지점들의 폴백을 리뷰한 뒤 여기 인벤토리를 갱신하라.
    #[test]
    fn robot_task_event_variant_inventory_is_reviewed() {
        fn inventory(event: &RobotTaskEvent) -> &'static str {
            match event {
                RobotTaskEvent::TaskStarted { .. } => "TaskStarted",
                RobotTaskEvent::TaskProgress { .. } => "TaskProgress",
                RobotTaskEvent::TaskCompleted { .. } => "TaskCompleted",
                RobotTaskEvent::TaskFailed { .. } => "TaskFailed",
            }
        }
        let sample = RobotTaskEvent::TaskStarted {
            robot_id: Uuid::nil(),
            task_id: Uuid::nil(),
        };
        assert_eq!(inventory(&sample), "TaskStarted");
    }

    #[test]
    fn operating_mode_serde_roundtrip() {
        let modes = [
            RobotModeState::Unknown,
            RobotModeState::Automatic,
            RobotModeState::SemiAutomatic,
            RobotModeState::Manual,
            RobotModeState::Maintenance,
        ];
        for mode in &modes {
            let json = serde_json::to_string(mode).unwrap();
            let parsed: RobotModeState = serde_json::from_str(&json).unwrap();
            assert_eq!(&parsed, mode);
        }
    }

    #[test]
    fn run_state_and_fault_serde_roundtrip() {
        for run_state in &[
            RobotRunState::Initializing,
            RobotRunState::Idle,
            RobotRunState::Navigating,
            RobotRunState::Working,
        ] {
            let json = serde_json::to_string(run_state).unwrap();
            let parsed: RobotRunState = serde_json::from_str(&json).unwrap();
            assert_eq!(&parsed, run_state);
        }
        for fault in &[
            RobotFaultState::None,
            RobotFaultState::Fault,
            RobotFaultState::EmergencyStop,
        ] {
            let json = serde_json::to_string(fault).unwrap();
            let parsed: RobotFaultState = serde_json::from_str(&json).unwrap();
            assert_eq!(&parsed, fault);
        }
    }

    /// TASK-166 — only `Automatic` opens work assignment. Written as a positive
    /// test so a new variant is excluded by default rather than by memory.
    #[test]
    fn only_automatic_is_automatic() {
        assert!(RobotModeState::Automatic.is_automatic());
        for mode in &[
            RobotModeState::Unknown,
            RobotModeState::SemiAutomatic,
            RobotModeState::Manual,
            RobotModeState::Maintenance,
        ] {
            assert!(!mode.is_automatic(), "{mode:?} must not read as automatic");
        }
    }

    /// A silent producer must not be read as an automatic robot — that is the
    /// difference between "nobody said" and "it is safe to dispatch".
    #[test]
    fn unreported_mode_defaults_to_unknown() {
        assert_eq!(RobotModeState::default(), RobotModeState::Unknown);
        assert!(!RobotModeState::default().is_automatic());
    }

    // RATIONALE: bit-exact sentinel — constructor pass-through of f64 literals
    // (1.0, 2.0, 0.5) + default-init fields (velocity = 0.0, battery = 1.0).
    // No arithmetic transformation → strict equality is the correct contract.
    #[allow(clippy::float_cmp)]
    #[test]
    fn robot_state_updated_new() {
        let id = Uuid::new_v4();
        let state = RobotStateUpdated::new(id, 1.0, 2.0, 0.5, RobotRunState::Idle);
        assert_eq!(state.robot_id, id);
        assert_eq!(state.x, 1.0);
        assert_eq!(state.y, 2.0);
        assert_eq!(state.theta, 0.5);
        assert_eq!(state.velocity, 0.0);
        assert_eq!(state.battery, 1.0);
        assert_eq!(state.run_state, RobotRunState::Idle);
    }

    /// The constructor asserts a normal robot: automatic key, no fault. Anything
    /// else is set explicitly by the adapter that observed it.
    #[test]
    fn robot_state_updated_new_is_automatic_and_clear() {
        let state = RobotStateUpdated::new(Uuid::nil(), 0.0, 0.0, 0.0, RobotRunState::Idle);
        assert_eq!(state.mode, RobotModeState::Automatic);
        assert!(state.fault.is_clear());
    }

    /// 이월 A4-a — the constructor asserts a pose, so it is localized. Adapters
    /// that cannot resolve one clear the flag explicitly.
    #[test]
    fn robot_state_updated_new_is_localized() {
        let state = RobotStateUpdated::new(Uuid::nil(), 0.0, 0.0, 0.0, RobotRunState::Idle);
        assert!(state.localized);
    }

    /// A payload written before the field existed must not read back as "not
    /// localized" — every producer at the time meant the pose to count.
    #[test]
    fn missing_localized_deserializes_as_localized() {
        let json = r#"{"robot_id":"00000000-0000-0000-0000-000000000000",
            "x":1.0,"y":2.0,"theta":0.0,"velocity":0.0,"battery":1.0,"run_state":"Idle"}"#;
        let parsed: RobotStateUpdated = serde_json::from_str(json).unwrap();
        assert!(parsed.localized);
    }

    /// TASK-166 — a payload that omits the mode reads back as `Unknown`, and an
    /// omitted fault as clear. The asymmetry is deliberate: silence about the key
    /// is not a claim, but silence about a fault is (a robot in trouble says so).
    #[test]
    fn missing_mode_deserializes_as_unknown() {
        let json = r#"{"robot_id":"00000000-0000-0000-0000-000000000000",
            "x":0.0,"y":0.0,"theta":0.0,"velocity":0.0,"battery":1.0,"run_state":"Idle"}"#;
        let parsed: RobotStateUpdated = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.mode, RobotModeState::Unknown);
        assert!(parsed.fault.is_clear());
    }

    #[test]
    fn robot_state_updated_serde_roundtrip() {
        let mut state =
            RobotStateUpdated::new(Uuid::new_v4(), 10.0, 20.0, 1.57, RobotRunState::Navigating);
        state.mode = RobotModeState::Manual;
        state.fault = RobotFaultState::EmergencyStop;
        let json = serde_json::to_string(&state).unwrap();
        let parsed: RobotStateUpdated = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.robot_id, state.robot_id);
        assert_eq!(parsed.run_state, RobotRunState::Navigating);
        assert_eq!(parsed.mode, RobotModeState::Manual);
        assert_eq!(parsed.fault, RobotFaultState::EmergencyStop);
    }

    #[test]
    fn robot_task_event_accessors() {
        let rid = Uuid::new_v4();
        let tid = Uuid::new_v4();
        let events: Vec<RobotTaskEvent> = vec![
            RobotTaskEvent::TaskStarted {
                robot_id: rid,
                task_id: tid,
            },
            RobotTaskEvent::TaskProgress {
                robot_id: rid,
                task_id: tid,
                progress: 0.5,
                message: None,
            },
            RobotTaskEvent::TaskCompleted {
                robot_id: rid,
                task_id: tid,
            },
            RobotTaskEvent::TaskFailed {
                robot_id: rid,
                task_id: tid,
                error: "timeout".into(),
            },
        ];
        for event in &events {
            assert_eq!(event.robot_id(), rid);
            assert_eq!(event.task_id(), tid);
        }
    }

    #[test]
    fn robot_task_event_serde_roundtrip() {
        let rid = Uuid::new_v4();
        let tid = Uuid::new_v4();
        let event = RobotTaskEvent::TaskProgress {
            robot_id: rid,
            task_id: tid,
            progress: 0.75,
            message: Some("approaching target".into()),
        };
        let json = serde_json::to_string(&event).unwrap();
        let parsed: RobotTaskEvent = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.robot_id(), rid);
        assert_eq!(parsed.task_id(), tid);
    }
}
