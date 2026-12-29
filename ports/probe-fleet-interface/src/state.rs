use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::equipment::{DoorFailure, DoorLeftOpen, HandshakeFailure};
use crate::types::CapabilityId;

// ── RobotModeState ──────────────────────────────────────────────────

/// A robot's operating mode, **set by a person turning a physical key; software
/// only reads it** (`domain_model` §3.5).
///
/// The vocabulary is not ours. ISO 3691-4 (driverless industrial trucks, which
/// names AMRs explicitly) defines `automatic` / `manual` / `maintenance`, and
/// IEC 60204-1 §9.2.3.5 requires the mode selector to be **lockable in each
/// position** with **each position corresponding to exactly one mode**. That is
/// why this axis is exclusive and why we cannot write to it: there is no
/// "switch it back to automatic" for us to build. Survey:
/// `docs/safety/machine_safety_requirements.md`.
///
/// Run state and faults are separate axes: [`RobotRunState`] and
/// [`RobotFaultState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub enum RobotModeState {
    /// Not reported yet. **Not automatic**: "I don't know" must never
    /// impersonate "it is automatic". This is the default so a silent producer
    /// cannot open work assignment by omission.
    #[default]
    Unknown,
    /// Automatic. The **only** value that opens work assignment.
    Automatic,
    /// Semi-automatic (hybrid): moves autonomously but around human
    /// confirmation. ISO 3691-4:2023 covers hybrid trucks and VDA5050 reports it
    /// as `SEMIAUTOMATIC`. Deliberately **not** folded into
    /// [`Automatic`](Self::Automatic), so it does not open work assignment.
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

/// What a robot is doing right now: the Fleet assigns it, the robot performs it.
///
/// Independent of [`RobotModeState`]: the key turns mid-task, so *"manual while
/// holding a task"* is a real state (ADR-048). One field cannot name it, which
/// is why these are separate.
///
/// **Every value is progressive**: it names something in progress (`Idle` reads
/// as *idling*). That is the test for membership. `Paused` is a past participle,
/// a condition the robot is *held in* rather than something it is doing, so it
/// rides [`RobotStateUpdated::paused`] as a flag, which is also how VDA5050
/// models it. There is no `Avoiding` either: nothing on this side of the
/// contract could produce it, VDA5050 cannot express it (an avoiding robot is
/// simply `driving`), and the Fleet takes no decision from it. Local obstacle
/// handling lives in `probe-robot`, and the fleet-relevant fact is not *"it is
/// avoiding"* but *"it is not progressing"*, a graded condition that belongs to
/// the alarm axis ([`ReportedAlarm`]).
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
/// **One value, not a set.** A robot can hold several abnormalities at once
/// (VDA5050 carries them as `errors[]` for that reason), but this axis answers
/// only *"may we use this robot"*, and that answer is one bit. *"What is wrong"*
/// belongs to the alarm axis ([`RobotStateUpdated::alarms`]), where the grades
/// live.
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
/// `safetyState.activeEmergencyStop`).
///
/// Rides beside [`RobotFaultState::EmergencyStop`] rather than inside it. The
/// fault axis answers one question, *"may we use this robot"*, and that answer
/// is one bit; splitting the bit into two variants would put an operational
/// detail into a judgement enum, and every reader of the judgement would then
/// have to match two arms to learn nothing new.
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

// ── Alarms (ADR-054) ───────────────────────────────────────────────

/// Alarm severity on the reporting contract (ADR-054).
///
/// A contract-local copy of `probe_robot::AlarmGrade`: this crate deliberately
/// does not depend on the domain (same reason as [`RobotFaultState`]); the fleet
/// translates to the domain enum when it folds a report into its `AlarmManager`.
///
/// **Ordering is load-bearing:** `Critical > Emergency`. `Emergency` is a full
/// stop the robot can recover from; `Critical` means it needs service and will
/// not clear on its own, so it ranks highest even though `Emergency` sounds
/// louder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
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

/// How an active alarm clears: **what the operator must do** (ADR-054).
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

/// What an alarm is about: the closed classification the fleet imposes on every
/// robot, whatever codes it raises (ADR-079 D5). A robot that does not say is filed
/// under [`Other`](Self::Other).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[non_exhaustive]
pub enum AlarmCategory {
    Power,
    Drive,
    SafetySensor,
    Communication,
    /// Localization and navigation.
    Localization,
    /// The payload and the PIO handshake.
    Payload,
    System,
    Other,
}

/// One active alarm a robot reports (ADR-054): the detail behind the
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
    /// Whether the robot refuses new work while this alarm is raised, as its own
    /// alarm table says; `None` when the robot does not say. See
    /// [`refuses_work`](Self::refuses_work).
    #[serde(default)]
    pub blocks_work: Option<bool>,
    /// What the alarm is about; `None` when the robot does not say.
    #[serde(default)]
    pub category: Option<AlarmCategory>,
    /// The numbers and names that say what raised it, for the console's words
    /// for its code; empty when the code needs none or the robot does not say.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub params: std::collections::BTreeMap<String, String>,
}

impl ReportedAlarm {
    /// Whether this alarm keeps work from the robot: what the robot says, or from
    /// [`AlarmGrade::Danger`] up when it does not (ADR-079 Amendment 8).
    #[must_use]
    pub fn refuses_work(&self) -> bool {
        self.blocks_work.unwrap_or(self.grade >= AlarmGrade::Danger)
    }
}

// ── RobotStateUpdated ───────────────────────────────────────────────────

/// State snapshot pushed from Adapter → Core.
///
/// Contains the current pose, velocity, battery, and operating mode.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each flag is a separate fact the robot reports (localized, paused, \
              a protective field breached, ending for a system reset); one state \
              enum over them would have to enumerate their product"
)]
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
    /// The robot leaves its velocity out: the zero above is nobody's word.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub velocity_unsaid: bool,
    /// Battery state of charge (0.0 – 1.0). `None` = the robot does not say, as
    /// before its battery management is first read: not known, never full.
    #[serde(default)]
    pub battery: Option<f64>,
    /// Whether `x`/`y`/`theta` are resolved against the site map (VDA5050
    /// `agvPosition.localized`).
    ///
    /// `false` means the robot has not localized yet: it still reports numbers
    /// (the protocol has no way not to), but they carry no map meaning. The
    /// distinction has to survive this hop, because a robot that has not
    /// localized reports the **origin**, and the origin is a real place on the
    /// map. Dropping the flag makes "I don't know where I am" indistinguishable
    /// from "I am at (0, 0)".
    ///
    /// Adapters that always know the ground truth (the simulator) report
    /// `true`, which is what [`RobotStateUpdated::new`] sets.
    pub localized: bool,
    /// Operating mode: what the physical key says.
    ///
    /// Defaults to [`RobotModeState::Unknown`] when absent, because a payload
    /// that never mentioned the mode did not claim the robot was automatic.
    #[serde(default)]
    pub mode: RobotModeState,
    /// What the robot is doing.
    #[serde(default)]
    pub run_state: RobotRunState,
    /// Whether the robot is **held**, by an interrupt we sent or by its own pause
    /// flag (VDA5050 `paused`).
    ///
    /// A flag rather than a [`RobotRunState`] value, for two reasons. It is a
    /// condition the robot is held *in*, not something it is doing: every run
    /// state names something in progress, and `Paused` is a past participle.
    /// And keeping it beside the run state preserves **what it was doing when it
    /// stopped**: `run_state: Navigating, paused: true` and
    /// `run_state: Working, paused: true` are different situations that a single
    /// `Paused` value would flatten into one.
    #[serde(default)]
    pub paused: bool,
    /// Reported abnormality, if any.
    #[serde(default)]
    pub fault: RobotFaultState,
    /// Who must release the emergency stop, when one is active.
    ///
    /// Invariant: `Some` exactly when [`fault`](Self::fault) is
    /// [`EmergencyStop`](RobotFaultState::EmergencyStop). The fault axis carries
    /// the judgement, this carries the operator's next action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estop_release: Option<EmergencyStopRelease>,
    /// A protective field (scanner, bumper) is violated: **an observation, not an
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
    /// (ADR-051): the binding lives only in fleet memory, but the robot keeps
    /// driving its task across a fleet bounce and re-reports it here, so the fleet
    /// re-pins from the report rather than from a dispatch it no longer remembers
    /// sending. `None` when the robot is idle or the adapter does not report it;
    /// the fleet's own `TaskStarted` path still sets the executing task in that
    /// case, and this field is what makes the fact **survive a fleet restart**.
    /// Maps to VDA5050 `state.orderId`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executing_task: Option<Uuid>,
    /// The mission the robot reports it is executing, when it names one
    /// (ADR-051).
    ///
    /// Lets the fleet reconstruct the `mission_robot` binding and scope reported
    /// progress to a mission after a restart, even when the robot is momentarily
    /// between tasks and [`executing_task`](Self::executing_task) is `None`. Maps
    /// to a conduit `RobotState.executing_mission`; VDA5050 has no mission concept
    /// (an order is a flat node/edge graph), so a VDA5050 robot leaves it `None`.
    /// `None` when idle or unreported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executing_mission: Option<Uuid>,
    /// Tasks of the current mission the robot reports it has **already finished**
    /// (ADR-051).
    ///
    /// The robot holds the execution truth, so after a fleet restart this advances
    /// the fleet's mission frontier: tasks listed here are marked done so their
    /// successors dispatch and the fleet does not re-run work the robot completed
    /// during the outage. Idempotent and forward-only on the fleet side: a task
    /// already done stays done, an unknown task is ignored. Empty in the common
    /// case (nothing to reconcile). A full-fidelity channel (conduit) can carry
    /// it; a VDA5050 robot cannot, and the fleet then leans on `FleetPersist`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub completed_tasks: Vec<Uuid>,
    /// How far along the route of [`executing_task`](Self::executing_task) the
    /// robot has got: the index in that route of the node it drives to next, 0
    /// while it heads for the first, the route's length once it has reached the
    /// last (ADR-051). `None` on a robot that does not say.
    ///
    /// Only the robot knows whether it has reached a node: it drives to the
    /// route's first node from wherever it stands, and the fleet's position
    /// reports cannot tell a robot short of that node from one past it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route_next: Option<u32>,
    /// The release the robot holds for that task: the last
    /// [`Interrupt::Release`](crate::Interrupt::Release) it took, or what its
    /// dispatch released. `None` on a robot that does not say. See ADR-103.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release: Option<ReleaseHeld>,
    /// Where the robot stands on the link into `route_next`: the distance from
    /// the node before it, along the link as the layout draws it, mm. `None`
    /// while `route_next` is absent, 0 or the route's length, or on a robot that
    /// does not say. See ADR-113.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route_offset_mm: Option<u32>,
    /// The route the robot holds for its executing task. `None` on a robot that
    /// does not say; `Some` with no route when it says it holds none. See
    /// ADR-113.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held_route: Option<HeldRouteReport>,
    /// The robot holds [`executing_task`](Self::executing_task) and does not stand on the
    /// route it holds for it: a person moved it. It stands and waits for a route from where
    /// it is. Only the robot judges that; `false` on one that does not say. See ADR-018.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub awaits_route: bool,
    /// The robot has work left that [`executing_task`](Self::executing_task) may not name, an
    /// order somebody else gave it or a cancel it is not through with: free to go again, it may
    /// drive on for that by itself. `false` on a robot that takes work from the fleet alone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub work_left: bool,
    /// The map `x` / `y` / `theta` are in, by the name a layout carries
    /// ([`LayoutRef::map`](crate::LayoutRef::map)). `None` on a robot that does
    /// not say. See ADR-113.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map_id: Option<String>,
    /// Height in that map, m: shown, never judged, since the map names the floor.
    /// `None` on a robot that does not say. See ADR-113.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub z: Option<f64>,
    /// The flow cap the robot holds for that task: the last
    /// [`Interrupt::SpeedCap`](crate::Interrupt::SpeedCap) it took. `None` when
    /// it holds none, or on a robot that does not say. See ADR-103.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_cap: Option<SpeedCapHeld>,
    /// The robot's **current** active-alarm set (ADR-054): the detail behind
    /// [`fault`](Self::fault).
    ///
    /// A snapshot, not a delta: the fleet reconciles this set into its
    /// `AlarmManager` each frame (new codes raise, dropped codes clear), so the
    /// robot stays the authority on its own alarms. Invariant a report should
    /// hold: non-empty **iff** `fault` is not `None`. Empty in the common case;
    /// a full-fidelity channel (conduit) fills it, a VDA5050 robot can only
    /// approximate (two grades, no recovery kind).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alarms: Vec<ReportedAlarm>,
    /// Doors the robot drove through and could not get closed since its last
    /// frame. Each is carried on one frame only: an event, not state, which the
    /// fleet turns into the door's own alarm. See ADR-102.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub doors_left_open: Vec<DoorLeftOpen>,
    /// System resets a person asked for at the robot's panel and the robot
    /// refused, in this frame: an event, not state, which the fleet notes once
    /// per boot and [`seq`](crate::SystemResetRefusal::seq).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub system_reset_refusals: Vec<crate::SystemResetRefusal>,
    /// The robot took a system reset and its process is ending, for its agent to
    /// start it again: what a silence after this frame means.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ending_for_system_reset: bool,
    /// The robot's own load sensor: `Some(true)` a payload on board,
    /// `Some(false)` none, `None` not reported. After a reset this is how the
    /// Fleet learns whether a failed transfer left the payload on the robot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub load: Option<bool>,
    /// What each slot of the payload deck reads by its own sensor, on a robot
    /// with more than one. A slot not listed is not reported;
    /// [`load`](Self::load) still says whether anything is aboard at all. See
    /// ADR-114.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slot_loads: Vec<SlotLoad>,
    /// The robot's last reading of a payload's identifier, carried from the moment
    /// it is made until the robot takes its next dispatch, so the same reading
    /// comes again and again. `None` when nothing has been read since, or on a
    /// robot that reads none. See ADR-115.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_scan: Option<crate::scan::ScanReport>,
    /// What the robot checks of itself and how far it has got: shown, never
    /// judged. `None` on a robot that does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub self_check: Option<crate::self_check::SelfCheck>,
    /// The limits the robot drives by now, each axis with what set it: shown,
    /// never judged. `None` on a robot that does not say. See ADR-099.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drive_limits: Option<crate::drive_report::DriveLimitsReport>,
    /// How far past where its body front comes to rest, at most, the robot's
    /// forward fields reach while it slows to stand on a node, m. The fleet
    /// judges it against the front margin it reads the robot by. `None` on a
    /// robot without field sets, or one that does not say. See ADR-105.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field_stand_reach_m: Option<f64>,
    /// The robot's wireless link as it read it for this frame. `None` on a
    /// robot that does not report one. See ADR-110.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<crate::link_report::LinkSample>,
    /// Optional extra fields (vendor-specific telemetry).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra: Option<serde_json::Value>,
    /// The robot's side of the handover (ADR-088). All `None` on a robot that
    /// does not announce itself.
    #[serde(default)]
    pub handover: crate::handover::HandoverReport,
}

/// One slot's own load sensor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SlotLoad {
    /// The slot's id in the robot model's payload deck.
    pub slot: String,
    /// `Some(true)` a payload in the slot, `Some(false)` none, `None` not
    /// readable.
    pub load: Option<bool>,
}

impl SlotLoad {
    /// What the sensor of `slot` reads.
    #[must_use]
    pub fn new(slot: impl Into<String>, load: Option<bool>) -> Self {
        Self {
            slot: slot.into(),
            load,
        }
    }
}

impl RobotStateUpdated {
    /// A healthy report from an automatic robot at a localized pose.
    ///
    /// The constructor asserts a normal robot: automatic mode, no fault, a
    /// localized pose and a full battery. Adapters reporting anything else set
    /// [`mode`](Self::mode) / [`fault`](Self::fault) explicitly afterwards; the
    /// *serde* default is [`RobotModeState::Unknown`], which is the conservative
    /// reading for a payload that stayed silent.
    #[must_use]
    pub fn new(robot_id: Uuid, x: f64, y: f64, theta: f64, run_state: RobotRunState) -> Self {
        Self {
            robot_id,
            x,
            y,
            theta,
            velocity: 0.0,
            velocity_unsaid: false,
            battery: Some(1.0),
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
            route_next: None,
            release: None,
            route_offset_mm: None,
            held_route: None,
            map_id: None,
            z: None,
            speed_cap: None,
            awaits_route: false,
            work_left: false,
            alarms: Vec::new(),
            doors_left_open: Vec::new(),
            system_reset_refusals: Vec::new(),
            ending_for_system_reset: false,
            load: None,
            slot_loads: Vec::new(),
            last_scan: None,
            self_check: None,
            drive_limits: None,
            field_stand_reach_m: None,
            link: None,
            extra: None,
            handover: crate::handover::HandoverReport::default(),
        }
    }

    /// Set battery level, clamping to `[0.0, 1.0]`.
    pub fn set_battery(&mut self, battery: f64) {
        debug_assert!(
            (0.0..=1.0).contains(&battery),
            "battery must be in [0.0, 1.0], got {battery}"
        );
        self.battery = Some(battery.clamp(0.0, 1.0));
    }
}

/// The flow cap a robot holds for its executing task, as its state frame echoes
/// it: the last [`Interrupt::SpeedCap`](crate::Interrupt::SpeedCap) it took,
/// whether the cap binds its speed or not. See ADR-103.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeedCapHeld {
    /// The revision of that cap, within the task's try.
    pub revision: u32,
    /// mm/s. `None` = that revision lifted the cap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_mmps: Option<u32>,
}

/// The release a robot holds for its executing task, as its state frame echoes
/// it: how far its dispatch or the last [`Interrupt::Release`](crate::Interrupt::Release)
/// it took lets it drive. See ADR-103 and ADR-113.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseHeld {
    /// The number of that release within the try; 0 for what the dispatch
    /// released. It tells the fleet the release arrived and where to number on
    /// after a restart; the robot does not drop a release for it.
    pub revision: u32,
    /// The index of the last route node released: the robot stands on it, or
    /// `beyond_mm` past it, until more is released.
    pub until: u32,
    /// How far past the node at `until` the robot holds a release, along the link
    /// to the next route node, mm. 0 = up to the node.
    #[serde(default)]
    pub beyond_mm: u32,
}

impl ReleaseHeld {
    /// What a dispatch releases: up to the node at `until`, numbered 0, none
    /// beyond it.
    #[must_use]
    pub const fn dispatched(until: u32) -> Self {
        Self {
            revision: 0,
            until,
            beyond_mm: 0,
        }
    }

    /// How far the release reaches: the node and the distance past it. Releases
    /// are ordered by it, and only ever grow.
    #[must_use]
    pub const fn reach(&self) -> (u32, u32) {
        (self.until, self.beyond_mm)
    }
}

/// The route a robot reports it holds, as a state frame carries it: what the
/// robot said, so "not told" never reads as "none" (as
/// [`LayoutSlot`](crate::LayoutSlot) does). See ADR-113.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct HeldRouteReport {
    /// The route held; `None` = the robot says it holds none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<HeldRoute>,
}

/// A route a robot holds: what the fleet needs to recompute its
/// [`route_hash`](crate::route_hash). The nodes are not in it: the robot gives
/// them in a [`RobotTaskEvent::RouteReport`] when asked. See ADR-113.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeldRoute {
    /// The try of the task the route came with
    /// ([`TaskSpec::attempt`](crate::TaskSpec::attempt)).
    pub attempt: u32,
    /// [`route_hash`](crate::route_hash) of the dispatch the robot took.
    pub hash: String,
    /// The layout the route was planned on, as the dispatch carried it: not the
    /// one the robot has switched on. `None` for a dispatch that named none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<crate::handover::LayoutRef>,
    /// The dispatch's [`TaskSpec::starts_on_link`](crate::TaskSpec::starts_on_link).
    #[serde(default)]
    pub starts_on_link: bool,
    /// The dispatch's [`TaskSpec::rejoin`](crate::TaskSpec::rejoin).
    #[serde(default)]
    pub rejoin: bool,
}

// ── RobotTaskEvent ──────────────────────────────────────────────────────

/// Task progress event pushed from Adapter → Core.
///
/// Delivered via the event channel; this is how the Core learns about
/// actual execution results (BR-002: `AdapterAck` is receipt only).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
        /// Where and why the task's equipment handshake failed. `None` when the
        /// task failed elsewhere, or the robot does not report it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        handshake: Option<HandshakeFailure>,
        /// Where and why the task's run at a door on its route failed. `None`
        /// when the task failed elsewhere. Boxed so the rare door failure does
        /// not widen every task event. See ADR-102.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        door: Option<Box<DoorFailure>>,
        /// The attempt of the dispatch this ends, as the robot gives it back. 0 =
        /// not given: a robot or adapter that does not number attempts.
        #[serde(default)]
        attempt: u32,
    },
    /// The robot's answer to an [`Interrupt::SayRoute`](crate::Interrupt::SayRoute):
    /// the route it holds, with its nodes. An event, not state: it comes once per
    /// question, and the fleet checks it against the robot's latest state frame
    /// before it uses it. See ADR-113.
    RouteReport {
        robot_id: Uuid,
        /// The task the route is held for; `None` when the robot holds none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        task_id: Option<Uuid>,
        /// What the state frame says of the route; `None` when the robot holds
        /// none. Boxed so the rare answer does not widen every task event.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        route: Option<Box<HeldRoute>>,
        /// The route's node ids in order; empty when the robot holds none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        nodes: Vec<String>,
    },
}

impl RobotTaskEvent {
    #[must_use]
    pub fn robot_id(&self) -> Uuid {
        match self {
            Self::TaskStarted { robot_id, .. }
            | Self::TaskProgress { robot_id, .. }
            | Self::TaskCompleted { robot_id, .. }
            | Self::TaskFailed { robot_id, .. }
            | Self::RouteReport { robot_id, .. } => *robot_id,
        }
    }

    /// The task the event is about; nil for a [`RouteReport`](Self::RouteReport)
    /// of a robot that holds no route, which is about no task.
    #[must_use]
    pub fn task_id(&self) -> Uuid {
        match self {
            Self::TaskStarted { task_id, .. }
            | Self::TaskProgress { task_id, .. }
            | Self::TaskCompleted { task_id, .. }
            | Self::TaskFailed { task_id, .. } => *task_id,
            Self::RouteReport { task_id, .. } => task_id.unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tripwire: `RobotTaskEvent` is `#[non_exhaustive]`, so the fleet server
    /// absorbs unknown variants with a wildcard arm. Absorbing is safe only for
    /// progress-like events: a future **terminal** variant (rejected, cancelled)
    /// absorbed silently would leave its mission in flight forever. Adding a
    /// variant breaks this exhaustive match at compile time; review the fleet's
    /// wildcard fallbacks, then update the inventory here.
    #[test]
    fn robot_task_event_variant_inventory_is_reviewed() {
        fn inventory(event: &RobotTaskEvent) -> &'static str {
            match event {
                RobotTaskEvent::TaskStarted { .. } => "TaskStarted",
                RobotTaskEvent::TaskProgress { .. } => "TaskProgress",
                RobotTaskEvent::TaskCompleted { .. } => "TaskCompleted",
                RobotTaskEvent::TaskFailed { .. } => "TaskFailed",
                RobotTaskEvent::RouteReport { .. } => "RouteReport",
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

    /// Only `Automatic` opens work assignment. Written as a positive test so a
    /// new variant is excluded by default rather than by memory.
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
        assert_eq!(state.battery, Some(1.0));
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

    /// The constructor asserts a pose, so it is localized. Adapters that cannot
    /// resolve one clear the flag explicitly.
    #[test]
    fn robot_state_updated_new_is_localized() {
        let state = RobotStateUpdated::new(Uuid::nil(), 0.0, 0.0, 0.0, RobotRunState::Idle);
        assert!(state.localized);
    }

    /// A payload that does not say whether the pose means anything is refused:
    /// reading it as localized would turn "I don't know where I am" into a
    /// place on the map.
    #[test]
    fn a_payload_without_localized_is_refused() {
        let json = r#"{"robot_id":"00000000-0000-0000-0000-000000000000",
            "x":1.0,"y":2.0,"theta":0.0,"velocity":0.0,"battery":1.0,"run_state":"Idle"}"#;
        let err = serde_json::from_str::<RobotStateUpdated>(json).unwrap_err();
        assert!(err.to_string().contains("localized"), "{err}");
    }

    /// A payload that omits the mode reads back as `Unknown`, and an omitted
    /// fault as clear. The asymmetry is deliberate: silence about the key is not a
    /// claim, but silence about a fault is (a robot in trouble says so).
    #[test]
    fn missing_mode_deserializes_as_unknown() {
        let json = r#"{"robot_id":"00000000-0000-0000-0000-000000000000",
            "x":0.0,"y":0.0,"theta":0.0,"velocity":0.0,"battery":1.0,"localized":true,
            "run_state":"Idle"}"#;
        let parsed: RobotStateUpdated = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.mode, RobotModeState::Unknown);
        assert!(parsed.fault.is_clear());
    }

    #[test]
    fn robot_state_updated_serde_roundtrip() {
        // Every field differs from its constructor / serde default, so a field
        // that is dropped or renamed on the wire cannot round-trip by accident.
        let mut state =
            RobotStateUpdated::new(Uuid::new_v4(), 10.5, 20.25, 1.5, RobotRunState::Navigating);
        state.velocity = 0.75;
        state.velocity_unsaid = true;
        state.battery = Some(0.625);
        state.localized = false;
        state.mode = RobotModeState::Manual;
        state.paused = true;
        state.fault = RobotFaultState::EmergencyStop;
        state.estop_release = Some(EmergencyStopRelease::Remote);
        state.field_violation = true;
        state.active_capabilities = vec![CapabilityId::new("navigation")];
        state.executing_task = Some(Uuid::new_v4());
        state.executing_mission = Some(Uuid::new_v4());
        state.completed_tasks = vec![Uuid::new_v4()];
        state.alarms = vec![ReportedAlarm {
            code: "E-STOP".into(),
            grade: AlarmGrade::Emergency,
            message: "emergency stop pressed".into(),
            recovery: AlarmRecovery::Manual,
            blocks_work: Some(true),
            category: None,
            params: std::collections::BTreeMap::from([("button".to_owned(), "front".to_owned())]),
        }];
        state.extra = Some(serde_json::json!({"vendor": "x"}));
        let json = serde_json::to_string(&state).unwrap();
        let parsed: RobotStateUpdated = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, state);
    }

    /// An alarm with no params is written without them, and one read without
    /// them, as from a build that predates them, has none.
    #[test]
    fn an_alarm_without_params_is_written_and_read_without_them() {
        let alarm = ReportedAlarm {
            code: "c".into(),
            grade: AlarmGrade::Warning,
            message: String::new(),
            recovery: AlarmRecovery::Auto,
            blocks_work: None,
            category: None,
            params: std::collections::BTreeMap::new(),
        };
        let json = serde_json::to_value(&alarm).unwrap();
        assert!(json.get("params").is_none(), "{json}");
        let parsed: ReportedAlarm = serde_json::from_value(json).unwrap();
        assert_eq!(parsed, alarm);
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
                door: None,
                robot_id: rid,
                task_id: tid,
                error: "timeout".into(),
                handshake: None,
                attempt: 0,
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
        assert_eq!(parsed, event);
    }

    #[test]
    fn an_alarm_keeps_work_away_as_the_robot_says_or_from_danger_up() {
        let alarm = |grade, blocks_work| ReportedAlarm {
            code: "c".into(),
            grade,
            message: String::new(),
            recovery: AlarmRecovery::Auto,
            blocks_work,
            category: None,
            params: std::collections::BTreeMap::new(),
        };
        assert!(!alarm(AlarmGrade::Warning, None).refuses_work());
        assert!(alarm(AlarmGrade::Danger, None).refuses_work());
        assert!(alarm(AlarmGrade::Critical, None).refuses_work());
        assert!(alarm(AlarmGrade::Warning, Some(true)).refuses_work());
        assert!(!alarm(AlarmGrade::Danger, Some(false)).refuses_work());
    }
}
