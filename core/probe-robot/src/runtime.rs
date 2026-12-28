use probe_fleet_interface::types::{Capabilities, TaskSpec};
use probe_motion::drive_limits::{Axes, Axis, DriveLimits};
use uuid::Uuid;

use crate::admission;
use crate::alarm::{
    ActiveAlarms, AlarmCode, AlarmTable, BATTERY_ALARMS, CATALOG, StopMode, WARNING_FIELDS, codes,
};
use crate::blocked::{Blocked, DEFAULT_BLOCKED_DANGER_MS};
use crate::drive::{
    HandDrivenDrive, HandOnWheels, SteerFault, SteerFaultDrive, VirtualDrive, WheelDrive,
    steering_angles, steering_still, steering_wheels,
};
use crate::envelope::MotionEnvelope;
use crate::error::RobotError;
use crate::field_set::{FieldSetConfig, FieldSetSelector, WorkStage, cap_ground_speed};
use crate::kinematics;
use crate::motion::{SlideHold, VelocityShaper, sanitize_velocity_factor};
use crate::motor::{MotorController, SteeringReadiness};
use crate::odometry::OdometryEngine;
use crate::path_follower::{LegDeviation, LegTuning, PathFault, PathFollower};
use crate::pause::SafetyPause;
use crate::payload_limits::{CarriedLimits, DriveLimitsReport, DriveOverlay, PayloadLimits};
use crate::safety::{SafetyMonitor, SafetySpeedLimit};
use crate::snapshot::{BatteryStatus, ContactorBankStatus};
use crate::start_warning::{StartWarning, StartWarningConfig};
use crate::state::{RobotFaultState, RobotModeState, RobotRunState};
use crate::steer_check::{
    SteerCheck, SteerCheckReport, SteerCheckSpec, SteerOutcome, SteerUnconfirmed,
};
use crate::types::{
    AlarmGrade, DriveMethod, KinematicsModel, Pose, RobotVelocity, VelocityCommand, Waypoint,
    WheelVelocities,
};
use crate::vibration_band::{BandCrossing, Crossing, Reach, held_below, out_of_bands};

/// Configuration for creating a [`RobotRuntime`].
///
/// Localization strategy (reflector, SLAM, fusion, ...) is chosen by the
/// `LocalizationPort` implementation at the runtime/bundle layer (ADR-013, ADR-014).
/// This config carries only the kinematics and the initial wheel-odometry pose that
/// [`OdometryEngine`] needs.
#[derive(Debug, Clone)]
pub struct RobotRuntimeConfig {
    pub robot_id: Uuid,
    pub capabilities: Capabilities,
    pub kinematics: KinematicsModel,
    pub wheelbase: f64,
    pub max_linear: f64,
    pub max_angular: f64,
    /// `SingleSteer` eccentric offset in meters. 0.0 for ideal bicycle model.
    pub eccentric_offset: f64,
    /// How far the `SingleSteer` wheel steers either way (rad); see
    /// [`Self::corner_radius`].
    pub max_steer_angle: f64,
    pub initial_x: f64,
    pub initial_y: f64,
    pub initial_theta: f64,
    /// Alarm grades for this model: catalog defaults plus overrides (ADR-079 D2).
    pub alarm_table: AlarmTable,
    /// The battery comes from a BMS device through the safety thread; the runtime's
    /// own simulated level then raises no battery alarms.
    pub battery_from_device: bool,
    /// The safety scanner's field sets; `None` for a robot without one, which then has
    /// no field-set speed limit.
    pub field_sets: Option<FieldSetConfig>,
    /// The warning before an automatic start after a long standstill.
    pub start_warning: StartWarningConfig,
    /// How long the robot is blocked by its software protective field before that alarm
    /// rises to a danger, ms.
    pub blocked_danger_ms: u32,
    /// How this model drives legs with an attitude rule, docking included.
    pub leg_tuning: LegTuning,
    /// How this model checks its steering standing still; `None` for one that does
    /// not. A simulated robot's drive reads the switches it fits.
    pub steer_check: Option<SteerCheckSpec>,
    /// A steering wheel the simulated drive fails, and how; `None` for one that
    /// steers as asked. Only the drive the runtime starts with simulates it.
    pub steer_fault: Option<(usize, SteerFault)>,
    /// A person's hand on the simulated drive's wheels; `None` for a robot nobody moves
    /// so. Only the drive the runtime starts with heeds it.
    pub by_hand: Option<HandOnWheels>,
}

/// What a robot can do at all, as the motion kernel's hardware axes: its top speed
/// `max_linear` (m/s), its drive profile's rates and jerk, and the lateral
/// acceleration its leg tuning drives curves at. Lateral jerk it leaves to a
/// payload.
#[must_use]
pub fn hardware_limits(
    max_linear: f64,
    profile: &crate::types::DriveProfile,
    tuning: &LegTuning,
) -> Axes<Option<f64>> {
    let positive = |value: f64| (value.is_finite() && value > 0.0).then_some(value);
    Axes::from_fn(|axis| match axis {
        Axis::Speed => positive(max_linear),
        Axis::Accel => positive(profile.linear_accel),
        Axis::Decel => positive(profile.linear_decel),
        Axis::AngularAccel => positive(profile.angular_accel),
        Axis::LateralAccel => tuning.curve_lateral_accel.and_then(positive),
        Axis::Jerk => positive(profile.linear_jerk),
        Axis::LateralJerk => None,
    })
}

impl RobotRuntimeConfig {
    /// What a robot of this config can do at all, as its runtime reports it before
    /// anything changes its drive profile. See [`hardware_limits`].
    #[must_use]
    pub fn hardware_limits(&self) -> Axes<Option<f64>> {
        hardware_limits(
            self.max_linear,
            &crate::types::DriveProfile::for_method(DriveMethod::Straight),
            &self.leg_tuning,
        )
    }

    #[must_use]
    pub fn new(robot_id: Uuid, capabilities: Capabilities) -> Self {
        Self {
            robot_id,
            capabilities,
            kinematics: KinematicsModel::Differential,
            wheelbase: 0.5,
            max_linear: 1.5,
            max_angular: 1.0,
            eccentric_offset: 0.0,
            max_steer_angle: crate::motor::DEFAULT_MAX_STEER_RAD,
            initial_x: 0.0,
            initial_y: 0.0,
            initial_theta: 0.0,
            alarm_table: AlarmTable::catalog(),
            battery_from_device: false,
            field_sets: None,
            start_warning: StartWarningConfig::default(),
            blocked_danger_ms: DEFAULT_BLOCKED_DANGER_MS,
            leg_tuning: LegTuning::default(),
            steer_check: None,
            steer_fault: None,
            by_hand: None,
        }
    }

    #[must_use]
    pub fn with_kinematics(mut self, model: KinematicsModel, wheelbase: f64) -> Self {
        self.kinematics = model;
        self.wheelbase = wheelbase;
        self
    }

    #[must_use]
    pub fn with_position(mut self, x: f64, y: f64, theta: f64) -> Self {
        self.initial_x = x;
        self.initial_y = y;
        self.initial_theta = theta;
        self
    }

    #[must_use]
    pub fn with_velocity_limits(mut self, max_linear: f64, max_angular: f64) -> Self {
        self.max_linear = max_linear;
        self.max_angular = max_angular;
        self
    }

    /// Sets the `SingleSteer` eccentric offset (meters).
    #[must_use]
    pub fn with_eccentric_offset(mut self, offset: f64) -> Self {
        self.eccentric_offset = offset;
        self
    }

    /// Sets how far the `SingleSteer` wheel steers either way (rad).
    #[must_use]
    pub fn with_max_steer_angle(mut self, angle: f64) -> Self {
        self.max_steer_angle = angle;
        self
    }

    /// The tightest radius this robot turns at when it cannot turn on the spot
    /// ([`kinematics::corner_radius`]); `None` for one that can. Its path's
    /// corners are rounded off to it.
    #[must_use]
    pub fn corner_radius(&self) -> Option<f64> {
        kinematics::corner_radius(self.kinematics, self.wheelbase, self.max_steer_angle)
    }

    /// Sets the model's alarm table.
    #[must_use]
    pub fn with_alarm_table(mut self, table: AlarmTable) -> Self {
        self.alarm_table = table;
        self
    }

    /// Takes the battery from a BMS device instead of the simulated level.
    #[must_use]
    pub fn with_battery_from_device(mut self) -> Self {
        self.battery_from_device = true;
        self
    }

    /// Selects the safety scanner's field set every tick and holds the robot to the
    /// confirmed set's speed.
    #[must_use]
    pub fn with_field_sets(mut self, field_sets: FieldSetConfig) -> Self {
        self.field_sets = Some(field_sets);
        self
    }

    /// Sets how long a standstill calls for a start warning and how long it lasts.
    #[must_use]
    pub fn with_start_warning(mut self, start_warning: StartWarningConfig) -> Self {
        self.start_warning = start_warning;
        self
    }

    /// Sets how long the robot is blocked before that alarm rises to a danger, ms.
    #[must_use]
    pub fn with_blocked_danger_ms(mut self, ms: u32) -> Self {
        self.blocked_danger_ms = ms;
        self
    }

    /// Sets how this model drives legs with an attitude rule.
    #[must_use]
    pub fn with_leg_tuning(mut self, leg_tuning: LegTuning) -> Self {
        self.leg_tuning = leg_tuning;
        self
    }

    /// Sets how this model checks its steering; `None` for one that does not.
    #[must_use]
    pub fn with_steer_check(mut self, steer_check: Option<SteerCheckSpec>) -> Self {
        self.steer_check = steer_check;
        self
    }

    /// Sets the steering wheel the simulated drive fails; `None` for none.
    #[must_use]
    pub fn with_steer_fault(mut self, steer_fault: Option<(usize, SteerFault)>) -> Self {
        self.steer_fault = steer_fault;
        self
    }

    /// Lets a person move the simulated robot by `hand`; `None` for nobody.
    #[must_use]
    pub fn with_by_hand(mut self, hand: Option<HandOnWheels>) -> Self {
        self.by_hand = hand;
        self
    }
}

/// Events produced by the runtime.
///
/// [`RobotRuntime::tick`] returns the events of that tick. Events raised by commands
/// (`set_mode`, `emergency_stop`, ...) wait for [`RobotRuntime::drain_events`];
/// `tick` clears that queue first, so drain it before ticking.
#[derive(Debug, Clone)]
pub enum RuntimeEvent {
    /// The run axis moved.
    ///
    /// Mode and fault changes do not raise this event; they have
    /// [`RuntimeEvent::ModeChanged`] and [`RuntimeEvent::FaultChanged`].
    StateChanged {
        from: RobotRunState,
        to: RobotRunState,
    },
    /// The operating mode changed. Observed, not chosen by software.
    ModeChanged {
        from: RobotModeState,
        to: RobotModeState,
    },
    /// The fault axis changed.
    FaultChanged {
        from: RobotFaultState,
        to: RobotFaultState,
    },
    /// An alarm was raised, reported once until it clears. Another alarm of the same
    /// grade is reported on its own.
    AlarmRaised { code: AlarmCode, grade: AlarmGrade },
    /// A raised alarm is graded another grade while it stands, as one a robot is blocked
    /// by for long.
    AlarmRegraded { code: AlarmCode, grade: AlarmGrade },
    /// A raised alarm cleared.
    AlarmCleared { code: AlarmCode },
    /// Current navigation task completed (all waypoints reached).
    NavigationCompleted { task_id: Uuid },
    /// The robot dropped the current navigation task at a leg it found it cannot
    /// drive, standing where that leg starts. `retried`: the leg's precise stop was
    /// missed and its waypoint leaves that to the sender to retry
    /// ([`Waypoint::retry_miss`]), so no work fault stands for it.
    NavigationFailed {
        task_id: Uuid,
        fault: PathFault,
        retried: bool,
    },
    /// The runtime refused to start this navigation task; nothing moved. The error
    /// returned to the caller says why.
    NavigationRefused { task_id: Uuid },
    /// The current navigation task was cancelled and the robot stands. A cancel
    /// taken while the robot turned on the spot ends once the turn is finished,
    /// one taken while it drove once it slowed to a stand; any other ends at once.
    /// A cancel that finds the robot on no task names the task last sent to start:
    /// it is over, and whoever asks missed how it ended. See ADR-106.
    NavigationCancelled { task_id: Uuid },
    /// The robot let the current navigation task go short of its end, by no fault
    /// of the path and no cancel: `stop` is the full stop latched then, or
    /// [`RobotFaultState::None`] where start-up was asked for again under way. A
    /// path may start and be let go between two looks at [`RobotRuntime::current_task`],
    /// so only this event tells of it for certain.
    NavigationDropped {
        task_id: Uuid,
        stop: RobotFaultState,
    },
    /// A pausing alarm stopped the robot; it keeps its task and path (ADR-079
    /// Amendment 2). `code` is the first pausing alarm in catalog order.
    SafetyPaused { code: AlarmCode },
    /// Every pausing alarm stayed clear for its resume hold; the robot moves on.
    SafetyResumed,
    /// A person held the reset button past the long press and let it go, and the robot
    /// takes the system reset: the drive server ends for its agent to start it again.
    SystemResetRequested,
    /// A person asked for a system reset at the robot and it was refused.
    SystemResetRefused {
        reason: crate::system_reset::SystemResetRefusal,
    },
}

/// Room reserved for pending events beyond alarms, so pushing them does not allocate on
/// the real-time path. One command or one tick raises about six besides alarm changes,
/// which are at most one per catalog code.
const PENDING_EVENTS_HEADROOM: usize = 64;

/// Where a person's alarm reset stands: taken and waiting for the first safety cycle
/// after it, or settled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResetPhase {
    Settled,
    Requested,
}

/// What stops the robot fully beside a stop software asked for: each is let go at the
/// robot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopCause {
    /// A wired emergency stop.
    EstopInput,
    /// The protective stop of the hardware.
    HwProtective,
    /// Any other cause.
    Fault,
}

/// How a person moves the robot off its path, as its wheels read it: less is the
/// wheels' own rest, not a move.
const MOVED_M: f64 = 0.01;
const MOVED_RAD: f64 = 0.01;

/// How far from where its own drive took it a robot that slowed to a stand is still
/// taken to have come there by itself: the wheels lag what they are asked by up to
/// [`SLOWED_S`] of the speed they had, and its localization corrects it on the way.
const SLOWED_M: f64 = 0.05;
const SLOWED_RAD: f64 = 0.05;
const SLOWED_S: f64 = 0.5;
/// Below this the wheels of a robot asked to stand stand, m/s and rad/s.
const STILL_MPS: f64 = 0.01;
const STILL_RADPS: f64 = 0.02;

/// A robot slowing to a stand by itself, off automatic.
#[derive(Debug, Clone, Copy)]
struct Slowing {
    /// Where what its drive was asked has brought it by now.
    brought_to: Pose,
    /// How its wheels moved it as it left automatic.
    from: RobotVelocity,
}

impl Slowing {
    /// Whether the robot may be at `pose` with nobody having moved it.
    fn explains(&self, pose: Pose) -> bool {
        let turned = crate::kinematics::delta_theta(self.brought_to.theta, pose.theta).abs();
        let turns = SLOWED_S.mul_add(self.from.omega.abs(), SLOWED_RAD);
        let speed = self.from.vx.hypot(self.from.vy);
        let (dx, dy) = (pose.x - self.brought_to.x, pose.y - self.brought_to.y);
        let (along, aside) = if speed > 0.0 {
            let heading = self.brought_to.theta + self.from.vy.atan2(self.from.vx);
            let (sin, cos) = heading.sin_cos();
            (dx * cos + dy * sin, dy * cos - dx * sin)
        } else {
            (0.0, dx.hypot(dy))
        };
        // On past there it goes on turning as it did.
        let ahead = along.max(0.0);
        turned <= turns
            && along >= -SLOWED_M
            && ahead <= SLOWED_S.mul_add(speed, SLOWED_M)
            && aside.abs() <= ahead.mul_add(turns, SLOWED_M)
    }
}

/// What people did with the robot since its operating switch left automatic.
#[derive(Debug, Clone, Copy, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is a separate fact, and more than one may hold at once"
)]
struct Hands {
    /// The switch left automatic on the path the robot holds, which is not judged
    /// until it is back: a person moves the robot as they like.
    away: bool,
    /// Where the robot first stood since, `(x, y, theta)`; `None` while it slows, and
    /// where it was moved before it stood.
    stood: Option<(f64, f64, f64)>,
    /// How it came to a stand since; `None` where the switch has not left automatic.
    slowing: Option<Slowing>,
    /// It was moved as it slowed: back on automatic it slows on, and is judged once it
    /// stands.
    swept: bool,
    /// A person moved the robot on the path it holds, and it drives on from there.
    moved: bool,
    /// The robot stands off the path it holds and waits for another.
    off_path: bool,
    /// People took the robot over, and it has not been back on automatic since.
    taken_over: bool,
    /// The robot was found elsewhere than it was driven, and its path is not judged
    /// from there yet.
    carried: bool,
    /// The pose is where a person says the robot is, or where it is carried past, not
    /// where it was found: no path is judged by it.
    unplaced: bool,
}

/// Who holds the robot still on its path. Each lets go of its own hold only.
#[derive(Debug, Clone, Copy, Default)]
struct Holds {
    /// The robot was found elsewhere than it was driven, and has yet to take the place.
    place: bool,
    /// The fleet, for traffic.
    fleet: bool,
    /// The robot's own work at equipment.
    work: bool,
}

/// Robot runtime, the aggregate root of the robot domain.
///
/// The same runtime drives simulated and real robots. It advances via
/// [`tick`](Self::tick), producing [`RuntimeEvent`]s.
///
/// Fields are `pub(crate)` for test access. Production code should use the accessor
/// methods; direct field mutation may break invariants (e.g. `run` must go through
/// `transition()`).
pub struct RobotRuntime {
    pub(crate) robot_id: Uuid,
    pub(crate) capabilities: Capabilities,
    /// Run axis: what the robot is doing.
    pub(crate) run: RobotRunState,
    /// Mode axis, set by a person on the operating switch; software only reads it.
    /// Defaults to `Automatic` for a robot without a switch reader.
    pub(crate) mode: RobotModeState,
    /// Fault axis, reported by the robot.
    pub(crate) fault: RobotFaultState,
    pub(crate) odometry: OdometryEngine,
    pub(crate) path_follower: PathFollower,
    pub(crate) motor: MotorController,
    pub(crate) shaper: VelocityShaper,
    /// What the payloads aboard let the robot drive at. See ADR-099.
    payload: PayloadLimits,
    /// How the robot crosses the payloads' vibration bands.
    bands: BandCrossing,
    /// The wheel drives; the odometry moves by their feedback.
    pub(crate) drive: Box<dyn WheelDrive>,
    pub(crate) steering_readiness: SteeringReadiness,
    pub(crate) safety: SafetyMonitor,
    pub(crate) battery: f64,
    pub(crate) current_velocity: VelocityCommand,
    /// What the odometry moved the robot at over the last tick, in its own frame:
    /// what the wheel drives' feedback read, zero on a tick that moved no wheel.
    measured_velocity: RobotVelocity,
    pub(crate) current_task_id: Option<Uuid>,
    /// The buffer of a path let go, until [`take_let_go`](Self::take_let_go).
    let_go: Vec<Waypoint>,
    /// The task a cancel came for while the robot turned on the spot: it finishes
    /// the turn, then drops the task. See [`Self::cancel_task`].
    cancel_after_turn: Option<Uuid>,
    /// The task a cancel came for while the robot drove: it slows to a stand as a
    /// hold slows it, then drops the task. See [`Self::cancel_task`].
    cancel_when_still: Option<Uuid>,
    /// The task whose path the follower holds: kept once the path is driven, so
    /// its end stays readable until the next path starts.
    path_task_id: Option<Uuid>,
    /// Where the robot stood as it took its path, `(x, y)`.
    path_from: (f64, f64),
    hands: Hands,
    /// The task last sent to start, taken or refused, which a cancel that finds
    /// none held names.
    last_sent: Option<Uuid>,
    /// A release that came for a path before the path started, `(task, count)`:
    /// taken up when that path starts. See [`Self::release_path`].
    early_release: Option<(Uuid, usize)>,
    /// The fleet's flow cap, `(take, m/s)`: the take is the fleet task the cap is
    /// for, as the robot numbers the tasks it takes, and `None` is no cap. See
    /// [`Self::set_fleet_speed_cap`].
    fleet_cap: (u64, Option<f64>),
    pub(crate) pending_events: Vec<RuntimeEvent>,
    /// A person's alarm reset waits for the first safety cycle sampled after it.
    pub(crate) reset: ResetPhase,
    /// The alarms that called for a full stop since the last reset settled, those gone
    /// since too, beside software's own request and the latches.
    stop_causes: ActiveAlarms,
    pub(crate) alarm_table: AlarmTable,
    /// The alarms reported so far; the next tick reports only what differs.
    pub(crate) alarms: ActiveAlarms,
    pub(crate) pause: SafetyPause,
    pub(crate) battery_from_device: bool,
    pub(crate) fields: Option<FieldSetSelector>,
    /// What held the last tick's drive down to the creep band.
    speed_held: SpeedHeld,
    /// What the last tick drove by beside the payload limits.
    overlay: DriveOverlay,
    /// The stage of work at equipment the handshake last reported.
    work_stage: Option<WorkStage>,
    /// Who holds the robot still on its path.
    holds: Holds,
    /// The field set the scanner last confirmed and its breached warning fields, as the
    /// control loop passed them in.
    pub(crate) field_report: (Option<u8>, u16),
    /// The path follower's command on the last tick the robot drove its path; `None`
    /// before the path's first.
    path_command: Option<VelocityCommand>,
    field_stop: FieldStop,
    /// How long the robot has got no farther for its software protective field.
    blocked: Blocked,
    /// Whether the brake is released, as the control loop passed it in; `None` for a
    /// robot without a brake device.
    pub(crate) brake_released: Option<bool>,
    /// Whether the last tick's motion needs the brake released.
    pub(crate) brake_release_wanted: bool,
    pub(crate) start_warning: StartWarning,
    /// The last tick's worst alarm grade.
    pub(crate) grade: Option<AlarmGrade>,
    /// The robot's check of its steering.
    steering: Steering,
}

/// What the software protective field has to do with the pause under way, its resume
/// hold included.
#[derive(Debug, Clone, Copy, Default)]
struct FieldStop {
    /// The field was breached in it. See ADR-079 Am.14.
    holds: bool,
    /// No other alarm paused the robot since it began.
    alone: bool,
    /// The robot would drive on if the field let it: neither at the end of what it was
    /// let drive nor held to a speed of 0, as of the last tick it stood on its path.
    goes: bool,
}

/// The robot's check of its steering, standing still: how its model checks it,
/// the check under way and where the checks stand. See ADR-090.
#[derive(Debug, Clone, Default)]
struct Steering {
    /// `None` for a model that does not check its steering.
    spec: Option<SteerCheckSpec>,
    /// A check asked for, `None` when none is.
    asked: Option<SteerRun>,
    report: SteerCheckReport,
    /// The last tick turned the wheels for the check: the robot did not stand.
    turned: bool,
}

/// Where a steering check asked for stands.
#[derive(Debug, Clone, Copy)]
enum SteerRun {
    /// Waiting for the start warning to be given.
    Warning,
    /// Turning the wheels.
    Turning(SteerCheck),
}

impl std::fmt::Debug for RobotRuntime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RobotRuntime")
            .field("robot_id", &self.robot_id)
            .field("run", &self.run)
            .field("mode", &self.mode)
            .field("fault", &self.fault)
            .field("battery", &self.battery)
            .finish_non_exhaustive()
    }
}

/// What held a robot's drive down to the creep band its warning fields leave it,
/// cause by cause: both where they tie. See ADR-099.
#[derive(Debug, Clone, Copy, Default)]
struct SpeedHeld {
    /// The battery's regeneration limit.
    regen: bool,
    /// What the robot carries.
    payload: bool,
}

impl SpeedHeld {
    /// Raises the alarm of each cause into `active`.
    fn raise(self, active: &mut ActiveAlarms) {
        if self.regen {
            active.raise(codes::SPEED_HELD_BY_BATTERY_REGEN);
        }
        if self.payload {
            active.raise(codes::SPEED_HELD_BY_PAYLOAD);
        }
    }
}

impl RobotRuntime {
    /// Create a new runtime from config. Starts in `Initializing` state.
    #[must_use]
    pub fn new(config: RobotRuntimeConfig) -> Self {
        // Build FK instance — shared by OdometryEngine (integration + saturation).
        let fk: Box<dyn kinematics::ForwardKinematics + Send + Sync> = if config.kinematics
            == KinematicsModel::SingleSteer
            && config.eccentric_offset.abs() > 1e-9
        {
            Box::new(kinematics::SingleSteerFK::with_offset(
                config.wheelbase,
                config.eccentric_offset,
            ))
        } else {
            kinematics::create_forward_kinematics(config.kinematics, config.wheelbase)
        };

        let odometry =
            OdometryEngine::with_fk(fk, config.initial_x, config.initial_y, config.initial_theta);
        let mut motor = MotorController::new(config.kinematics, config.wheelbase);
        motor.max_linear = config.max_linear;
        motor.max_angular = config.max_angular;
        motor.eccentric_offset = config.eccentric_offset;
        motor.max_steer_angle = config.max_steer_angle;
        let mut path_follower =
            PathFollower::new(config.kinematics, config.max_linear, config.max_angular);
        path_follower.set_leg_tuning(config.leg_tuning);
        // The one drive whose saturation keeps the turn rather than the path.
        if config.kinematics == KinematicsModel::Differential {
            path_follower.set_wheel_lever(config.wheelbase / 2.0);
        }
        path_follower.set_pivots(config.corner_radius().is_none());
        let shaper = VelocityShaper::new(DriveMethod::Straight);

        let switches = config
            .steer_check
            .as_ref()
            .map(|spec| spec.switches.clone())
            .unwrap_or_default();
        let drive: Box<dyn WheelDrive> = match config.steer_fault {
            Some(fault) => Box::new(SteerFaultDrive::new(
                config.kinematics,
                config.max_steer_angle,
                Some(fault),
                switches,
            )),
            None => Box::new(
                VirtualDrive::new(config.kinematics, config.max_steer_angle)
                    .with_switches(switches),
            ),
        };
        let drive: Box<dyn WheelDrive> = match config.by_hand {
            Some(hand) => Box::new(HandDrivenDrive::new(drive, motor, hand)),
            None => drive,
        };

        Self {
            robot_id: config.robot_id,
            capabilities: config.capabilities,
            run: RobotRunState::Initializing,
            mode: RobotModeState::default(),
            fault: RobotFaultState::default(),
            odometry,
            path_follower,
            motor,
            shaper,
            payload: PayloadLimits::default(),
            bands: BandCrossing::default(),
            drive,
            steering_readiness: SteeringReadiness::default(),
            safety: SafetyMonitor::new(),
            battery: 1.0,
            current_velocity: VelocityCommand::ZERO,
            measured_velocity: RobotVelocity::ZERO,
            current_task_id: None,
            let_go: Vec::new(),
            cancel_after_turn: None,
            cancel_when_still: None,
            last_sent: None,
            path_task_id: None,
            path_from: (0.0, 0.0),
            hands: Hands::default(),
            early_release: None,
            fleet_cap: (0, None),
            pending_events: Vec::with_capacity(CATALOG.len() + PENDING_EVENTS_HEADROOM),
            reset: ResetPhase::Settled,
            stop_causes: ActiveAlarms::NONE,
            alarm_table: config.alarm_table,
            alarms: ActiveAlarms::NONE,
            pause: SafetyPause::default(),
            battery_from_device: config.battery_from_device,
            fields: config.field_sets.map(FieldSetSelector::new),
            speed_held: SpeedHeld::default(),
            overlay: DriveOverlay::OPEN,
            work_stage: None,
            holds: Holds::default(),
            field_report: (None, 0),
            path_command: None,
            field_stop: FieldStop::default(),
            blocked: Blocked::new(config.blocked_danger_ms),
            brake_released: None,
            brake_release_wanted: false,
            start_warning: StartWarning::new(config.start_warning),
            grade: None,
            steering: Steering {
                spec: config.steer_check,
                ..Steering::default()
            },
        }
    }

    // ── Accessors ───────────────────────────────────────────────────

    #[must_use]
    pub fn robot_id(&self) -> Uuid {
        self.robot_id
    }

    /// Run axis: what the robot is doing.
    #[must_use]
    pub fn run_state(&self) -> RobotRunState {
        self.run
    }

    /// Operating mode, as set by a person; software only reads it.
    #[must_use]
    pub fn mode(&self) -> RobotModeState {
        self.mode
    }

    /// Fault axis.
    #[must_use]
    pub fn fault(&self) -> RobotFaultState {
        self.fault
    }

    /// The task the robot holds, from its start until it completes, fails or is stopped.
    #[must_use]
    pub fn current_task(&self) -> Option<Uuid> {
        self.current_task_id
    }

    /// How far along its path the robot has got: the task the path was started
    /// for, and the index of the waypoint the robot drives to next, from 0 toward
    /// the first to the path's length once it has reached the last. A driven path
    /// keeps its end until the next starts, through the task's end; `None` while
    /// the robot holds no path, a cancelled or stopped one included.
    #[must_use]
    pub fn path_progress(&self) -> Option<(Uuid, usize)> {
        let follower = &self.path_follower;
        let held = follower.leg_index() + follower.remaining() > 0;
        self.path_task_id
            .filter(|_| held)
            .map(|task| (task, follower.leg_index()))
    }

    /// Whether the robot holds its task but stands off the path it was given for it,
    /// moved there by a person: it stands until it is given another path, is put back
    /// on the one it holds, or its task ends. Judged as the operating switch comes
    /// back to automatic, as the robot is found elsewhere than it was driven and as
    /// more of the path is released, not while a person has the robot. See ADR-018.
    #[must_use]
    pub fn awaits_route(&self) -> bool {
        self.hands.off_path && self.current_task_id.is_some()
    }

    /// Whether a pausing alarm holds the robot still, counting its resume hold.
    #[must_use]
    pub fn is_safety_paused(&self) -> bool {
        self.pause.is_paused()
    }

    /// What the robot's indicators show, the most urgent that applies: a full stop,
    /// the start warning, a pause or slow-down, work in progress, or idle. The start
    /// warning ranks above a slow-down, so a robot starting under a slowing alarm still
    /// gives it. Charging is not shown yet.
    #[must_use]
    pub fn indicator_mode(&self) -> probe_device::IndicatorMode {
        use probe_device::IndicatorMode;
        if !self.fault.is_clear() || self.grade.is_some_and(AlarmGrade::is_full_stop) {
            IndicatorMode::Emergency
        } else if self.start_warning.is_warning() {
            IndicatorMode::StartWarning
        } else if self.grade.is_some() || self.pause.is_paused() {
            IndicatorMode::Warning
        } else if self.run.is_active() {
            IndicatorMode::Active
        } else {
            IndicatorMode::Idle
        }
    }

    /// Why the robot refuses a system reset now, `None` when it takes one; `agent` says
    /// an agent starts the drive server again. See [`crate::system_reset::refusal`].
    #[must_use]
    pub fn system_reset_refusal(
        &self,
        agent: bool,
    ) -> Option<crate::system_reset::SystemResetRefusal> {
        crate::system_reset::refusal(
            self.mode,
            self.run,
            self.fault,
            self.alarm_table.blocking(&self.alarms),
            self.current_velocity.is_stopped(),
            agent,
        )
    }

    /// Returns whether the state axes let the robot start a path: automatic, no fault,
    /// idle ([`admission::axes`]). Every path start checks this, the next leg of work
    /// already taken included; a new task is judged by [`Self::admit_work`], which reads
    /// the raised alarms too.
    ///
    /// An allow condition, not a deny-list, so a value added to a `#[non_exhaustive]` axis
    /// falls on the safe side. Checking the run state alone would let a robot being driven
    /// by joystick report itself available.
    #[must_use]
    pub fn can_dispatch(&self) -> bool {
        admission::axes(self.run, self.mode, self.fault).is_ok()
    }

    /// Whether the robot takes a new task now: the state axes, then no raised alarm that
    /// refuses work (ADR-079 Amendment 8).
    ///
    /// # Errors
    /// Why it does not, as [`admission::admit_work`] says.
    pub fn admit_work(&self) -> Result<(), admission::Refusal> {
        admission::admit_work(
            self.run,
            self.mode,
            self.fault,
            &self.alarms,
            &self.alarm_table,
        )
    }

    #[must_use]
    pub fn x(&self) -> f64 {
        self.odometry.x()
    }

    #[must_use]
    pub fn y(&self) -> f64 {
        self.odometry.y()
    }

    #[must_use]
    pub fn theta(&self) -> f64 {
        self.odometry.theta()
    }

    /// Moves the pose by what the wheels drifted, as the localization measured it.
    /// The robot drives on from there.
    pub fn correct_pose(&mut self, pose: Pose) {
        self.odometry.reset_position(pose.x, pose.y, pose.theta);
    }

    /// Puts the robot at `pose`, where it did not drive by itself: carried there, or
    /// its pose lost and found again. The path it holds is judged from there as after
    /// a person moved it on manual, and it warns before it next sets off. Not `found`,
    /// the pose is a person's word for where to look, or where it is as it is still
    /// carried: the robot then stands, its path unjudged, until it is put where it was
    /// found. See ADR-011 and ADR-018.
    pub fn relocate(&mut self, pose: Pose, found: bool) {
        self.odometry.reset_position(pose.x, pose.y, pose.theta);
        self.hands.carried = true;
        self.hands.unplaced = !found;
        self.start_warning.warn_next();
    }

    #[must_use]
    pub fn battery(&self) -> f64 {
        self.battery
    }

    /// Synthesises a [`BatteryStatus`] for the safety monitor from the runtime's scalar
    /// `battery` field, until a real BMS snapshot is wired into the runtime.
    ///
    /// The synthesised status keeps `BatteryStatus::UNKNOWN`'s permissive defaults for
    /// every field except `SoC`, so the only signal the safety monitor acts on is the
    /// battery level.
    fn battery_status(&self) -> BatteryStatus {
        if self.battery_from_device {
            // The safety thread grades the device's frames; this runtime adds nothing.
            return BatteryStatus::UNKNOWN;
        }
        // Cast is safe: `self.battery` is a normalized level in
        // `[0, 1]` and `f32` carries it without meaningful loss; NaN /
        // Inf propagate unchanged and trigger the SoC fail-safe path.
        #[allow(clippy::cast_possible_truncation)]
        let preferred_soc = self.battery as f32;
        BatteryStatus {
            preferred_soc,
            ..BatteryStatus::UNKNOWN
        }
    }

    /// The raised alarms as of the last tick.
    #[must_use]
    pub fn active_alarms(&self) -> &ActiveAlarms {
        &self.alarms
    }

    /// Passes in the field set the safety scanner last confirmed and its breached warning
    /// fields (bit `i` for field `i + 1`), for the next tick.
    pub fn set_field_report(&mut self, confirmed: Option<u8>, warnings: u16) {
        self.field_report = (confirmed, warnings);
    }

    /// Passes in whether the brake is released, `None` for a robot without a brake
    /// device, for the next tick. Until it reports released the robot does not drive:
    /// it never drives against a held brake.
    pub fn set_brake_report(&mut self, released: Option<bool>) {
        self.brake_released = released;
    }

    /// Whether the robot needs the brake released: while it drives its path, or still
    /// decelerates on it. Standing it wants the brake held, and the brake's device
    /// thread holds it whenever safety demands, whatever this says. See ADR-079.
    #[must_use]
    pub fn wants_brake_released(&self) -> bool {
        self.brake_release_wanted
    }

    /// The field set to ask the safety scanner for; `None` without field sets or before
    /// the first tick.
    #[must_use]
    pub fn requested_field_set(&self) -> Option<u8> {
        self.fields.as_ref().and_then(FieldSetSelector::requested)
    }

    /// The motion the field set is picked for from the follower's command `cmd`: held
    /// to what the points ahead let the robot drive this tick.
    ///
    /// Not the command itself: on a tick the braking curve leaves free the command asks
    /// for the leg's own speed, so on the way down to a stop it asks for cruising speed
    /// every other tick, and a set picked by it is a longer one then, drawn past where
    /// the robot comes to stand. Where a point lets it drive at no speed the command
    /// is left as it is: it then asks for none either, and a turn on the spot it asks
    /// for keeps its turning set rather than the standing one.
    fn fields_command(&self, cmd: &VelocityCommand) -> VelocityCommand {
        let top = self.path_follower.braking_top();
        if top > 0.0 {
            cap_ground_speed(cmd, top)
        } else {
            *cmd
        }
    }

    /// The follower's command `cmd` held to the safety grade's `limit`, which holds the
    /// speed the robot cruises at and not the steps it slows down by, and whether the
    /// limit slows the robot.
    ///
    /// Where a point ahead holds the command to a planned step below what the leg, its
    /// bends and the robot's top speed allow ([`PathFollower::planned_ceiling`]), the
    /// limit is taken at that speed and the command passes under it as it is: the step
    /// lands on a braking curve laid by distance, and scaled down by the grade's factor
    /// it asks for a harder slowdown than planned on the held ticks and none on the
    /// others. Elsewhere, a turn on the spot among them, the limit applies to the
    /// command itself.
    ///
    /// Whether it slows the robot is judged at the cruise as well: judged at the step,
    /// it would read as slowing on the ticks the braking curve leaves free and not on
    /// the held ones.
    fn safe_command(
        &self,
        cmd: &VelocityCommand,
        limit: &SafetySpeedLimit,
    ) -> (VelocityCommand, bool) {
        let speed = cmd.ground_speed();
        let cruise = self.path_follower.planned_ceiling();
        let braking = self.path_follower.planned_step().is_some();
        if !(braking && speed > 0.0 && cruise.is_finite() && cruise > speed) {
            let safe = limit.apply(cmd);
            return (safe, safe.ground_speed() < speed);
        }
        let cruising = cmd.scaled(cruise / speed);
        let held = limit.apply(&cruising);
        let axis = |step: f64, top: f64| step.signum() * step.abs().min(top.abs());
        let safe = VelocityCommand {
            linear: axis(cmd.linear, held.linear),
            lateral: axis(cmd.lateral, held.lateral),
            angular: axis(cmd.angular, held.angular),
        };
        (safe, held.ground_speed() < cruising.ground_speed())
    }

    /// Advances the field-set selection toward the motion a protective field stopped
    /// the robot in, while that stop holds it on its path; returns whether it did.
    /// See ADR-079 Am.14.
    fn step_resume_fields(&mut self, envelope: MotionEnvelope, delta_ms: u64) -> bool {
        let Some(resume) = self.path_command.filter(|_| self.field_stop.holds) else {
            return false;
        };
        let resume = self.fields_command(&resume);
        self.step_fields(&resume, envelope, delta_ms);
        true
    }

    /// Advances the field-set selection toward `target` and returns the ground speed
    /// the confirmed set allows while the robot slows as `envelope` lets it, m/s
    /// (unbounded without field sets).
    fn step_fields(
        &mut self,
        target: &VelocityCommand,
        envelope: MotionEnvelope,
        delta_ms: u64,
    ) -> f64 {
        let speed = self.current_velocity.ground_speed();
        let (confirmed, warnings) = self.field_report;
        let stage = self.field_stage();
        let slowing = self.shaper.slowing_rate(envelope);
        // Each cause that holds the slowing down where it is, below the profile's: the
        // pack's regen limit, a payload's normal deceleration, or both where they tie,
        // so a tie still names a cause.
        let held = slowing < self.shaper.slowing_rate(MotionEnvelope::UNRESTRICTED);
        let regen_binds = held && envelope.max_regen_accel <= slowing;
        let payload_binds = held && envelope.max_decel <= slowing;
        let moving = target.ground_speed() > 0.0;
        let still = !moving && self.stands();
        self.overlay = DriveOverlay {
            regen_mps2: envelope.max_regen_accel,
            ..DriveOverlay::OPEN
        };
        let Some(fields) = self.fields.as_mut() else {
            self.speed_held = SpeedHeld::default();
            self.shaper.set_ceiling(f64::INFINITY);
            return f64::INFINITY;
        };
        let jerk = self.shaper.slowing_jerk(envelope);
        fields.set_slowing(crate::field_sizing::Rates {
            decel: slowing,
            jerk,
            accel: self.shaper.speeding_rate(envelope),
        });
        // Under a jerk a robot speeding up gains `a²/(2J)` more while its acceleration
        // dies away; counted from a tick on, as the acceleration may still build up that
        // long before the lower limit reaches the shaper.
        let rising = self.shaper.speeding_up();
        let gain = if jerk.is_finite() && jerk > 0.0 && rising > 0.0 {
            #[allow(clippy::cast_precision_loss, reason = "a tick is milliseconds")]
            let dt = delta_ms as f64 / 1000.0;
            let peak = jerk
                .mul_add(dt, rising)
                .min(self.shaper.speeding_rate(envelope).max(rising));
            rising.mul_add(dt, peak * peak / (2.0 * jerk))
        } else {
            0.0
        };
        fields.set_still_gaining(gain);
        let allowed = fields.step(target, stage, speed, confirmed, warnings, delta_ms);
        // The confirmed set's top is the one speed the robot must never pass, whatever
        // its target does: the shaper lets its acceleration die away short of it.
        self.shaper
            .set_ceiling(fields.confirmed_top().unwrap_or(f64::INFINITY));
        let creeping = moving && fields.held_to_creep();
        self.speed_held = SpeedHeld {
            regen: creeping && regen_binds,
            payload: creeping && payload_binds,
        };
        // The shaper scales the capped target by the pack's derate, so the robot drives
        // that much below what the set allows; the report says what it drives. A robot
        // standing with nowhere to go drives at no speed the set holds it to: reported,
        // the standing set's top would hide the battery's from the fleet planning its
        // next trip.
        if allowed.is_finite() && !still {
            self.overlay.field_speed_mps =
                allowed * sanitize_velocity_factor(envelope.velocity_factor);
        }
        allowed
    }

    /// Sets the stage of work at equipment the handshake is in, for choosing the
    /// safety field set; `None` once the work is over.
    ///
    /// The stage is cleared whenever a path ends, is cancelled or stopped, so one
    /// left behind cannot outlive the work. Undocking covers the path's first leg
    /// alone, the link out of the dock: a path that goes on past the entry node
    /// drives on without it.
    pub fn set_work_stage(&mut self, stage: Option<WorkStage>) {
        self.work_stage = stage;
    }

    /// Gives the start warning before the robot next drives off in automatic,
    /// however briefly it stood: a drive off the network back onto a node, where a
    /// person who just stepped away from a robot standing still does not expect it
    /// to move. The model's warning time still holds; one of zero warns of nothing.
    /// See ADR-107 and [`StartWarning::warn_next`].
    pub fn warn_next_start(&mut self) {
        self.start_warning.warn_next();
    }

    /// Takes the motion kernel's limits for what the robot carries now, with their
    /// ceiling: those that narrow apply at once, those that widen once the robot
    /// stands. See ADR-099.
    ///
    /// Allocates and frees, so that the ticks that drive by them do not.
    pub fn set_drive_limits(&mut self, limits: CarriedLimits) {
        let standing = self.stands();
        self.payload.set(limits, standing);
        self.path_follower.reserve_bands(self.payload.most_bands());
    }

    /// The payload limits the robot drives by now, each axis with its source;
    /// `None` before any were set.
    #[must_use]
    pub fn drive_limits(&self) -> Option<&DriveLimits> {
        self.payload.applied()
    }

    /// The report of [`Self::drive_limits`] the robot sends its fleet, and a count
    /// that changes each time they do. Handing the report on allocates nothing.
    #[must_use]
    pub fn drive_report(&self) -> (Option<&std::sync::Arc<DriveLimitsReport>>, u64) {
        (self.payload.report(), self.payload.generation())
    }

    /// The top speed `safety` and the pack's derate in `envelope` leave the robot below
    /// what its profile and payload allow, m/s; infinite where they hold it no lower.
    ///
    /// The product the robot drives by: the command scaled and capped by the alarms'
    /// speed limit, then by the derate in the shaper. A low pack slows the robot both
    /// ways, through its derate and through the alarm grade its charge raises; given
    /// only the battery's alarms' limit, this is the speed reported as the battery's.
    fn lowered_top(&self, safety: &SafetySpeedLimit, envelope: MotionEnvelope) -> f64 {
        let top = self
            .shaper
            .profile()
            .max_linear_speed
            .min(envelope.max_speed);
        let derate = sanitize_velocity_factor(envelope.velocity_factor);
        let lowered = safety.apply(&VelocityCommand::new(top, 0.0)).linear * derate;
        if lowered < top {
            lowered
        } else {
            f64::INFINITY
        }
    }

    /// Sets the top speeds this tick's report carries: the one the battery's own
    /// alarms and the pack's derate leave the robot, and the one every raised
    /// alarm (`active`, whose limit is `safety`) and the derate leave it, and the
    /// fleet's flow cap. Standing too: a fleet plans the trip it sends the robot
    /// on before it sets off.
    fn report_tops(
        &mut self,
        active: &ActiveAlarms,
        safety: &SafetySpeedLimit,
        envelope: MotionEnvelope,
    ) {
        let battery = self.safety_speed_limit(&active.within(&BATTERY_ALARMS));
        self.overlay.battery_speed_mps = self.lowered_top(&battery, envelope);
        self.overlay.alarm_speed_mps = self.lowered_top(safety, envelope);
        self.overlay.fleet_speed_mps = self.fleet_speed_cap();
    }

    /// What the last tick drove by beside the payload limits: the battery's
    /// regeneration limit, the speed the field sets allowed and the top speed the
    /// battery and the raised alarms left the robot.
    #[must_use]
    pub const fn drive_overlay(&self) -> DriveOverlay {
        self.overlay
    }

    /// What this robot can do at all, as the motion kernel's hardware axes. See
    /// [`hardware_limits`].
    #[must_use]
    pub fn hardware_limits(&self) -> Axes<Option<f64>> {
        hardware_limits(
            self.motor.max_linear,
            self.shaper.profile(),
            self.path_follower.leg_tuning(),
        )
    }

    /// Whether the robot stands: nothing commanded and its wheels still.
    fn stands(&self) -> bool {
        self.current_velocity.is_stopped() && self.measured_velocity.speed() < 1e-6
    }

    /// Sets how far the robot may stray from its legs, as the fleet sets it from the
    /// robot's model; it applies from the leg driven on. See ADR-088.
    pub fn set_leg_deviation(&mut self, deviation: Option<LegDeviation>) {
        self.path_follower.set_leg_deviation(deviation);
    }

    /// Drives legs with an attitude rule by `tuning` from now on. How far it may stray
    /// from them stays as [`set_leg_deviation`](Self::set_leg_deviation) set it.
    pub fn set_leg_tuning(&mut self, tuning: LegTuning) {
        let deviation = self.path_follower.leg_deviation();
        self.path_follower.set_leg_tuning(LegTuning {
            deviation,
            ..tuning
        });
    }

    /// Grades the alarms by `table` from the next tick on. A stop latched already stays
    /// latched.
    pub fn set_alarm_table(&mut self, table: AlarmTable) {
        self.alarm_table = table;
    }

    /// Warns of the starts from now on by `config`; a warning under way ends as it
    /// began.
    pub fn set_start_warning(&mut self, config: StartWarningConfig) {
        self.start_warning.set_config(config);
    }

    /// Sets how long the robot is blocked by its software protective field before that
    /// alarm rises to a danger, ms, from the next tick on.
    pub fn set_blocked_danger_ms(&mut self, ms: u32) {
        self.blocked.set_danger_ms(ms);
    }

    /// How far the robot may stray from its legs; `None` until the fleet sets it.
    #[must_use]
    pub fn leg_deviation(&self) -> Option<LegDeviation> {
        self.path_follower.leg_deviation()
    }

    /// The fleet holds the robot still for traffic, or lets it go on. A held robot
    /// stands on its path the usual way and keeps its task, as when a person turns
    /// the operating switch off automatic; one given a path while held takes it
    /// and waits.
    pub fn set_held(&mut self, held: bool) {
        self.holds.fleet = held;
    }

    /// Holds the robot still on its path while it is known to be elsewhere than its pose
    /// has it, whatever its model grades the alarm of it: driving, it would never take the
    /// place it was found at. See ADR-011.
    pub fn set_misplaced(&mut self, misplaced: bool) {
        self.holds.place = misplaced;
    }

    /// Whether the fleet holds the robot still.
    #[must_use]
    pub fn is_held(&self) -> bool {
        self.holds.fleet
    }

    /// The robot's work at equipment holds it still on its path, or lets it go on,
    /// as [`set_held`](Self::set_held) does for the fleet. The two are kept apart
    /// so neither lets go of the other's hold. Like the stage of work, it goes
    /// whenever a path ends, is cancelled or stopped.
    pub fn set_work_held(&mut self, held: bool) {
        self.holds.work = held;
    }

    /// Whether the robot's work at equipment holds it still.
    #[must_use]
    pub fn is_work_held(&self) -> bool {
        self.holds.work
    }

    /// The stage that picks the field set now. A docking stage counts only while
    /// the robot drives a precise leg, a docking or undocking one, and the transfer
    /// stage only while it is not driving: a field shaped around equipment never
    /// guards a robot on an ordinary path.
    fn field_stage(&self) -> Option<WorkStage> {
        let navigating = self.run == RobotRunState::Navigating;
        self.work_stage.filter(|stage| match stage {
            WorkStage::Docking | WorkStage::Undocking => {
                navigating
                    && self
                        .path_follower
                        .current_waypoint()
                        .is_some_and(|wp| wp.leg.precise)
            }
            WorkStage::Transfer => !navigating,
        })
    }

    #[must_use]
    pub fn current_velocity(&self) -> &VelocityCommand {
        &self.current_velocity
    }

    /// How fast the robot moved over the last tick as its odometry measured it, in
    /// its own frame: not the velocity commanded, which a stop, the steering servo,
    /// saturation or the drives themselves may not have let the wheels reach.
    #[must_use]
    pub const fn measured_velocity(&self) -> RobotVelocity {
        self.measured_velocity
    }

    /// Replaces the wheel drives the runtime commands and reads back; a new
    /// runtime drives a [`VirtualDrive`].
    pub fn set_drive(&mut self, drive: Box<dyn WheelDrive>) {
        self.drive = drive;
    }

    /// Sets how the model checks its steering; `None` for a model that does not.
    pub fn set_steer_check(&mut self, spec: Option<SteerCheckSpec>) {
        self.steering.spec = spec;
    }

    /// Asks for a check of the steering, standing still: each steering wheel turned
    /// a set angle either way and back straight, its drive held at zero speed, what
    /// its feedback and switches read compared with what was asked. It begins once
    /// the start warning has been given, as any start after a standstill does, and
    /// runs while the robot stays idle in automatic with nothing stopping or pausing
    /// it; otherwise it ends finding nothing. A robot that cannot run one, standing
    /// or not, without a check in its model or with no steering wheel, finds nothing
    /// at once. A check under way is interrupted by the new one. See ADR-090.
    pub fn check_steering(&mut self) {
        self.interrupt_steer_check();
        let report = &mut self.steering.report;
        report.round = report.round.wrapping_add(1);
        report.outcome = None;
        report.elapsed_ms = 0;
        report.limit_ms = self.steering.spec.as_ref().map_or(0, |spec| {
            self.start_warning
                .warning_ms()
                .saturating_add(spec.limit_ms())
        });
        let can = self.steering.spec.is_some()
            && steering_wheels(self.motor.model()) > 0
            && self.steer_check_may_run(false)
            && self.stands();
        if can {
            self.steering.asked = Some(SteerRun::Warning);
        } else {
            self.end_steer_check(SteerOutcome::Unconfirmed(SteerUnconfirmed::Interrupted));
        }
    }

    /// Where the steering checks stand: the latest one's round and what it found.
    #[must_use]
    pub const fn steer_check(&self) -> SteerCheckReport {
        self.steering.report
    }

    #[must_use]
    pub fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    // ── Commands ────────────────────────────────────────────────────

    /// Initializes the runtime (`Initializing` to `Idle`).
    ///
    /// # Errors
    ///
    /// Returns an error if not in `Initializing` state.
    pub fn initialize(&mut self) -> Result<(), RobotError> {
        self.transition(RobotRunState::Idle)?;
        self.let_go(RobotFaultState::None);
        Ok(())
    }

    /// Whether joystick input counts: only while the operating switch is on manual. The
    /// joystick never changes the mode.
    #[must_use]
    pub fn accepts_manual_input(&self) -> bool {
        self.mode == RobotModeState::Manual
    }

    /// Records an observed operating mode. Software does not choose it: this records a fact
    /// made by a person's hand on the operating switch, read by its device or set by the
    /// software switch of a robot without one.
    ///
    /// Back on automatic from people's hands, the robot warns before it next sets off,
    /// however briefly it stood: whoever turned the switch stands beside it.
    ///
    /// Never refuses. Refusing would mean software overriding a key a person turned.
    pub fn set_mode(&mut self, mode: RobotModeState) {
        if self.mode == mode {
            return;
        }
        let from = self.mode;
        self.mode = mode;
        self.hands.taken_over |= mode.is_taken_over();
        if mode.is_automatic() && std::mem::take(&mut self.hands.taken_over) {
            self.start_warning.warn_next();
        }
        self.pending_events
            .push(RuntimeEvent::ModeChanged { from, to: mode });
    }

    /// Starts a navigation task with pre-computed waypoints.
    ///
    /// # Errors
    ///
    /// [`RobotError::NotDispatchable`] if [`Self::can_dispatch`] is false,
    /// [`RobotError::NoWaypoints`] if `waypoints` is empty, and
    /// [`RobotError::PathNotDrivable`] for a leg this robot cannot drive from where
    /// it stands.
    pub fn start_navigation(
        &mut self,
        task: &TaskSpec,
        waypoints: Vec<Waypoint>,
    ) -> Result<(), RobotError> {
        self.start_path(task.task_id, waypoints).0
    }

    /// [`start_navigation`](Self::start_navigation) for a real-time caller: nothing is
    /// freed here. The buffer this runtime does not keep comes back — the previous path
    /// on success, `waypoints` itself on refusal — for the caller to free off the
    /// real-time path.
    ///
    /// The path is driven only as far as a release that came for `task_id` ahead
    /// of it lets the robot ([`Self::release_path`]), else whole.
    pub fn start_path(
        &mut self,
        task_id: Uuid,
        waypoints: Vec<Waypoint>,
    ) -> (Result<(), RobotError>, Vec<Waypoint>) {
        self.last_sent = Some(task_id);
        // A path that comes while a cancel waits on a turn takes over from it, as it
        // would from the robot the cancel stood: the cancelled task ends first, once
        // the path is known to be taken. The turn moves the robot nowhere, and the
        // new path's first leg turns it from where it faces. A cancel that slows a
        // driving robot is not taken over: ending the task there would throw the
        // robot to a stand, so the path is refused until it stands.
        let takes_over = self.cancel_after_turn.is_some()
            && admission::axes(RobotRunState::Idle, self.mode, self.fault).is_ok();
        let released = self
            .early_release
            .take()
            .filter(|&(task, _)| task == task_id)
            .map(|(_, count)| count);
        let refused = if !takes_over && !self.can_dispatch() {
            Some(RobotError::NotDispatchable {
                mode: self.mode,
                fault: self.fault,
                run: self.run,
            })
        } else if waypoints.is_empty() {
            Some(RobotError::NoWaypoints)
        } else {
            self.path_follower
                .check(
                    &waypoints,
                    self.odometry.x(),
                    self.odometry.y(),
                    self.odometry.theta(),
                )
                .err()
                .map(RobotError::PathNotDrivable)
        };
        if let Some(refused) = refused {
            self.pending_events
                .push(RuntimeEvent::NavigationRefused { task_id });
            return (Err(refused), waypoints);
        }
        if takes_over {
            self.drop_task();
        }
        // Reset shaper to avoid stale velocity/accel from a prior navigation.
        self.shaper.stop();
        // The motion a field stop resumes belongs to the path it was driven on.
        self.path_command = None;
        self.hands = Hands {
            taken_over: self.hands.taken_over,
            unplaced: self.hands.unplaced,
            ..Hands::default()
        };
        self.path_from = (self.odometry.x(), self.odometry.y());
        let mut previous = self.path_follower.replace_waypoints(waypoints);
        if previous.capacity() == 0 {
            previous = self.take_let_go();
        }
        self.path_follower.set_released(released);
        self.current_task_id = Some(task_id);
        self.path_task_id = Some(task_id);
        (self.transition(RobotRunState::Navigating), previous)
    }

    /// Lets the robot drive the first `count` waypoints of task `task_id`'s path,
    /// standing on the last until more are released: of the path it drives, or of
    /// the next path when that is `task_id`'s, which then starts with it. A path's
    /// release only grows. A release may reach the robot ahead of its path, so it
    /// is held for that path rather than dropped: dropped, the robot would stand at
    /// the end of a smaller one that was sent earlier. See ADR-103.
    pub fn release_path(&mut self, task_id: Uuid, count: usize) {
        if self.path_task_id == Some(task_id) {
            self.path_follower.release_to(count);
            // Moved ahead along its path, the robot may stand on what is released now.
            self.hands.away |= self.hands.off_path;
            return;
        }
        self.early_release = Some(match self.early_release {
            Some((task, held)) if task == task_id => (task, held.max(count)),
            _ => (task_id, count),
        });
    }

    /// Holds the robot's speed along its path to at most `cap_mmps` (mm/s) for
    /// the fleet task it took as its `take`-th, or lifts the cap where it is
    /// `None`. The fleet lifts it, or the task's end does
    /// ([`Self::end_fleet_speed_cap`]): the robot never lets a cap go on its own,
    /// on a lost link or an old cap, since a cap only slows it. A cap for an
    /// earlier take than the one held is dropped.
    ///
    /// A cap below the profile's least speed, which the robot cannot hold
    /// steadily, reads as 0: the robot slows to a stand on its path, keeping its
    /// task and run state. The cap joins the robot's own limits by the minimum,
    /// and the shaper eases the robot onto it within its jerk limits. Apart from
    /// a pause: each holds whatever the other does. See ADR-103.
    pub fn set_fleet_speed_cap(&mut self, take: u64, cap_mmps: Option<u32>) {
        if take < self.fleet_cap.0 {
            return;
        }
        let floor = self.shaper.profile().min_linear_speed;
        let cap = cap_mmps.map(|mmps| {
            let mps = f64::from(mmps) / 1000.0;
            if mps >= floor && mps > 0.0 { mps } else { 0.0 }
        });
        self.fleet_cap = (take, cap);
    }

    /// Lifts the flow cap as the robot's `take`-th fleet task ends, and refuses a
    /// cap of that take arriving after. A cap of a later take already held is
    /// kept: the end of a task can reach the runtime after the next task's cap
    /// when the task was left before its route worker ended, as on an emergency
    /// stop.
    pub fn end_fleet_speed_cap(&mut self, take: u64) {
        if self.fleet_cap.0 > take {
            return;
        }
        self.fleet_cap = (take.saturating_add(1), None);
    }

    /// The fleet's flow cap the robot drives by, m/s; infinite without one.
    fn fleet_speed_cap(&self) -> f64 {
        self.fleet_cap.1.unwrap_or(f64::INFINITY)
    }

    /// Trigger emergency stop from any state.
    pub fn emergency_stop(&mut self) {
        self.stop_and_latch(RobotFaultState::EmergencyStop);
    }

    /// Stops the robot for the full-stop alarms raised in `alarms`: an emergency
    /// stop when any of them is an Emergency, a fault when only Critical ones stand.
    /// A stop already latched is never lowered.
    pub fn full_stop(&mut self, alarms: &ActiveAlarms) {
        let Some(due) = self.full_stop_due(alarms) else {
            return;
        };
        self.latch_critical(alarms);
        self.note_stop_causes(alarms);
        if self.stop_rises_to(due) {
            self.stop_and_latch(due);
        }
    }

    fn note_stop_causes(&mut self, alarms: &ActiveAlarms) {
        for code in alarms.iter() {
            let own = [codes::ESTOP_REQUESTED, codes::STOP_LATCHED].contains(&code);
            if !own && self.alarm_table.grade(code).is_full_stop() {
                self.stop_causes.raise(code);
            }
        }
    }

    /// What keeps the robot stopped beside a stop software asked for, the worst to
    /// walk up to first; `None` when nothing does. A cause that is gone counts until a
    /// reset: whoever pressed the button on the robot lets it go there. See ADR-088.
    #[must_use]
    pub fn stopped_by(&self) -> Option<StopCause> {
        if self.fault.is_clear() {
            return None;
        }
        if self.stop_causes.contains(codes::INTERLOCK_ESTOP_INPUT) {
            Some(StopCause::EstopInput)
        } else if self.stop_causes.contains(codes::SAFETY_FIELD_HW_PROTECTIVE) {
            Some(StopCause::HwProtective)
        } else if !self.stop_causes.is_empty() || self.fault == RobotFaultState::Fault {
            Some(StopCause::Fault)
        } else {
            None
        }
    }

    /// Latches the fault a Critical alarm in `active` calls for, also under an
    /// emergency stop that hides it on the fault axis: a reset of that stop must not
    /// let the fault go with it.
    fn latch_critical(&mut self, active: &ActiveAlarms) {
        if self.alarm_table.worst(active) == Some(AlarmGrade::Critical) {
            self.latch(RobotFaultState::Fault);
        }
    }

    /// Ends all motion and work and latches `fault` until a person's reset.
    fn stop_and_latch(&mut self, fault: RobotFaultState) {
        self.latch(fault);
        self.let_go(fault);
        // A stop is not a run state. The fault axis carries it and the run axis drops
        // to idle; neither fact hides the other.
        self.set_fault(fault);
        if self.run.is_active() {
            let _ = self.transition(RobotRunState::Idle);
        }
    }

    /// Stands the robot at once and lets its path and task go for `stop`, naming the
    /// task once: cancelled when a cancel waited on it, as a cancel the robot was
    /// finishing a turn or slowing down for ends with the stop, else dropped.
    fn let_go(&mut self, stop: RobotFaultState) {
        self.halt();
        self.let_path_go();
        self.work_stage = None;
        self.holds.work = false;
        let cancelled = self.take_waiting_cancel();
        let held = self.current_task_id.take();
        let ended = match (cancelled, held) {
            (Some(task_id), _) => RuntimeEvent::NavigationCancelled { task_id },
            (None, Some(task_id)) => RuntimeEvent::NavigationDropped { task_id, stop },
            (None, None) => return,
        };
        self.pending_events.push(ended);
    }

    /// Raises the alarm that keeps `fault` standing once its cause goes away:
    /// `STOP_LATCHED` for an emergency stop, `CRITICAL_FAULT` for a fault. The robot
    /// reports it, so a latched fault is never one with no alarm to explain it.
    fn latch(&mut self, fault: RobotFaultState) {
        match fault {
            RobotFaultState::EmergencyStop => self.safety.activate_estop(),
            RobotFaultState::Fault => self.safety.report_critical_fault(),
            RobotFaultState::None => {}
        }
    }

    /// The stop the full-stop alarms in `active` call for. Critical is the worse
    /// grade, but while any Emergency alarm stands the robot is emergency-stopped:
    /// that is what people must know first, and a person's reset can clear it,
    /// while a Critical cause usually needs a part replaced. See ADR-079.
    fn full_stop_due(&self, active: &ActiveAlarms) -> Option<RobotFaultState> {
        if active
            .iter()
            .any(|code| self.alarm_table.grade(code) == AlarmGrade::Emergency)
        {
            Some(RobotFaultState::EmergencyStop)
        } else if self.alarm_table.worst(active) == Some(AlarmGrade::Critical) {
            Some(RobotFaultState::Fault)
        } else {
            None
        }
    }

    /// Whether latching `due` raises the fault axis: a fault over none, an
    /// emergency stop over anything else.
    fn stop_rises_to(&self, due: RobotFaultState) -> bool {
        match due {
            RobotFaultState::EmergencyStop => self.fault != RobotFaultState::EmergencyStop,
            RobotFaultState::Fault => self.fault.is_clear(),
            RobotFaultState::None => false,
        }
    }

    /// Takes a person's alarm reset. It is always taken; what it lowers is decided by
    /// the first safety cycle sampled after it ([`Self::settle_reset`]), by when every
    /// alarm whose cause stands has been raised again. Nothing changes before then, so
    /// no one outside sees a latch drop and rise again, and nothing the reset lowers
    /// opens before then: work in between is judged on the latches as they stood, as it
    /// would be with no reset. See ADR-079.
    pub fn request_reset(&mut self) {
        self.reset = ResetPhase::Requested;
    }

    /// Lowers what a requested reset may lower, under `safety`: the alarms of the first
    /// safety cycle sampled after the reset. An alarm whose cause stands keeps its
    /// latch. The process's memory of a Critical fault is not cleared, so a Critical
    /// cause keeps the fault and only a restart clears it.
    pub fn settle_reset(&mut self, safety: &ActiveAlarms) {
        if std::mem::replace(&mut self.reset, ResetPhase::Settled) == ResetPhase::Settled {
            return;
        }
        let estop = self.safety.is_estop_active() || self.fault == RobotFaultState::EmergencyStop;
        self.safety.clear_estop();
        let mut residual = *safety;
        residual.set(codes::ESTOP_REQUESTED, false);
        residual.set(codes::STOP_LATCHED, false);
        self.safety.check_alarms(
            &self.battery_status(),
            &ContactorBankStatus::UNKNOWN,
            false,
            &mut residual,
        );
        self.stop_causes = ActiveAlarms::NONE;
        self.note_stop_causes(&residual);
        match self.full_stop_due(&residual) {
            Some(RobotFaultState::EmergencyStop) => {
                if estop {
                    self.latch(RobotFaultState::EmergencyStop);
                }
            }
            // The fault rides through: the reset lowers the axis to it.
            Some(_) => self.stop_and_latch(RobotFaultState::Fault),
            // Clearing touches only the fault axis; the run axis is already `Idle`.
            None => self.set_fault(RobotFaultState::None),
        }
    }

    /// Cancels the current task: the robot stands, back to Idle, and
    /// [`RuntimeEvent::NavigationCancelled`] names the task. On no task, it names
    /// the one last sent to start, so a cancel is always answered.
    ///
    /// A robot turning on the spot finishes the turn first and only then stands, a
    /// turn a safety pause held up included: stopped mid-turn it faces along no
    /// link, where it can set off nowhere without turning again. A cancel while it
    /// drives a link starts slowing it at once, at its drive profile's deceleration
    /// as a hold does, and the task ends once it stands: a cancel is no stop, and
    /// thrown to a stand the robot would throw its load. A full stop is never put
    /// off. A robot kept from turning on, held or off its path, waits for no turn: what
    /// keeps it may last until the cancel is answered. See ADR-106.
    pub fn cancel_task(&mut self) {
        if self.run == RobotRunState::Navigating
            && let Some(task_id) = self.current_task_id
        {
            if self.turning_on_spot() && !self.slows_to_stand() {
                self.cancel_after_turn = Some(task_id);
                return;
            }
            if !self.current_velocity.is_stopped() {
                self.cancel_when_still = Some(task_id);
                return;
            }
        }
        self.drop_task();
    }

    /// Clears the path, its buffer kept for [`take_let_go`](Self::take_let_go): the
    /// curves of its legs may be nobody else's, and a real-time loop frees nothing.
    /// There is never a second one to keep: only [`start_path`](Self::start_path) brings
    /// another path, and it hands this one back.
    fn let_path_go(&mut self) {
        let path = self.path_follower.replace_waypoints(Vec::new());
        if path.capacity() > 0 {
            self.let_go = path;
        }
    }

    /// The buffer of the path let go since the last call, for the caller to free where it
    /// may; empty, owning no memory, when none was.
    pub fn take_let_go(&mut self) -> Vec<Waypoint> {
        std::mem::take(&mut self.let_go)
    }

    /// The task a cancel waits on a turn or on the robot slowing for, taken.
    fn take_waiting_cancel(&mut self) -> Option<Uuid> {
        let turn = self.cancel_after_turn.take();
        let still = self.cancel_when_still.take();
        turn.or(still)
    }

    /// Whether the follower's last command turned the robot on the spot, moving it
    /// nowhere. A pause that stopped the turn leaves that command standing.
    fn turning_on_spot(&self) -> bool {
        self.path_command
            .is_some_and(|c| c.linear == 0.0 && c.lateral == 0.0 && c.angular != 0.0)
    }

    /// Ends the current task where the robot stands, back to Idle, and names it
    /// cancelled.
    fn drop_task(&mut self) {
        self.cancel_after_turn = None;
        self.cancel_when_still = None;
        self.let_path_go();
        self.path_command = None;
        self.work_stage = None;
        self.holds.work = false;
        self.current_velocity = VelocityCommand::ZERO;
        self.shaper.stop();
        if let Some(task_id) = self.current_task_id.take().or(self.last_sent) {
            self.pending_events
                .push(RuntimeEvent::NavigationCancelled { task_id });
        }
        if self.run.is_active() {
            let _ = self.transition(RobotRunState::Idle);
        }
    }

    // ── Tick ────────────────────────────────────────────────────────

    /// Advances the runtime by `delta_ms` milliseconds.
    ///
    /// Returns events produced during this tick.
    ///
    /// Equivalent to [`tick_with_envelope`](Self::tick_with_envelope) with
    /// [`MotionEnvelope::UNRESTRICTED`]. Hosts wired to the safety thread's
    /// `probe_runtime::thread::SharedHealth` should prefer `tick_with_envelope` so that the
    /// power-envelope derate reaches the motion shaper.
    pub fn tick(&mut self, delta_ms: u64) -> Vec<RuntimeEvent> {
        self.tick_with_envelope(delta_ms, MotionEnvelope::UNRESTRICTED)
    }

    /// Advance the runtime by `delta_ms` milliseconds under the supplied
    /// dynamic [`MotionEnvelope`] cap.
    ///
    /// The envelope is consulted exactly once — at the
    /// [`VelocityShaper`] stage — so the `SafetyMonitor` alarm decision
    /// and `SafetySpeedLimit` clamp remain independent of the battery-
    /// derived envelope. Emergency / Critical alarms still short-circuit
    /// into the emergency-stop path without consulting the envelope, so
    /// a tighter envelope can never delay a hard stop.
    ///
    /// Returns every event raised since the last drain, not only this tick's:
    /// an E-Stop latched between ticks is reported, not dropped.
    pub fn tick_with_envelope(
        &mut self,
        delta_ms: u64,
        envelope: MotionEnvelope,
    ) -> Vec<RuntimeEvent> {
        let mut events = Vec::new();
        self.tick_into(delta_ms, envelope, &ActiveAlarms::NONE, |event| {
            events.push(event);
        });
        events
    }

    /// [`tick_with_envelope`](Self::tick_with_envelope) without allocating, joined with
    /// the alarms a safety thread raised (`safety_alarms`, empty without one). Every event
    /// raised since the last drain is handed to `emit` in order.
    ///
    /// The real-time control loop uses this; the pending buffer keeps its capacity.
    pub fn tick_into(
        &mut self,
        delta_ms: u64,
        envelope: MotionEnvelope,
        safety_alarms: &ActiveAlarms,
        emit: impl FnMut(RuntimeEvent),
    ) {
        if delta_ms == 0 {
            return;
        }
        self.advance(delta_ms, envelope, safety_alarms);
        self.drain_events_into(emit);
    }

    /// Tells the path follower what the shaper allows this tick under `envelope`,
    /// `dt` s long, and how fast the robot moves as it begins. A slower leg ahead
    /// is slowed into as fast as the shaper lets the robot slow this tick, the
    /// pack's regen limit among it, a tick late. Both are told what a load holds
    /// the robot to across its way, the shaper again on the leg the follower
    /// drives now. The follower is told too how fast the turn may change under
    /// `base` and the load whatever the speed, beside the load's lateral jerk,
    /// for the bends' limits at the speeds they set ([`PathFollower::set_turn_reach`]).
    fn brief_follower(&mut self, (base, envelope): (MotionEnvelope, MotionEnvelope), dt: f64) {
        let free = base.min(self.payload.envelope(0.0));
        let fleet_cap = self.fleet_speed_cap();
        let follower = &mut self.path_follower;
        follower.set_slow_down_jerk(self.shaper.slowing_jerk(envelope));
        follower.set_slow_down_accel(self.shaper.along_accel());
        follower.set_slow_down(self.shaper.slowing_rate(envelope), dt);
        follower.set_lateral_cap(envelope.max_lateral_accel);
        follower.set_speed_cap(envelope.max_speed.min(fleet_cap));
        follower.set_turn_rate(self.shaper.turning_rate(envelope));
        follower.set_turn_reach(self.shaper.turning_rate(free), self.payload.lateral_jerk());
        follower.set_turn_speed(self.shaper.turning_speed(envelope));
        follower.set_slide_rate(self.shaper.sliding_rate(envelope));
        follower.set_bands(self.payload.bands());
        let speed = self.current_velocity.ground_speed();
        let hold = self.slide_hold();
        self.shaper.set_slide_hold(hold);
        let follower = &mut self.path_follower;
        follower.set_lateral_hold(self.payload.load_lateral_accel());
        follower.set_slide_turn(
            hold.map(|hold| crate::payload_limits::turn_cap(hold.lateral_jerk, speed)),
        );
        follower.set_speed_now(speed);
        follower.set_velocity_now(self.current_velocity.linear, self.current_velocity.lateral);
    }

    /// Zero speed at once, the shaper included: a ramp that kept its speed would resume
    /// from it, and the robot would jump from standstill to its last speed.
    fn halt(&mut self) {
        self.current_velocity = VelocityCommand::ZERO;
        self.shaper.stop();
    }

    /// Advances the safety pause by `delta_ms` under `active` and reports its start and
    /// end as events. Returns how the robot holds still while it is paused.
    fn step_pause(&mut self, active: &ActiveAlarms, delta_ms: u64) -> Option<StopMode> {
        let pause = self.pause.step(self.alarm_table.pause(active), delta_ms);
        self.field_stop.alone = (pause.started || self.field_stop.alone)
            && pause.hold.is_some()
            && active.iter().all(|code| {
                code == codes::SAFETY_FIELD_SW_PROTECTIVE || !self.alarm_table.pauses(code)
            });
        if pause.started
            && let Some(code) = active.iter().find(|code| self.alarm_table.pauses(*code))
        {
            self.pending_events
                .push(RuntimeEvent::SafetyPaused { code });
        }
        if pause.resumed {
            self.pending_events.push(RuntimeEvent::SafetyResumed);
        }
        pause.hold
    }

    /// Counts this tick toward the time the robot is blocked, and marks `active` once
    /// that is long. It counts on a path the robot means to move on, whether the field
    /// stops it or it is on its way: not while it is held or off automatic, nor while it
    /// waits for more of its path or is held to a speed of 0, nor while another alarm
    /// pauses it with the field clear. An idle robot is blocked from nothing.
    ///
    /// The time outlives the path: a robot given one task after another on the spot is
    /// blocked all along. Getting away, or to the path's end, ends it, and so does a long
    /// rest with the field clear ([`Blocked::step`]).
    fn step_blocked(&mut self, active: &mut ActiveAlarms, delta_ms: u64) {
        let breached = active.contains(codes::SAFETY_FIELD_SW_PROTECTIVE);
        let paused = self.pause.is_paused();
        // The path's command stays the last one driven through a pause, however much of
        // the path is released or taken back meanwhile.
        let goes = if paused {
            self.field_stop.goes
        } else {
            self.wants_to_move()
        };
        let tries = self.run == RobotRunState::Navigating
            && !self.slows_to_stand()
            && goes
            && (breached || !paused || self.field_stop.alone);
        let at = (self.odometry.x(), self.odometry.y());
        active.set_blocked_long(self.blocked.step(breached, tries, at, delta_ms));
    }

    /// Gives the start warning over the last of the resume hold of a pause the software
    /// protective field alone made, so the robot goes on as the hold is out. Returns
    /// whether it is on its way to a start: a breach meanwhile, a hold or a path with
    /// nowhere to go yet ends that, and it is warned from the beginning. Notes meanwhile
    /// whether the robot would drive on ([`FieldStop::goes`]). See ADR-079.
    fn warn_through_hold(
        &mut self,
        active: &ActiveAlarms,
        envelopes: (MotionEnvelope, MotionEnvelope),
        delta_ms: u64,
        dt: f64,
    ) -> bool {
        let stands = !self.slows_to_stand() && self.current_velocity.is_stopped();
        if !(self.field_stop.holds && stands) {
            return false;
        }
        self.field_stop.goes = !self.follower_command(envelopes, dt).is_stopped();
        let clear = !active.contains(codes::SAFETY_FIELD_SW_PROTECTIVE);
        let Some(left_ms) = self
            .pause
            .left_ms()
            .filter(|_| clear && self.field_stop.alone)
        else {
            return false;
        };
        self.start_warning.ahead(left_ms, delta_ms) && self.field_stop.goes
    }

    /// The speed limit the raised alarms' grades and slow factors set. A sized model's
    /// warning fields are left out: the field sets give each its own speed, where their
    /// grade would hold every warning field to one.
    fn safety_speed_limit(&self, active: &ActiveAlarms) -> SafetySpeedLimit {
        let mut slowing = *active;
        if self
            .fields
            .as_ref()
            .is_some_and(FieldSetSelector::sizes_warnings)
        {
            for code in WARNING_FIELDS {
                slowing.set(code, false);
            }
        }
        let grade = self.alarm_table.worst(&slowing);
        match self.alarm_table.slow_factor(&slowing) {
            Some(factor) => SafetyMonitor::speed_limit(grade).with_factor_at_most(factor),
            None => SafetyMonitor::speed_limit(grade),
        }
    }

    /// `envelope` narrowed by what the robot carries, the limits that waited for
    /// it to stand applied first if it does. A full stop is held back by nothing: its
    /// zero velocity factor stops the shaper at once.
    ///
    /// On a leg it slides along with one heading, the shaper holds the load's
    /// lateral jerk and acceleration by turning the velocity's way at a rate, as a
    /// turning robot does its heading ([`Self::slide_hold`]). See ADR-099.
    fn with_payload(&mut self, envelope: MotionEnvelope) -> MotionEnvelope {
        if self.stands() {
            self.payload.stand();
        }
        self.shaper.set_slide_hold(self.slide_hold());
        envelope.min(self.payload.envelope(self.current_velocity.ground_speed()))
    }

    /// What a robot that slides along its leg with one heading holds its way of
    /// travel by: the payload's lateral jerk, and the lateral acceleration where a
    /// load sets it ([`PayloadLimits::load_lateral_accel`]), each infinite without
    /// one. `None` on a leg it turns round, or where neither is set and the speed
    /// along changes with no jerk: its velocity's parts are then shaped each on its
    /// own, which turns the way as fast as either part may change, as the robot
    /// drove before it carried anything.
    ///
    /// A jerk along the way, the drive profile's or the payload's, holds the way
    /// with nothing else set: ramping each part by it would turn the way of a robot
    /// sliding into a bend no faster than that jerk builds up the push across it,
    /// which neither the jerk means nor the follower plans, and the robot would run
    /// wide of the bend. Shaped by its size and way, the jerk holds the speed along.
    ///
    /// The shaper and the path follower both take it from here, in the same tick:
    /// a follower that sent the way at a rate to a shaper ramping the parts, or
    /// the other way round, would turn the way as neither plans.
    fn slide_hold(&self) -> Option<SlideHold> {
        let lateral_jerk = self.payload.lateral_jerk();
        let lateral_accel = self.payload.load_lateral_accel();
        let jerk_along = self.shaper.profile().linear_jerk > 0.0 || self.payload.jerk().is_finite();
        let held = jerk_along
            || lateral_jerk.is_finite()
            || lateral_accel.is_nan()
            || lateral_accel.is_finite();
        (self.path_follower.slides() && held).then_some(SlideHold {
            lateral_jerk,
            lateral_accel,
        })
    }

    /// Hands the step the path follower planned for this tick to the shaper,
    /// which takes it whole only where nothing after the follower moved the
    /// target. See [`VelocityShaper::plan_step`].
    fn hand_on_step(&mut self) {
        if let Some((speed, accel)) = self.path_follower.planned_step() {
            let ceiling = self.path_follower.planned_ceiling();
            self.shaper.plan_step(speed, accel, ceiling);
        }
    }

    /// Shapes the velocity toward `target` led through the payloads' vibration bands,
    /// over `dt` s, by `envelope`, or while the robot crosses a band, by `base` (what
    /// bounds it whatever it carries) narrowed by the payloads' limits risen to the
    /// band's rate. Only the shaper drives by the risen ones: the speed the fields
    /// allow and the slowing down the path plans keep to `envelope`.
    ///
    /// `goal` is the limit the path follower's planned step lands on
    /// ([`PathFollower::planned_goal`]), where the step is to be handed on as it
    /// is: the bands judge by where the robot heads, not by the step it is to
    /// take, which passes through a band on its way and is no speed held. Slowing
    /// down through a band toward a goal below it, the band takes the step over at
    /// its rate, where that is more than the path plans to slow at: the robot then
    /// slows harder than planned, leaving more room for the points ahead, and the
    /// plan picks up from the state it is left in once the rate has eased back
    /// past the band.
    ///
    /// The band's rate holds from end to end, and past the far end eases back to
    /// the payload's at the crossing's jerk, as it built up before the near end.
    ///
    /// A safety slowdown crosses as `envelope` lets it: the band's rate is the
    /// payload's to ask of a normal drive, not of a stop safety calls. A target
    /// safety or the fields `lowered` below the follower's is driven toward as it
    /// is, out of every band, whatever the robot headed for before.
    ///
    /// `blocked` is the low end of the lowest band a point ahead blocks
    /// ([`PathFollower::band_blocked`]): the robot heads no higher than that, so
    /// it holds below the band, and crosses it down if inside.
    ///
    /// While the robot crosses a band or eases back past it, the next band up it
    /// cannot cross, or that the goal stops at, holds the step below it as well
    /// ([`Crossing::below`]). See ADR-099.
    fn shape_through_bands(
        &mut self,
        target: &VelocityCommand,
        (goal, blocked): (Option<f64>, f64),
        (base, envelope): (MotionEnvelope, MotionEnvelope),
        (safety_slows, lowered): (bool, bool),
        dt: f64,
    ) -> VelocityCommand {
        let speed = self.current_velocity.ground_speed();
        let wanted = target.ground_speed();
        let (payload, shaper) = (&self.payload, &self.shaper);
        let rising = shaper.speeding_up();
        let held_jerk = shaper.slowing_jerk(envelope);
        // A target lowered this tick is eased onto over the tick and the ramp down.
        let easing = if held_jerk.is_finite() {
            rising.mul_add(dt, rising * rising / (2.0 * held_jerk))
        } else {
            0.0
        };
        let crossing = self.bands.step(
            payload.bands(),
            speed,
            goal.map_or(wanted, |goal| goal.min(wanted)).min(blocked),
            |min_accel| {
                let risen = base.min(payload.crossing_envelope(speed, min_accel));
                let jerk = shaper.slowing_jerk(risen);
                // Easing from the band's rate `m` to the payload's `a_L` at the jerk
                // gains `(m² − a_L²) / 2j`; two ticks more, which the ease may run
                // into where it changes no faster than the jerk a tick and ends a
                // tick after it reaches the payload's.
                let tail = |risen: f64, held: f64| {
                    if jerk.is_finite() {
                        risen.mul_add(risen, -held * held).max(0.0) / (2.0 * jerk)
                            + 2.0 * risen * dt
                    } else {
                        0.0
                    }
                };
                Reach {
                    crosses: shaper.sliding_rate(risen) >= min_accel * (1.0 - 1e-9),
                    lead: if jerk.is_finite() {
                        min_accel * min_accel / (2.0 * jerk)
                    } else {
                        0.0
                    },
                    easing,
                    tail_up: tail(shaper.speeding_rate(risen), shaper.speeding_rate(envelope)),
                    tail_down: tail(shaper.slowing_rate(risen), shaper.slowing_rate(envelope)),
                    settle: tail(shaper.speeding_rate(risen), 0.0),
                }
            },
        );
        let risen = crossing
            .min_accel
            .filter(|_| !safety_slows)
            .map(|min_accel| base.min(self.payload.crossing_envelope(speed, min_accel)));
        let mut crossing = crossing;
        let mut eased = None;
        if let Some(risen) = risen.filter(|_| crossing.past > 0.0) {
            eased = self.eased_past(&crossing, (risen, envelope), dt);
            if eased.is_none() {
                crossing = Crossing {
                    target: out_of_bands(self.payload.bands(), goal.unwrap_or(wanted))
                        .min(crossing.below),
                    min_accel: None,
                    past: 0.0,
                    down: false,
                    below: crossing.below,
                };
            }
        }
        let risen = risen.filter(|_| crossing.min_accel.is_some());
        let takes_over = goal.is_some()
            && crossing.down
            && risen.is_some_and(|risen| {
                self.shaper.slowing_rate(risen) > self.shaper.slowing_rate(envelope) * (1.0 + 1e-9)
            });
        let bands = self.payload.bands();
        let held = match goal {
            Some(_) if takes_over => crossing.target,
            // The step itself, crossing, or down from the speed the robot has: it
            // rises into no band. Else held below a band the goal lies no higher
            // than, and one the robot cannot cross.
            Some(_) if crossing.min_accel.is_none() && wanted <= speed => wanted,
            Some(goal) if crossing.min_accel.is_none() => {
                let cannot = crossing.target < out_of_bands(bands, goal);
                let below = out_of_bands(bands, wanted).min(held_below(bands, speed, goal));
                if cannot {
                    below.min(crossing.target)
                } else {
                    below
                }
            }
            Some(_) => wanted.min(crossing.below),
            None if lowered => out_of_bands(bands, wanted).min(blocked).min(crossing.below),
            None => crossing.target,
        };
        let target = if held < wanted {
            cap_ground_speed(target, held)
        } else {
            *target
        };
        if takes_over {
            self.path_follower.step_taken_over();
        } else {
            self.hand_on_step();
        }
        let shaping = match (eased, risen) {
            (Some(eased), _) => base.min(self.payload.crossing_envelope(speed, eased)),
            (None, Some(risen)) => risen,
            (None, None) => envelope,
        };
        self.shaper.shape_with_envelope(&target, shaping, dt)
    }

    /// The rate, m/s², the robot is held to past the far end of the band it
    /// crossed, `crossing`, under `risen` (the payloads' limits risen to the
    /// band's) rather than `envelope`, over `dt` s; `None` once it is over.
    ///
    /// The band's rate `m` comes back down at the crossing's jerk: easing from `m`
    /// to `a` gains `(m² − a²) / 2j`, so `√(m² − 2j·p)` with `p` past, and no lower
    /// than a jerk's step below the rate now, which a long tick would otherwise
    /// cut in one. It is over a tick after the rate has come down to the
    /// payload's: ended as it comes down, the cut and the step the shaper takes
    /// toward a target let go in the same tick would add up past the jerk.
    fn eased_past(
        &self,
        crossing: &Crossing,
        (risen, envelope): (MotionEnvelope, MotionEnvelope),
        dt: f64,
    ) -> Option<f64> {
        let shaper = &self.shaper;
        let jerk = shaper.slowing_jerk(risen);
        let (rate, held, now) = if crossing.down {
            (
                shaper.slowing_rate(risen),
                shaper.slowing_rate(envelope),
                -shaper.along_accel(),
            )
        } else {
            (
                shaper.speeding_rate(risen),
                shaper.speeding_rate(envelope),
                shaper.along_accel(),
            )
        };
        let eased = rate
            .mul_add(rate, -2.0 * jerk * crossing.past)
            .max(0.0)
            .sqrt()
            .max(jerk.mul_add(-dt, now))
            .min(rate);
        (eased > held || now > held + 1e-9).then_some(eased.max(held))
    }

    /// Drives the path this tick ([`Self::drive_path`]), unless the robot sets off
    /// from a standstill on its path long enough to warn first, at the end of what
    /// it was let drive or held to a speed of 0: then it stays still, its brake
    /// held, and the warning begins. Returns whether it drives.
    fn drive_or_warn(
        &mut self,
        envelopes: (MotionEnvelope, MotionEnvelope),
        safety_limit: &SafetySpeedLimit,
        delta_ms: u64,
        dt: f64,
    ) -> bool {
        self.drive_path(envelopes, safety_limit, delta_ms, dt);
        if !self.wants_to_move() {
            self.start_warning.held_back();
        }
        if !self.current_velocity.is_stopped() && self.start_warning.sets_off() {
            self.halt();
            return false;
        }
        true
    }

    /// Whether the path's command this tick, before any shaping, moves the robot:
    /// not at the end of what it was let drive, nor held to a speed of 0.
    fn wants_to_move(&self) -> bool {
        self.path_command.is_some_and(|cmd| !cmd.is_stopped())
    }

    /// What the path follower commands this tick, briefed by `envelopes`: the
    /// rest of a turn a cancel waits for, or the way along the path. A robot that
    /// stands is commanded to stay standing while the fleet holds it to a speed
    /// of 0, a turn on the spot included; one already turning finishes the turn,
    /// as it does for a cancel, rather than stand across its way.
    fn follower_command(
        &mut self,
        envelopes: (MotionEnvelope, MotionEnvelope),
        dt: f64,
    ) -> VelocityCommand {
        self.brief_follower(envelopes, dt);
        let (x, y, theta) = (self.odometry.x(), self.odometry.y(), self.odometry.theta());
        if self.cancel_after_turn.is_some() {
            return self.path_follower.finish_turn(x, y, theta);
        }
        let cmd = self.path_follower.compute_velocity(x, y, theta);
        if self.fleet_speed_cap() <= 0.0 && self.current_velocity.is_stopped() {
            return VelocityCommand::ZERO;
        }
        cmd
    }

    /// Drives the path a tick of `delta_ms` (`dt` s): the follower's command, held
    /// to `safety_limit` and the speed the field set selected for it was drawn for,
    /// shaped through the bands by `envelope`, or `base` risen while crossing one.
    fn drive_path(
        &mut self,
        (base, envelope): (MotionEnvelope, MotionEnvelope),
        safety_limit: &SafetySpeedLimit,
        delta_ms: u64,
        dt: f64,
    ) {
        let cmd = self.follower_command((base, envelope), dt);
        self.path_command = Some(cmd);
        // ISO 3691-4: apply proportional factor + absolute cap, then the
        // speed the confirmed field set was drawn for.
        let fields_for = self.fields_command(&cmd);
        let field_cap = self.step_fields(&fields_for, envelope, delta_ms);
        // Rising round a bend, the robot lands on the speed its bound levels off at
        // rather than running past it. Only below that speed: no slowing is touched.
        let levels_off = self.path_follower.levels_off_at();
        if levels_off >= self.shaper.current_velocity().ground_speed() {
            let confirmed = self
                .fields
                .as_ref()
                .and_then(FieldSetSelector::confirmed_top);
            self.shaper
                .set_ceiling(confirmed.unwrap_or(f64::INFINITY).min(levels_off));
        }
        let (safe, safety_slows) = self.safe_command(&cmd, safety_limit);
        let target = cap_ground_speed(&safe, field_cap);
        // A step whose target safety or the fields lowered is no step.
        let lowered = target.ground_speed() < cmd.ground_speed();
        let goal = (!lowered)
            .then(|| self.path_follower.planned_goal())
            .flatten();
        let blocked = self.path_follower.band_blocked();
        self.current_velocity = self.shape_through_bands(
            &target,
            (goal, blocked),
            (base, envelope),
            (safety_slows, lowered),
            dt,
        );
    }

    /// The field-set selection's own codes joined into `active`, judged on the previous
    /// tick's selection (the set this tick asks for is not sent yet): an unconfirmed
    /// set, an overspeed, and the confirmed set's look-ahead field taken out of the
    /// warning codes. A look-ahead only picks the set, and its breach is no warning;
    /// the other fields raise their codes as the device report does. See ADR-079 Am.13.
    fn join_field_alarms(&self, active: &mut ActiveAlarms) {
        let Some(fields) = &self.fields else {
            return;
        };
        if fields.unconfirmed() {
            active.raise(codes::SAFETY_FIELD_SET_UNCONFIRMED);
        }
        if fields.overspeed() {
            active.raise(codes::SAFETY_FIELD_OVERSPEED);
        }
        let (confirmed, warnings) = self.field_report;
        let silent = fields.silent_warnings(confirmed);
        if warnings & silent == 0 {
            return;
        }
        for code in WARNING_FIELDS {
            active.set(code, false);
        }
        let last = WARNING_FIELDS.len() - 1;
        for field in 0..16 {
            if warnings & !silent & (1 << field) != 0 {
                active.raise(WARNING_FIELDS[field.min(last)]);
            }
        }
    }

    fn advance(&mut self, delta_ms: u64, envelope: MotionEnvelope, safety_alarms: &ActiveAlarms) {
        let base = envelope;
        let envelope = self.with_payload(envelope);
        // A tick that ends before the wheels move moves the robot not at all.
        self.measured_velocity = RobotVelocity::ZERO;
        // The velocity of the tick that just ran held for `delta_ms`.
        self.start_warning.observe(
            self.current_velocity.is_stopped() && !self.steering.turned,
            delta_ms,
        );
        self.steering.turned = false;
        // 1. Safety check: this runtime's own signals (a scalar SoC, its stop latch)
        //    joined with the safety thread's, graded by this model's table.
        let mut active = *safety_alarms;
        self.join_field_alarms(&mut active);
        self.speed_held.raise(&mut active);
        self.safety.check_alarms(
            &self.battery_status(),
            &ContactorBankStatus::UNKNOWN,
            false,
            &mut active,
        );
        self.step_blocked(&mut active, delta_ms);
        self.observe_alarms(active);
        let alarm = self.alarm_table.worst(&active);
        self.grade = alarm;
        self.brake_release_wanted = false;
        self.note_stop_causes(&active);
        if let Some(due) = self.full_stop_due(&active) {
            self.latch_critical(&active);
            if self.stop_rises_to(due) {
                self.start_warning.stand();
                // A called-off path's motion is not what a field stop resumes.
                if self.cancel_after_turn.is_some() || self.cancel_when_still.is_some() {
                    self.path_command = None;
                }
                self.stop_and_latch(due);
                self.interrupt_steer_check();
                return;
            }
        }

        let pause_hold = self.step_pause(&active, delta_ms);
        // A protective field that stopped the robot keeps it on the set it resumes in
        // until the pause ends, its resume hold included: the standing set draws no
        // field, and its confirmation would read as the breach cleared. See ADR-079 Am.14.
        self.field_stop.holds = pause_hold.is_some()
            && (self.field_stop.holds || active.contains(codes::SAFETY_FIELD_SW_PROTECTIVE));
        let safety_limit = self.safety_speed_limit(&active);
        // Lossless: `delta_ms` is a control-loop tick (typically <= 10^4 ms), far inside the f64 mantissa.
        #[allow(clippy::cast_precision_loss)]
        let dt = delta_ms as f64 / 1000.0;

        // 2. State-specific logic. Every tick advances the field-set selection once;
        //    standing still, it settles on the standing set, or on the set it resumes
        //    in while a protective field holds it.
        let mut fields_stepped = false;
        let mut driving = false;
        let mut starting = false;
        match self.run {
            RobotRunState::Navigating => {
                if self.step_path() {
                    // The path ended: completed, or dropped at a leg it cannot drive.
                } else if let Some(mode) =
                    pause_hold.or(self.slows_to_stand().then_some(StopMode::Decelerate))
                {
                    // Paused, the operating switch off automatic, a hold, or a cancel:
                    // stand still on the path, task kept, and go on once the pause
                    // clears, the switch is back on automatic and every hold lets it
                    // go. A cancel's task ends once the robot stands.
                    match mode {
                        StopMode::Immediate => self.halt(),
                        StopMode::Decelerate => {
                            let still = &VelocityCommand::ZERO;
                            let paused = pause_hold.is_some();
                            self.current_velocity = self.shape_through_bands(
                                still,
                                (None, f64::INFINITY),
                                (base, envelope),
                                (paused, true),
                                dt,
                            );
                        }
                    }
                    fields_stepped = self.step_resume_fields(envelope, delta_ms);
                    starting = self.warn_through_hold(&active, (base, envelope), delta_ms, dt);
                } else if self.start_warning.hold(delta_ms) {
                    // Warned before an automatic start after a long standstill: still,
                    // and the brake held. Stood again on its path, at the end of what
                    // it was let drive or held to a speed of 0, it drops the warning
                    // and is warned again as it moves. See ADR-079 D24.
                    starting = true;
                    if self.follower_command((base, envelope), dt).is_stopped() {
                        self.start_warning.held_back();
                    }
                    self.halt();
                } else {
                    starting = true;
                    fields_stepped = true;
                    driving = self.drive_or_warn((base, envelope), &safety_limit, delta_ms, dt);
                }
            }
            _ => {
                // Other run states (Idle, Initializing, and Working / Avoiding, which have no
                // motion logic yet) stop, so no stale velocity is left behind.
                self.current_velocity = VelocityCommand::ZERO;
            }
        }
        if self.steering.asked.is_some() {
            starting |= self.gate_steer_check(pause_hold.is_some(), delta_ms);
        }
        if !fields_stepped {
            self.step_fields(&VelocityCommand::ZERO, envelope, delta_ms);
        }
        self.report_tops(&active, &safety_limit, envelope);
        if !starting {
            self.start_warning.stand();
        }
        // Never against a held brake, whichever branch set the speed: driving, or
        // slowing down for a pause or the operating switch.
        if self.brake_released == Some(false) {
            self.halt();
        }
        // A robot standing on its path with nowhere to go yet, at the end of what
        // it was let drive or held to a speed of 0, stands: its brake is held as
        // standing anywhere else, and released as it sets off. See ADR-079 D22.
        self.brake_release_wanted = self.run == RobotRunState::Navigating
            && ((driving && self.wants_to_move()) || !self.current_velocity.is_stopped());

        self.move_wheels(delta_ms, dt);
    }

    /// Whether the robot slows to a stand on its path at its deceleration, short of
    /// a safety pause: the operating switch is off automatic, a person moved it off the
    /// path, it does not know its place, the fleet or its own work holds it, or a cancel
    /// waits for it to stand.
    fn slows_to_stand(&self) -> bool {
        !self.mode.is_automatic()
            || self.hands.off_path
            || self.hands.swept
            || self.hands.unplaced
            || self.holds.place
            || self.holds.fleet
            || self.holds.work
            || self.cancel_when_still.is_some()
    }

    /// Judges where a person left the robot, once it is back on automatic, where it was
    /// found after it was carried, or as more of the path it was moved off is
    /// released: on its path, or off it to wait for another. Returns whether the path
    /// is the robot's to drive this tick; off automatic, or not found yet, it never
    /// is, and is judged in no way.
    ///
    /// Back on automatic before it stood, a robot nobody moved meanwhile drives on; one
    /// that was moved comes to its stand first.
    fn has_path_back(&mut self) -> bool {
        let (x, y, theta) = (self.odometry.x(), self.odometry.y(), self.odometry.theta());
        let stands = self.current_velocity.is_stopped();
        if !self.mode.is_automatic() {
            self.hands.away = true;
            // Asked to stand, the wheels still roll on for a moment.
            let rolls = self.odometry.velocity_of(&self.drive.feedback());
            let slowing = self.hands.slowing.get_or_insert(Slowing {
                brought_to: Pose::new(x, y, theta),
                from: rolls,
            });
            let still = rolls.vx.hypot(rolls.vy) < STILL_MPS && rolls.omega.abs() < STILL_RADPS;
            if stands && still && self.hands.stood.is_none() && !self.hands.swept {
                self.hands.swept = !slowing.explains(Pose::new(x, y, theta));
                self.hands.stood = (!self.hands.swept).then_some((x, y, theta));
            }
            return false;
        }
        if self.hands.unplaced {
            return false;
        }
        if self.hands.stood.is_none()
            && let Some(slowing) = &self.hands.slowing
        {
            self.hands.swept |= !slowing.explains(Pose::new(x, y, theta));
            if self.hands.swept && !stands {
                return false;
            }
        }
        let carried = std::mem::take(&mut self.hands.carried);
        let swept = std::mem::take(&mut self.hands.swept);
        if std::mem::take(&mut self.hands.away) || carried {
            let moved = carried
                || swept
                || self.hands.off_path
                || self.hands.stood.is_some_and(|(sx, sy, st)| {
                    (x - sx).hypot(y - sy) > MOVED_M
                        || crate::kinematics::delta_theta(st, theta).abs() > MOVED_RAD
                });
            self.hands.stood = None;
            self.hands.slowing = None;
            if swept {
                // It may have been back on automatic before it stood.
                self.start_warning.warn_next();
            }
            self.hands.off_path =
                !self
                    .path_follower
                    .take_up_again((x, y, theta), self.path_from, moved);
            self.hands.moved |= moved;
            if moved {
                // The motion a field stop resumes, or a cancel finishes a turn of, is
                // not from here.
                self.path_command = None;
            }
        }
        !self.hands.off_path
    }

    /// Advances along the path and ends the task once it is complete, or at a leg
    /// the robot found it cannot drive. Returns whether the task ended. A path a
    /// person has the robot off is not judged ([`Self::has_path_back`]).
    fn step_path(&mut self) -> bool {
        let velocity = self.current_velocity;
        let stands = velocity.linear.hypot(velocity.lateral) < 1e-9;
        self.path_follower.set_turn_now(velocity.angular, stands);
        if self.cancel_after_turn.is_some() {
            // A cancel waits only for the turn: no leg is taken up meanwhile.
            let (x, y, theta) = (self.odometry.x(), self.odometry.y(), self.odometry.theta());
            // Off automatic the turn is a person's to finish, held it goes no further,
            // and one the robot was carried out of has no end.
            let held_up = (self.slows_to_stand() || self.hands.carried) && velocity.is_stopped();
            if held_up || self.path_follower.turn_finished(x, y, theta) {
                self.drop_task();
                return true;
            }
            return false;
        }
        if self.cancel_when_still.is_some() {
            // A cancel slowing the robot ends the task once it stands; no leg is
            // taken up meanwhile, nor the path's end reached as a completion.
            if velocity.is_stopped() {
                self.drop_task();
                return true;
            }
            return false;
        }
        if !self.has_path_back() {
            return false;
        }
        self.path_follower.advance_if_arrived(
            self.odometry.x(),
            self.odometry.y(),
            self.odometry.theta(),
        );
        if self.work_stage == Some(WorkStage::Undocking) && self.path_follower.leg_index() > 0 {
            self.work_stage = None;
        }
        // Driving on from where a person left it, too near a node to close on the line
        // by it, the robot is off its path no less than one left farther aside.
        if self.hands.moved && self.path_follower.forgive_aside() {
            self.hands.off_path = true;
            return false;
        }
        let event = if let Some(fault) = self.path_follower.fault() {
            let retried = fault.fault == crate::path_follower::LegFault::Missed
                && self
                    .path_follower
                    .current_waypoint()
                    .is_some_and(|w| w.retry_miss);
            self.halt();
            self.let_path_go();
            self.current_task_id
                .take()
                .map(|task_id| RuntimeEvent::NavigationFailed {
                    task_id,
                    fault,
                    retried,
                })
        } else if self.path_follower.is_complete() {
            self.current_velocity = VelocityCommand::ZERO;
            self.blocked.arrived();
            self.current_task_id
                .take()
                .map(|task_id| RuntimeEvent::NavigationCompleted { task_id })
        } else {
            return false;
        };
        if let Some(event) = event {
            self.pending_events.push(event);
        }
        self.work_stage = None;
        self.holds.work = false;
        let _ = self.transition(RobotRunState::Idle);
        true
    }

    /// Runs this tick's velocity through the drive: inverse kinematics, the
    /// steering readiness, saturation, then the wheel drives; moves the odometry by
    /// what the drives' feedback reads, and drains the battery for it. A steering
    /// check turning the wheels drives them instead.
    fn move_wheels(&mut self, delta_ms: u64, dt: f64) {
        let feedback = match self.turn_for_steer_check(delta_ms, dt) {
            Some(feedback) => feedback,
            None => self.drive_velocity(dt),
        };
        self.odometry.update_from_wheels(&feedback, delta_ms);
        self.measured_velocity = self.odometry.velocity_of(&feedback);

        // Battery drain: base idle drain plus load-proportional drain.
        // Lossless cast: `delta_ms` is a per-tick budget (realistically <= 10^4 ms).
        #[allow(clippy::cast_precision_loss)]
        let delta_ms_f = delta_ms as f64;
        let base_drain = 0.000_000_5 * delta_ms_f;
        let load_drain = 0.000_002 * self.current_velocity.ground_speed() * delta_ms_f;
        self.battery = (self.battery - base_drain - load_drain).max(0.0);
    }

    /// Turns the steering wheels for a check under way, drive speeds at zero, and
    /// judges what they read; their feedback, `None` with no check turning them.
    fn turn_for_steer_check(&mut self, delta_ms: u64, dt: f64) -> Option<WheelVelocities> {
        let (Some(SteerRun::Turning(check)), Some(spec)) =
            (&mut self.steering.asked, &self.steering.spec)
        else {
            return None;
        };
        let model = self.motor.model();
        let feedback = self
            .drive
            .drive(&steering_still(model, check.asked(spec)), dt);
        let read = steering_angles(&feedback);
        let found = check.step(spec, read, self.drive.steer_switches(), delta_ms);
        self.steering.turned = true;
        if let Some(found) = found {
            self.end_steer_check(found);
        }
        Some(feedback)
    }

    /// Runs this tick's velocity through the drive; the wheels' feedback.
    fn drive_velocity(&mut self, dt: f64) -> WheelVelocities {
        let mut target = self.motor.compute(&self.current_velocity);

        // A wheel still steering toward its angle slows the drive. It is measured
        // on the angle the feedback last read, a tick old, as on real drives.
        if let WheelVelocities::SingleSteer {
            steering_angle,
            ref mut drive_speed,
        } = target
            && let WheelVelocities::SingleSteer {
                steering_angle: reached,
                ..
            } = self.drive.feedback()
        {
            *drive_speed *= self.steering_readiness.factor(steering_angle - reached);
        }

        let target = self
            .odometry
            .compensate_saturation(&target, self.motor.max_linear);
        if let Some(slowing) = &mut self.hands.slowing {
            slowing.brought_to = self.odometry.driven_from(&slowing.brought_to, &target, dt);
        }
        self.drive.drive(&target, dt)
    }

    /// Whether a steering check may go on: the robot idle in automatic, nothing
    /// stopping it, and not `paused`.
    fn steer_check_may_run(&self, paused: bool) -> bool {
        self.run == RobotRunState::Idle
            && self.mode.is_automatic()
            && self.fault == RobotFaultState::None
            && !paused
    }

    /// Lets a steering check asked for go on this tick, start once the start warning
    /// has been given, or ends it finding nothing when it may not run. Returns
    /// whether the robot is starting: warning, or turning its wheels.
    fn gate_steer_check(&mut self, paused: bool, delta_ms: u64) -> bool {
        if !self.steer_check_may_run(paused) {
            self.interrupt_steer_check();
            return false;
        }
        let report = &mut self.steering.report;
        report.elapsed_ms = report.elapsed_ms.saturating_add(delta_ms);
        if matches!(self.steering.asked, Some(SteerRun::Warning))
            && !self.start_warning.hold(delta_ms)
        {
            let at = steering_angles(&self.drive.feedback());
            let wheels = steering_wheels(self.motor.model());
            self.steering.asked = Some(SteerRun::Turning(SteerCheck::new(wheels, at)));
        }
        true
    }

    /// Ends a steering check under way, or asked for and waiting, finding nothing.
    fn interrupt_steer_check(&mut self) {
        if self.steering.asked.is_some() {
            self.end_steer_check(SteerOutcome::Unconfirmed(SteerUnconfirmed::Interrupted));
        }
    }

    fn end_steer_check(&mut self, found: SteerOutcome) {
        self.steering.asked = None;
        self.steering.report.outcome = Some(found);
    }

    /// Drain pending events (alternative to collecting tick return value).
    pub fn drain_events(&mut self) -> Vec<RuntimeEvent> {
        self.pending_events.drain(..).collect()
    }

    /// Hands every pending event to `emit` in order, without allocating.
    pub fn drain_events_into(&mut self, emit: impl FnMut(RuntimeEvent)) {
        self.pending_events.drain(..).for_each(emit);
    }

    // ── Private ─────────────────────────────────────────────────────

    /// Reports each alarm raised or cleared since the last tick, once. An alarm that
    /// stays raised is reported again only as a long block changes its grade.
    fn observe_alarms(&mut self, active: ActiveAlarms) {
        for (code, raised) in self.alarms.changes(&active) {
            self.pending_events.push(if raised {
                RuntimeEvent::AlarmRaised {
                    code,
                    grade: self.alarm_table.grade_among(&active, code),
                }
            } else {
                RuntimeEvent::AlarmCleared { code }
            });
        }
        let code = codes::SAFETY_FIELD_SW_PROTECTIVE;
        if self.alarms.contains(code) && active.contains(code) {
            let grade = self.alarm_table.grade_among(&active, code);
            if grade != self.alarm_table.grade_among(&self.alarms, code) {
                self.pending_events
                    .push(RuntimeEvent::AlarmRegraded { code, grade });
            }
        }
        self.alarms = active;
    }

    fn transition(&mut self, target: RobotRunState) -> Result<(), RobotError> {
        let new_state = self.run.transition_to(target)?;
        let from = self.run;
        self.run = new_state;
        self.pending_events.push(RuntimeEvent::StateChanged {
            from,
            to: new_state,
        });
        Ok(())
    }

    /// Moves the fault axis. Unlike the run axis there is no transition table: a fault
    /// can arise and clear from any state, which is why it is a separate axis.
    fn set_fault(&mut self, fault: RobotFaultState) {
        if self.fault == fault {
            return;
        }
        let from = self.fault;
        self.fault = fault;
        self.pending_events
            .push(RuntimeEvent::FaultChanged { from, to: fault });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alarm::codes;
    use probe_fleet_interface::types::capability;
    use std::f64::consts::FRAC_PI_2;

    fn make_config() -> RobotRuntimeConfig {
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION).add(capability::DOCKING);
        // The start warning has tests of its own; the rest start without it.
        RobotRuntimeConfig::new(Uuid::new_v4(), caps).with_start_warning(StartWarningConfig {
            warning_ms: 0,
            ..StartWarningConfig::default()
        })
    }

    fn make_runtime() -> RobotRuntime {
        let mut rt = RobotRuntime::new(make_config());
        rt.initialize().unwrap();
        rt
    }

    #[test]
    fn new_starts_initializing() {
        let rt = RobotRuntime::new(make_config());
        assert_eq!(rt.run_state(), RobotRunState::Initializing);
    }

    #[test]
    fn initialize_transitions_to_idle() {
        let rt = make_runtime();
        assert_eq!(rt.run_state(), RobotRunState::Idle);
    }

    /// A robot still starting up holds no work, so automatic takes a system reset; once
    /// started with nothing to recover from, it refuses one (ADR-090 D6-1).
    #[test]
    fn automatic_takes_a_system_reset_only_while_starting_up_or_to_recover() {
        let mut rt = RobotRuntime::new(make_config());
        assert_eq!(rt.mode(), RobotModeState::Automatic);
        assert_eq!(rt.run_state(), RobotRunState::Initializing);
        assert_eq!(rt.system_reset_refusal(true), None);
        rt.initialize().unwrap();
        assert_eq!(
            rt.system_reset_refusal(true),
            Some(crate::system_reset::SystemResetRefusal::AutomaticWithNothingToRecover),
        );
    }

    #[test]
    fn start_navigation() {
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        let wps = vec![Waypoint::new(5.0, 0.0)];
        rt.start_navigation(&task, wps).unwrap();
        assert_eq!(rt.run_state(), RobotRunState::Navigating);
    }

    // ── Manual control reaches the dispatch decision ────────────────────

    /// A robot whose operating switch is on manual reports itself unavailable and is not
    /// given work.
    #[test]
    fn a_robot_on_manual_does_not_accept_work() {
        let mut rt = make_runtime();
        assert!(
            rt.can_dispatch(),
            "automatic, no fault, idle: must accept work"
        );

        rt.set_mode(RobotModeState::Manual);
        assert!(!rt.can_dispatch(), "a robot on manual must not accept work");

        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        let err = rt
            .start_navigation(&task, vec![Waypoint::new(5.0, 0.0)])
            .expect_err("navigation must not start on a manual robot");
        assert!(
            err.to_string().contains("operating mode (Manual)"),
            "the reason must name the axis: {err}"
        );

        rt.set_mode(RobotModeState::Automatic);
        assert!(rt.can_dispatch(), "back on automatic");
        assert_eq!(
            rt.run_state(),
            RobotRunState::Idle,
            "the run axis is untouched"
        );
    }

    /// The joystick counts only on manual; maintenance, automatic and an unread switch
    /// leave it out.
    #[test]
    fn the_joystick_counts_only_on_manual() {
        let mut rt = make_runtime();
        for (mode, counts) in [
            (RobotModeState::Automatic, false),
            (RobotModeState::Manual, true),
            (RobotModeState::Maintenance, false),
            (RobotModeState::Unknown, false),
        ] {
            rt.set_mode(mode);
            assert_eq!(rt.accepts_manual_input(), counts, "{mode}");
        }
    }

    /// The switch is read every tick; reading the same position again raises no event.
    #[test]
    fn reading_the_same_position_raises_no_event() {
        let mut rt = make_runtime();
        rt.drain_events();

        rt.set_mode(RobotModeState::Manual);
        let first = rt.drain_events();
        assert_eq!(
            first
                .iter()
                .filter(|e| matches!(e, RuntimeEvent::ModeChanged { .. }))
                .count(),
            1
        );
        for _ in 0..5 {
            rt.set_mode(RobotModeState::Manual);
        }
        assert!(
            rt.drain_events()
                .iter()
                .all(|e| !matches!(e, RuntimeEvent::ModeChanged { .. })),
            "the same position is not a change"
        );
    }

    /// Emergency stop lands on the fault axis. The run axis drops to idle and neither
    /// fact hides the other.
    #[test]
    fn an_estop_lands_on_the_fault_axis_not_the_run_axis() {
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(5.0, 0.0)])
            .unwrap();

        rt.emergency_stop();

        assert_eq!(rt.fault(), RobotFaultState::EmergencyStop);
        assert_eq!(rt.run_state(), RobotRunState::Idle);
        assert_eq!(
            rt.mode(),
            RobotModeState::Automatic,
            "the mode is untouched"
        );
        assert!(
            !rt.can_dispatch(),
            "a robot with a fault does not accept work"
        );
    }

    #[test]
    fn navigation_rejects_empty_waypoints() {
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        let result = rt.start_navigation(&task, vec![]);
        assert!(result.is_err());
    }

    #[test]
    fn cannot_dispatch_when_busy() {
        let mut rt = make_runtime();
        let task1 = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task1, vec![Waypoint::new(10.0, 0.0)])
            .unwrap();
        let task2 = TaskSpec::new(Uuid::new_v4(), "navigate");
        let result = rt.start_navigation(&task2, vec![Waypoint::new(20.0, 0.0)]);
        assert!(result.is_err());
    }

    #[test]
    fn tick_moves_towards_waypoint() {
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(10.0, 0.0)])
            .unwrap();

        // Tick a few times
        for _ in 0..5 {
            rt.tick(100);
        }
        assert!(rt.x() > 0.0, "robot should have moved in +x direction");
        assert_eq!(rt.run_state(), RobotRunState::Navigating);
    }

    #[test]
    fn navigation_completes() {
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        let task_id = task.task_id;
        rt.start_navigation(&task, vec![Waypoint::new(0.5, 0.0)])
            .unwrap();

        // Tick until completion (0.5m at max 1.5m/s → ~333ms)
        let mut completed = false;
        for _ in 0..50 {
            let events = rt.tick(100);
            for e in &events {
                if matches!(e, RuntimeEvent::NavigationCompleted { task_id: tid } if *tid == task_id)
                {
                    completed = true;
                }
            }
            if completed {
                break;
            }
        }
        assert!(completed, "navigation should complete");
        assert_eq!(rt.run_state(), RobotRunState::Idle);
    }

    /// The polyline `path` draws from `start`: its straight legs, and its curves
    /// sampled every few centimetres.
    fn drawn(start: (f64, f64), path: &[Waypoint]) -> Vec<(f64, f64)> {
        let mut points = vec![start];
        for wp in path {
            if let Some(curve) = &wp.curve {
                let (u0, u1) = curve.nurbs().domain();
                points.extend((1..=200).map(|i| {
                    let [x, y] = curve.nurbs().point(u0 + (u1 - u0) * f64::from(i) / 200.0);
                    (x, y)
                }));
            } else {
                points.push((wp.x, wp.y));
            }
        }
        points
    }

    /// How far `(x, y)` lies off `line`.
    fn off(line: &[(f64, f64)], x: f64, y: f64) -> f64 {
        line.windows(2)
            .map(|w| probe_math::point_to_segment(x, y, w[0].0, w[0].1, w[1].0, w[1].1))
            .fold(f64::INFINITY, f64::min)
    }

    /// Drives a single-steer robot whose wheel steers to `max_steer` along `path`
    /// from the origin: whether it ended, how far off the drawn path it ran at
    /// worst, and the longest it stood still, ms.
    fn steer_along(max_steer: f64, path: Vec<Waypoint>) -> (bool, f64, u64) {
        let line = drawn((0.0, 0.0), &path);
        let config = RobotRuntimeConfig::new(Uuid::nil(), Capabilities::new())
            .with_kinematics(KinematicsModel::SingleSteer, 1.0)
            .with_max_steer_angle(max_steer)
            .with_leg_tuning(LegTuning {
                curve_lateral_accel: Some(0.5),
                ..LegTuning::default()
            })
            .with_start_warning(StartWarningConfig {
                warning_ms: 0,
                ..StartWarningConfig::default()
            });
        let mut rt = RobotRuntime::new(config);
        rt.initialize().unwrap();
        rt.start_navigation(&TaskSpec::new(Uuid::nil(), "navigate"), path)
            .unwrap();
        let (mut worst, mut still, mut longest) = (0.0f64, 0u64, 0u64);
        let mut last = (rt.x(), rt.y(), rt.theta());
        for _ in 0..3_000 {
            rt.tick(20);
            let now = (rt.x(), rt.y(), rt.theta());
            worst = worst.max(off(&line, now.0, now.1));
            if (now.0 - last.0).hypot(now.1 - last.1) + (now.2 - last.2).abs() < 1e-9 {
                still += 20;
                longest = longest.max(still);
            } else {
                still = 0;
            }
            last = now;
            if rt.run_state() == RobotRunState::Idle {
                return (true, worst, longest);
            }
        }
        (false, worst, longest)
    }

    /// A single-steer robot whose wheel steers short of across cannot turn on the
    /// spot: a corner left square is refused before it moves, not driven to and
    /// stood at, and one rounded off at its corner radius is driven round on the
    /// rounding. One whose wheel steers across turns on the spot about its fixed
    /// axle.
    #[test]
    fn a_single_steer_robot_rounds_a_corner_it_cannot_turn_on_the_spot() {
        let square = vec![Waypoint::new(3.0, 0.0), Waypoint::new(3.0, 3.0)];
        let config = RobotRuntimeConfig::new(Uuid::nil(), Capabilities::new())
            .with_kinematics(KinematicsModel::SingleSteer, 1.0);
        let radius = config.corner_radius().expect("a wheel steering 45°");
        assert!((radius - 1.0).abs() < 1e-9, "{radius}");
        let mut rt = RobotRuntime::new(config);
        rt.initialize().unwrap();
        assert!(
            matches!(
                rt.start_navigation(&TaskSpec::new(Uuid::nil(), "navigate"), square.clone()),
                Err(RobotError::PathNotDrivable(PathFault {
                    fault: crate::path_follower::LegFault::NoTurn,
                    ..
                }))
            ),
            "the square corner"
        );

        let mut from_start = vec![Waypoint::new(0.0, 0.0)];
        from_start.extend(square.iter().cloned());
        let rounded = crate::corners::round_corners(&from_start, radius).unwrap();
        let (ended, worst, longest) = steer_along(FRAC_PI_2 / 2.0, rounded.waypoints);
        assert!(ended, "driven round");
        assert!(longest < 1_000, "never standing still: {longest} ms");
        assert!(worst < 0.02, "on the rounding: {worst}");

        let (ended, worst, longest) = steer_along(FRAC_PI_2, square);
        assert!(ended, "turned on the spot");
        assert!(longest < 1_000, "{longest} ms");
        assert!(worst < 0.2, "{worst}");
    }

    /// The robot says which waypoint of its path it drives to: past one it stands
    /// within the arrival radius of at once, through a hold, to the path's length,
    /// which it keeps once the path is driven until the next starts; a cancelled
    /// path is none.
    #[test]
    fn the_path_progress_is_the_waypoint_driven_to_and_stays_at_the_end() {
        let mut rt = make_runtime();
        assert_eq!(rt.path_progress(), None);
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        let here = Waypoint::new(rt.x(), rt.y());
        rt.start_navigation(&task, vec![here, Waypoint::new(0.5, 0.0)])
            .unwrap();
        assert_eq!(rt.path_progress(), Some((task.task_id, 0)));
        rt.tick(100);
        assert_eq!(rt.path_progress(), Some((task.task_id, 1)));
        rt.set_held(true);
        rt.tick(100);
        assert_eq!(rt.path_progress(), Some((task.task_id, 1)), "held");
        rt.set_held(false);
        for _ in 0..50 {
            rt.tick(100);
            if rt.current_task().is_none() {
                break;
            }
        }
        assert_eq!(rt.current_task(), None);
        assert_eq!(rt.path_progress(), Some((task.task_id, 2)));

        let next = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&next, vec![Waypoint::new(5.0, 0.0)])
            .unwrap();
        assert_eq!(rt.path_progress(), Some((next.task_id, 0)));
        rt.cancel_task();
        assert_eq!(rt.path_progress(), None);
    }

    /// The velocity reported is what the odometry moved the robot at: the step it
    /// took along its heading while it drives, and none once an emergency stop
    /// holds it.
    #[test]
    fn the_measured_velocity_is_what_the_odometry_moved_at() {
        let mut rt = make_runtime();
        assert_eq!(rt.measured_velocity(), RobotVelocity::ZERO);
        rt.start_navigation(
            &TaskSpec::new(Uuid::new_v4(), "navigate"),
            vec![Waypoint::new(10.0, 0.0)],
        )
        .unwrap();
        for _ in 0..5 {
            rt.tick(100);
        }
        let before = rt.x();
        rt.tick(100);
        let moved = rt.measured_velocity();
        assert!(moved.vx > 0.1, "{moved:?}");
        assert!(
            ((rt.x() - before) / 0.1 - moved.vx).abs() < 1e-6,
            "{moved:?}"
        );

        rt.emergency_stop();
        rt.tick(100);
        assert_eq!(rt.measured_velocity(), RobotVelocity::ZERO);
    }

    #[test]
    fn emergency_stop_from_navigating() {
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(10.0, 0.0)])
            .unwrap();
        rt.tick(100);

        rt.emergency_stop();
        assert_eq!(rt.fault(), RobotFaultState::EmergencyStop);
        assert!(rt.current_velocity().is_stopped());
    }

    /// The tasks `events` name as over, with how: the stop a dropped one was let go
    /// for, `None` for a cancelled one. Any other end fails the test.
    fn endings(events: &[RuntimeEvent]) -> Vec<(Uuid, Option<RobotFaultState>)> {
        events
            .iter()
            .filter_map(|e| match e {
                RuntimeEvent::NavigationDropped { task_id, stop } => Some((*task_id, Some(*stop))),
                RuntimeEvent::NavigationCancelled { task_id } => Some((*task_id, None)),
                RuntimeEvent::NavigationCompleted { .. }
                | RuntimeEvent::NavigationFailed { .. }
                | RuntimeEvent::NavigationRefused { .. } => panic!("ended by {e:?}"),
                _ => None,
            })
            .collect()
    }

    /// However the runtime lets a path go short of its end, it holds neither the task
    /// nor the path after, and names the task exactly once: with the stop that ended
    /// it, or as cancelled where a cancel waited on it. Read off
    /// [`RobotRuntime::current_task`] alone, a path that came and went between two
    /// looks would never be known to be over.
    #[test]
    fn a_path_let_go_is_named_once_with_what_ended_it() {
        type End = fn(&mut RobotRuntime) -> Vec<RuntimeEvent>;
        let ways: [(&str, End, Option<RobotFaultState>); 7] = [
            (
                "an emergency stop",
                |rt| {
                    rt.emergency_stop();
                    rt.drain_events()
                },
                Some(RobotFaultState::EmergencyStop),
            ),
            (
                "a critical alarm of the safety loop",
                |rt| {
                    let mut alarms = ActiveAlarms::NONE;
                    alarms.raise(codes::BRAKE_ENGAGE_TIMEOUT);
                    rt.full_stop(&alarms);
                    rt.drain_events()
                },
                Some(RobotFaultState::Fault),
            ),
            (
                "an emergency the runtime finds in its own tick",
                |rt| {
                    rt.battery = 0.01;
                    rt.tick(20)
                },
                Some(RobotFaultState::EmergencyStop),
            ),
            (
                "a critical alarm first read in the tick",
                |rt| {
                    let mut alarms = ActiveAlarms::NONE;
                    alarms.raise(codes::BRAKE_ENGAGE_TIMEOUT);
                    let mut events = Vec::new();
                    rt.tick_into(20, MotionEnvelope::UNRESTRICTED, &alarms, |e| {
                        events.push(e);
                    });
                    events
                },
                Some(RobotFaultState::Fault),
            ),
            (
                "start-up asked for again",
                |rt| {
                    rt.initialize().unwrap();
                    rt.drain_events()
                },
                Some(RobotFaultState::None),
            ),
            (
                "an emergency stop on a cancel that slows the robot",
                |rt| {
                    rt.cancel_task();
                    rt.emergency_stop();
                    rt.drain_events()
                },
                None,
            ),
            (
                "an emergency in the tick on a cancel that slows the robot",
                |rt| {
                    rt.cancel_task();
                    rt.battery = 0.01;
                    rt.tick(20)
                },
                None,
            ),
        ];
        for (way, end, stop) in ways {
            let mut rt = make_runtime();
            let task = under_way(&mut rt, 0.3);
            rt.drain_events();
            let mut events = end(&mut rt);
            for _ in 0..5 {
                events.extend(rt.tick(20));
            }
            assert_eq!(endings(&events), [(task, stop)], "{way}");
            assert_eq!(rt.current_task(), None, "{way}");
            assert_eq!(rt.path_progress(), None, "{way}");
            assert_eq!(rt.run_state(), RobotRunState::Idle, "{way}");
            assert!(rt.current_velocity().is_stopped(), "{way}");
        }
    }

    /// A cancel that finds the robot on no task names the one last sent to start,
    /// taken or refused: whoever asks holds a task whose end it missed. Before any
    /// was sent there is none to name.
    #[test]
    fn a_cancel_on_no_task_names_the_one_last_sent_to_start() {
        let mut rt = make_runtime();
        rt.drain_events();
        rt.cancel_task();
        assert!(endings(&rt.drain_events()).is_empty(), "none sent yet");

        let task = under_way(&mut rt, 0.3);
        rt.emergency_stop();
        rt.drain_events();
        rt.cancel_task();
        assert_eq!(endings(&rt.drain_events()), [(task, None)]);

        let refused = TaskSpec::new(Uuid::new_v4(), "navigate");
        assert!(
            rt.start_navigation(&refused, vec![Waypoint::new(10.0, 0.0)])
                .is_err()
        );
        rt.drain_events();
        rt.cancel_task();
        assert_eq!(endings(&rt.drain_events()), [(refused.task_id, None)]);
    }

    /// Resets `rt` as the control loop does: the reset, then the first safety cycle
    /// sampled after it, raising `safety`.
    fn reset_under(rt: &mut RobotRuntime, safety: &ActiveAlarms) {
        rt.request_reset();
        rt.settle_reset(safety);
    }

    #[test]
    fn clear_estop_returns_to_idle() {
        let mut rt = make_runtime();
        rt.emergency_stop();
        reset_under(&mut rt, &ActiveAlarms::NONE);
        assert_eq!(rt.run_state(), RobotRunState::Idle);
        assert_eq!(rt.fault(), RobotFaultState::None);
    }

    /// A reset is taken whatever stands; a cause still there stops the robot again on
    /// the first cycle after it, and nothing in between shows it lowered.
    #[test]
    fn a_reset_is_taken_and_a_critical_battery_stops_the_robot_again() {
        let mut rt = make_runtime();
        rt.emergency_stop();
        rt.battery = 0.01; // below emergency threshold (0.03)
        rt.request_reset();
        assert_eq!(
            rt.fault(),
            RobotFaultState::EmergencyStop,
            "nothing lowers before the next safety cycle"
        );
        rt.settle_reset(&ActiveAlarms::NONE);
        assert_eq!(rt.fault(), RobotFaultState::EmergencyStop);
    }

    #[test]
    fn a_reset_under_an_emergency_the_safety_thread_still_reports_does_not_flap_the_axis() {
        let mut rt = make_runtime();
        let mut safety = ActiveAlarms::NONE;
        safety.raise(codes::CONTACTOR_AUX_FEEDBACK_MISMATCH);
        rt.tick_into(20, MotionEnvelope::default(), &safety, |_| {});
        assert_eq!(rt.fault(), RobotFaultState::EmergencyStop);
        let mut events = Vec::new();
        reset_under(&mut rt, &safety);
        rt.drain_events_into(|e| events.push(e));
        assert_eq!(rt.fault(), RobotFaultState::EmergencyStop);
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, RuntimeEvent::FaultChanged { .. })),
            "the latch never shows lowered: {events:?}"
        );
    }

    #[test]
    fn a_reset_with_no_reset_asked_changes_nothing() {
        let mut rt = make_runtime();
        rt.emergency_stop();
        rt.settle_reset(&ActiveAlarms::NONE);
        assert_eq!(rt.fault(), RobotFaultState::EmergencyStop);
    }

    /// Ticks `rt` once under `safety`.
    fn tick_under(rt: &mut RobotRuntime, safety: &[AlarmCode]) {
        let mut active = ActiveAlarms::NONE;
        for code in safety {
            active.raise(*code);
        }
        rt.tick_into(20, MotionEnvelope::default(), &active, |_| {});
    }

    /// A Critical cause is a part to replace: it faults the robot rather than
    /// emergency-stopping it, the fault outlives its cause, and a reset leaves it.
    #[test]
    fn a_critical_alarm_latches_a_fault_that_only_a_restart_clears() {
        let mut rt = make_runtime();
        tick_under(&mut rt, &[codes::BMS_INTERNAL_FAULT]);
        assert_eq!(rt.fault(), RobotFaultState::Fault);
        assert_eq!(rt.indicator_mode(), probe_device::IndicatorMode::Emergency);

        tick_under(&mut rt, &[]);
        assert_eq!(rt.fault(), RobotFaultState::Fault);
        assert!(rt.active_alarms().contains(codes::CRITICAL_FAULT));
        assert!(!rt.active_alarms().contains(codes::STOP_LATCHED));
        reset_under(&mut rt, &ActiveAlarms::NONE);
        assert_eq!(rt.fault(), RobotFaultState::Fault);
        tick_under(&mut rt, &[]);
        assert_eq!(rt.fault(), RobotFaultState::Fault);
        assert_eq!(rt.indicator_mode(), probe_device::IndicatorMode::Emergency);
    }

    /// An Emergency beside a Critical alarm is what people must know first; a reset
    /// once both causes are gone clears the emergency stop and leaves the fault.
    #[test]
    fn an_emergency_beside_a_critical_alarm_stops_first_and_a_reset_leaves_the_fault() {
        let mut rt = make_runtime();
        tick_under(
            &mut rt,
            &[codes::BMS_INTERNAL_FAULT, codes::INTERLOCK_ESTOP_INPUT],
        );
        assert_eq!(rt.fault(), RobotFaultState::EmergencyStop);

        tick_under(&mut rt, &[]);
        reset_under(&mut rt, &ActiveAlarms::NONE);
        assert_eq!(rt.fault(), RobotFaultState::Fault);
        tick_under(&mut rt, &[]);
        assert!(rt.active_alarms().contains(codes::CRITICAL_FAULT));
        assert!(!rt.active_alarms().contains(codes::STOP_LATCHED));
    }

    /// A button pressed on the robot counts until a reset there, let go or not; a stop
    /// software asked for is nobody's at the robot.
    #[test]
    fn what_stopped_the_robot_beside_software_is_known_until_a_reset() {
        let mut rt = make_runtime();
        tick_under(&mut rt, &[codes::ESTOP_REQUESTED]);
        assert_eq!(rt.fault(), RobotFaultState::EmergencyStop);
        for _ in 0..5 {
            tick_under(&mut rt, &[codes::ESTOP_REQUESTED]);
            assert_eq!(rt.stopped_by(), None);
        }
        for (code, cause) in [
            (codes::SAFETY_FIELD_OVERSPEED, StopCause::Fault),
            (codes::SAFETY_FIELD_HW_PROTECTIVE, StopCause::HwProtective),
            (codes::INTERLOCK_ESTOP_INPUT, StopCause::EstopInput),
        ] {
            tick_under(&mut rt, &[codes::ESTOP_REQUESTED, code]);
            tick_under(&mut rt, &[codes::ESTOP_REQUESTED]);
            assert_eq!(rt.stopped_by(), Some(cause));
        }
        reset_under(&mut rt, &ActiveAlarms::NONE);
        assert_eq!(rt.stopped_by(), None);
        tick_under(&mut rt, &[codes::BMS_INTERNAL_FAULT]);
        tick_under(&mut rt, &[]);
        reset_under(&mut rt, &ActiveAlarms::NONE);
        tick_under(&mut rt, &[]);
        assert_eq!(
            rt.stopped_by(),
            Some(StopCause::Fault),
            "for a restart to clear"
        );
    }

    /// A fault standing does not hide an emergency stop that comes after it.
    #[test]
    fn an_emergency_after_a_fault_raises_the_axis_to_an_emergency_stop() {
        let mut rt = make_runtime();
        tick_under(&mut rt, &[codes::CONTACTOR_WELD_DETECTED]);
        assert_eq!(rt.fault(), RobotFaultState::Fault);
        tick_under(&mut rt, &[codes::INTERLOCK_ESTOP_INPUT]);
        assert_eq!(rt.fault(), RobotFaultState::EmergencyStop);
    }

    /// The control loop's entry for the safety thread's alarms grades them the same.
    #[test]
    fn a_full_stop_from_the_safety_thread_faults_on_critical_alone() {
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(10.0, 0.0)])
            .unwrap();
        let mut alarms = ActiveAlarms::NONE;
        alarms.raise(codes::BRAKE_ENGAGE_TIMEOUT);
        rt.full_stop(&alarms);
        assert_eq!(rt.fault(), RobotFaultState::Fault);
        assert_eq!(rt.run_state(), RobotRunState::Idle);
        assert!(rt.current_velocity().is_stopped());

        alarms.raise(codes::INTERLOCK_ESTOP_INPUT);
        rt.full_stop(&alarms);
        assert_eq!(rt.fault(), RobotFaultState::EmergencyStop);
    }

    #[test]
    fn cancel_task_returns_to_idle() {
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(10.0, 0.0)])
            .unwrap();
        rt.tick(100);

        rt.cancel_task();
        for _ in 0..100 {
            if rt.run_state() == RobotRunState::Idle {
                break;
            }
            rt.tick(20);
        }
        assert_eq!(rt.run_state(), RobotRunState::Idle);
        assert!(rt.current_velocity().is_stopped());
    }

    /// Starts a path behind the robot and ticks until it turns on the spot toward
    /// it. Returns the task.
    fn turning(rt: &mut RobotRuntime) -> Uuid {
        let task_id = Uuid::new_v4();
        rt.start_navigation(
            &TaskSpec::new(task_id, "navigate"),
            vec![Waypoint::new(-10.0, 0.0)],
        )
        .unwrap();
        for _ in 0..100 {
            rt.tick(20);
            if rt.current_velocity().angular.abs() > 0.1 {
                return task_id;
            }
        }
        panic!("no turn on the spot");
    }

    /// How far, rad, the robot heads off the path behind it.
    fn off_behind(rt: &RobotRuntime) -> f64 {
        crate::kinematics::delta_theta(rt.odometry.theta(), std::f64::consts::PI).abs()
    }

    fn cancelled(events: &[RuntimeEvent], task: Uuid) -> bool {
        events
            .iter()
            .any(|e| matches!(e, RuntimeEvent::NavigationCancelled { task_id } if *task_id == task))
    }

    /// A cancel taken mid-turn finishes the turn where the robot stands, faced the
    /// way it turned for, then stands and names the task cancelled: stopped
    /// mid-turn, it would face along no link. See ADR-106.
    #[test]
    fn a_cancel_while_turning_on_the_spot_stands_once_the_turn_is_finished() {
        let mut rt = make_runtime();
        let task = turning(&mut rt);
        let (x, y) = (rt.odometry.x(), rt.odometry.y());

        rt.cancel_task();
        assert_eq!(rt.run_state(), RobotRunState::Navigating, "still turning");
        let mut ended = false;
        for _ in 0..500 {
            let events = rt.tick(20);
            if cancelled(&events, task) {
                ended = true;
                break;
            }
            assert!(
                rt.current_velocity().linear.abs() < 1e-9,
                "turns, drives nowhere"
            );
        }
        assert!(ended, "cancelled once the turn is over");
        assert_eq!(rt.run_state(), RobotRunState::Idle);
        assert!(rt.current_velocity().is_stopped());
        assert!(
            off_behind(&rt) <= crate::path_follower::LegTuning::default().align_rad + 1e-6,
            "faces the way it turned for, {} rad off",
            off_behind(&rt)
        );
        let moved = (rt.odometry.x() - x).hypot(rt.odometry.y() - y);
        assert!(moved < 1e-6, "stood where it turned, moved {moved} m");
    }

    /// Turned to manual mid-turn, the robot does not finish the turn: a cancel then, or
    /// one that waited for it, ends the task once the robot stands.
    #[test]
    fn a_cancel_of_a_turn_a_person_took_over_does_not_wait_for_it() {
        for cancelled_first in [true, false] {
            let mut rt = make_runtime();
            let task = turning(&mut rt);
            if cancelled_first {
                rt.cancel_task();
            }
            rt.set_mode(RobotModeState::Manual);
            for _ in 0..200 {
                rt.tick(20);
            }
            if !cancelled_first {
                assert_eq!(rt.current_task(), Some(task), "kept off automatic");
                rt.cancel_task();
                assert!(cancelled(&rt.tick(20), task) || rt.current_task().is_none());
            }
            assert_eq!(
                rt.current_task(),
                None,
                "cancelled first: {cancelled_first}"
            );
            assert_eq!(rt.run_state(), RobotRunState::Idle);
        }
    }

    /// Held by the fleet or by its own work mid-turn, the robot turns no further: a cancel
    /// then, or one that waited for the turn, ends the task once it stands. The fleet lets
    /// a robot it cancels go only once the cancel is answered.
    #[test]
    fn a_cancel_of_a_turn_held_up_does_not_wait_for_it() {
        for by_fleet in [true, false] {
            for cancelled_first in [true, false] {
                let told = format!("by the fleet: {by_fleet}, cancelled first: {cancelled_first}");
                let mut rt = make_runtime();
                let task = turning(&mut rt);
                if cancelled_first {
                    rt.cancel_task();
                }
                if by_fleet {
                    rt.set_held(true);
                } else {
                    rt.set_work_held(true);
                }
                let mut ended = false;
                for tick in 0..200 {
                    if tick == 100 && !cancelled_first {
                        assert_eq!(rt.current_task(), Some(task), "{told}");
                        rt.cancel_task();
                    }
                    ended |= cancelled(&rt.tick(20), task);
                }
                assert!(ended && rt.current_task().is_none(), "{told}");
                assert_eq!(rt.run_state(), RobotRunState::Idle, "{told}");
            }
        }
    }

    /// Carried off its path, the robot says so and stands; carried along it, it goes on
    /// from there after a warning. Put where a person says it is, it does neither until
    /// it is found.
    #[test]
    fn a_carried_robot_has_its_path_judged_from_where_it_is_found() {
        for (found_at, off_path) in [
            (Pose::new(5.0, 0.0, 0.0), false),
            (Pose::new(5.0, 9.0, 0.0), true),
        ] {
            let mut rt = make_runtime();
            let task = under_way(&mut rt, 0.5);
            rt.relocate(Pose::new(2.0, 30.0, 1.0), false);
            for _ in 0..200 {
                rt.tick(20);
            }
            assert!(rt.stands() && !rt.awaits_route(), "nothing is judged yet");
            assert_eq!(rt.current_task(), Some(task));
            let stood = (rt.x(), rt.y());

            rt.relocate(found_at, true);
            for _ in 0..200 {
                rt.tick(20);
            }
            assert_eq!(rt.awaits_route(), off_path, "from {stood:?}");
            assert_eq!(rt.current_task(), Some(task));
            let moved = (rt.x() - found_at.x).hypot(rt.y() - found_at.y);
            assert_eq!(moved > 0.1, !off_path, "moved {moved} m");
        }
    }

    /// A robot under way at `speed` m/s along a straight path, and its task.
    fn under_way(rt: &mut RobotRuntime, speed: f64) -> Uuid {
        let task_id = Uuid::new_v4();
        rt.start_navigation(
            &TaskSpec::new(task_id, "navigate"),
            vec![Waypoint::new(10.0, 0.0)],
        )
        .unwrap();
        for _ in 0..200 {
            rt.tick(20);
            if rt.current_velocity().linear > speed {
                break;
            }
        }
        assert!(rt.current_velocity().linear > speed, "under way");
        task_id
    }

    /// A cancel while the robot drives slows it to a stand at its drive profile's
    /// deceleration, on the way it drives, and names the task cancelled once it
    /// stands: a cancel is no stop, and a robot thrown to a stand at once would
    /// throw its load.
    #[test]
    fn a_cancel_while_driving_slows_the_robot_to_a_stand_at_its_deceleration() {
        let mut rt = make_runtime();
        let task_id = under_way(&mut rt, 0.6);
        let profile = crate::types::DriveProfile::for_method(DriveMethod::Straight);
        let decel = profile.linear_decel;
        let v0 = rt.current_velocity().linear;
        let (x0, y0) = (rt.odometry.x(), rt.odometry.y());

        rt.cancel_task();
        assert_eq!(rt.run_state(), RobotRunState::Navigating, "still slowing");
        let mut last = v0;
        let mut ended = false;
        for _ in 0..500 {
            let events = rt.tick(20);
            let v = rt.current_velocity().linear;
            // Below the profile's least speed the shaper stands the robot.
            let snapped = v == 0.0 && last <= profile.min_linear_speed + decel * 0.02;
            assert!(
                snapped || last - v <= decel * 0.02 * 1.01 + 1e-9,
                "slowed {} m/s in a tick, past {decel} m/s2",
                last - v
            );
            last = v;
            if cancelled(&events, task_id) {
                ended = true;
                break;
            }
        }
        assert!(ended, "cancelled once the robot stands");
        assert_eq!(rt.run_state(), RobotRunState::Idle);
        assert!(rt.current_velocity().is_stopped());
        let stopping = v0 * v0 / (2.0 * decel);
        let went = (rt.odometry.x() - x0).hypot(rt.odometry.y() - y0);
        assert!(
            went >= 0.9 * stopping && went <= stopping + v0 * 0.04,
            "stood {went} m on from {v0} m/s, {stopping} m expected"
        );
    }

    /// An emergency stop while a cancel slows the robot stops it at once, and the
    /// cancel ends with the stop.
    #[test]
    fn an_emergency_stop_while_a_cancel_slows_the_robot_stops_at_once() {
        let mut rt = make_runtime();
        let task_id = under_way(&mut rt, 0.6);
        rt.cancel_task();
        rt.tick(20);
        assert!(rt.current_velocity().linear > 0.3, "slowing");

        rt.emergency_stop();
        assert_eq!(rt.fault(), RobotFaultState::EmergencyStop);
        assert_eq!(rt.run_state(), RobotRunState::Idle);
        assert!(rt.current_velocity().is_stopped());
        assert!(cancelled(&rt.drain_events(), task_id));
    }

    /// An emergency stop is never put off for a turn a cancel waits on: the robot
    /// stops mid-turn, and the cancel ends with the stop.
    #[test]
    fn an_emergency_stop_while_a_cancel_waits_on_a_turn_stops_at_once() {
        let mut rt = make_runtime();
        let task = turning(&mut rt);
        rt.cancel_task();
        rt.tick(20);
        assert_eq!(rt.run_state(), RobotRunState::Navigating);

        rt.emergency_stop();
        assert_eq!(rt.fault(), RobotFaultState::EmergencyStop);
        assert_eq!(rt.run_state(), RobotRunState::Idle);
        assert!(rt.current_velocity().is_stopped());
        assert!(off_behind(&rt) > 0.1, "stopped mid-turn");
        assert!(cancelled(&rt.drain_events(), task));
    }

    /// A full stop a safety input raises while a cancel waits on a turn stops the
    /// robot where it stands, and the cancel ends with it.
    #[test]
    fn a_full_stop_alarm_while_a_cancel_waits_on_a_turn_ends_the_cancel() {
        let mut rt = make_runtime();
        let task = turning(&mut rt);
        rt.cancel_task();
        let mut estop = ActiveAlarms::NONE;
        estop.raise(codes::ESTOP_REQUESTED);
        let mut events = Vec::new();
        rt.tick_into(20, MotionEnvelope::UNRESTRICTED, &estop, |e| events.push(e));

        assert_eq!(rt.fault(), RobotFaultState::EmergencyStop);
        assert!(rt.current_velocity().is_stopped());
        assert!(off_behind(&rt) > 0.1, "stopped mid-turn");
        assert!(cancelled(&events, task));
        assert!(rt.path_follower.is_complete(), "no path left to take up");
    }

    /// A protective field that stops a turn a cancel waits on holds the robot, the
    /// cancel still waiting; once the field clears the robot finishes the turn and
    /// then stands. See ADR-079 Am.14.
    #[test]
    fn a_turn_a_protective_field_held_up_is_finished_before_the_cancel() {
        let mut rt = make_runtime();
        let task = turning(&mut rt);
        rt.cancel_task();
        let mut breach = ActiveAlarms::NONE;
        breach.raise(codes::SAFETY_FIELD_SW_PROTECTIVE);
        let mut events = Vec::new();
        for _ in 0..50 {
            rt.tick_into(20, MotionEnvelope::UNRESTRICTED, &breach, |e| {
                events.push(e);
            });
        }
        assert!(
            rt.current_velocity().is_stopped(),
            "the field stops the turn"
        );
        assert!(!cancelled(&events, task), "the cancel still waits");
        assert!(off_behind(&rt) > 0.1, "the turn is not over");

        let mut ended = false;
        for _ in 0..1000 {
            rt.tick_into(20, MotionEnvelope::UNRESTRICTED, &ActiveAlarms::NONE, |e| {
                events.push(e);
            });
            if cancelled(&events, task) {
                ended = true;
                break;
            }
        }
        assert!(ended);
        assert!(off_behind(&rt) <= crate::path_follower::LegTuning::default().align_rad + 1e-6);
    }

    /// A new path while a cancel waits on a turn ends the cancelled task and takes
    /// over.
    #[test]
    fn a_path_taking_over_ends_the_task_a_cancel_waits_on() {
        let mut rt = make_runtime();
        let task = turning(&mut rt);
        rt.cancel_task();

        let next = Uuid::new_v4();
        rt.start_navigation(
            &TaskSpec::new(next, "navigate"),
            vec![Waypoint::new(10.0, 0.0)],
        )
        .unwrap();
        assert!(cancelled(&rt.drain_events(), task));
        assert_eq!(rt.current_task_id, Some(next));
        assert_eq!(rt.run_state(), RobotRunState::Navigating);
    }

    /// A new path while a cancel slows the robot is refused: the robot still
    /// drives, and ending its task there would throw it to a stand. The cancel
    /// keeps slowing it and ends the task once it stands.
    #[test]
    fn a_path_while_a_cancel_slows_the_robot_is_refused_and_the_robot_keeps_slowing() {
        let mut rt = make_runtime();
        let task = under_way(&mut rt, 0.6);
        rt.cancel_task();
        rt.tick(20);
        let slowing = rt.current_velocity().linear;
        assert!(slowing > 0.3, "slowing");

        let next = Uuid::new_v4();
        let res = rt.start_navigation(
            &TaskSpec::new(next, "navigate"),
            vec![Waypoint::new(20.0, 0.0)],
        );
        assert!(
            matches!(res, Err(RobotError::NotDispatchable { .. })),
            "{res:?}"
        );
        assert!(
            !cancelled(&rt.drain_events(), task),
            "the cancel still waits"
        );
        assert_eq!(rt.current_task_id, Some(task));
        assert!((rt.current_velocity().linear - slowing).abs() < 1e-9);

        let mut ended = false;
        for _ in 0..500 {
            if cancelled(&rt.tick(20), task) {
                ended = true;
                break;
            }
        }
        assert!(ended, "cancelled once the robot stands");
        assert!(rt.current_velocity().is_stopped());
    }

    /// A path refused while a cancel waits on a turn leaves the cancel waiting:
    /// only a path the robot takes ends the cancelled task.
    #[test]
    fn a_refused_path_leaves_the_cancel_waiting_on_a_turn() {
        let mut rt = make_runtime();
        let task = turning(&mut rt);
        rt.cancel_task();

        let res = rt.start_navigation(&TaskSpec::new(Uuid::new_v4(), "navigate"), vec![]);
        assert!(matches!(res, Err(RobotError::NoWaypoints)), "{res:?}");
        assert!(
            !cancelled(&rt.drain_events(), task),
            "the cancel still waits"
        );
        assert_eq!(rt.current_task_id, Some(task));
        assert_eq!(rt.run_state(), RobotRunState::Navigating, "still turning");
    }

    #[test]
    fn battery_drains_over_time() {
        let mut rt = make_runtime();
        let initial = rt.battery();
        for _ in 0..100 {
            rt.tick(1000);
        }
        assert!(rt.battery() < initial);
    }

    #[test]
    fn critical_battery_triggers_estop() {
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(10.0, 0.0)])
            .unwrap();

        // Force battery to critical
        rt.battery = 0.01;
        let events = rt.tick(100);

        let has_alarm = events.iter().any(|e| {
            matches!(
                e,
                RuntimeEvent::AlarmRaised {
                    code: codes::BATTERY_SOC_EMERGENCY,
                    grade: AlarmGrade::Emergency
                }
            )
        });
        assert!(has_alarm);
        assert_eq!(rt.fault(), RobotFaultState::EmergencyStop);
    }

    #[test]
    fn warning_battery_decelerates() {
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(10.0, 0.0)])
            .unwrap();

        // Set battery to warning level (between warning 0.15 and danger 0.08)
        rt.battery = 0.12;
        let events = rt.tick(100);
        let has_warning = events.iter().any(|e| {
            matches!(
                e,
                RuntimeEvent::AlarmRaised {
                    code: codes::BATTERY_SOC_WARNING,
                    grade: AlarmGrade::Warning
                }
            )
        });
        assert!(has_warning);
        rt.tick(100);
        // Should still be navigating (not stopped)
        assert_eq!(rt.run_state(), RobotRunState::Navigating);
    }

    #[test]
    fn caution_battery_reduces_speed() {
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(10.0, 0.0)])
            .unwrap();

        // Set battery to caution level (between caution 0.20 and warning 0.15)
        rt.battery = 0.18;
        let events = rt.tick(100);
        let has_caution = events.iter().any(|e| {
            matches!(
                e,
                RuntimeEvent::AlarmRaised {
                    code: codes::BATTERY_SOC_CAUTION,
                    grade: AlarmGrade::Caution
                }
            )
        });
        assert!(has_caution);
        assert_eq!(rt.run_state(), RobotRunState::Navigating);
    }

    /// The speed a low pack leaves the robot is reported as the battery's, the derate
    /// and the alarm grade its charge raises multiplied as the robot drives by them,
    /// standing as well as driving.
    #[test]
    fn a_low_battery_reports_the_top_speed_it_leaves_the_robot() {
        use probe_fleet_interface::LimitSource;

        let speed = |rt: &RobotRuntime| {
            let report = rt.drive_overlay().onto(None).expect("a speed is reported");
            let limit = report
                .axes
                .get(probe_motion::drive_limits::Axis::Speed)
                .clone()
                .unwrap();
            (limit.value, limit.source)
        };
        let mut rt = make_runtime();
        let top = rt.shaper.profile().max_linear_speed;
        // The pack's derate below 20 %; the caution grade the charge raises slows by 0.8 too.
        let derated = MotionEnvelope::new(f64::INFINITY, f64::INFINITY, 0.8);
        rt.battery = 0.18;
        rt.tick_with_envelope(100, derated);
        let (standing, by) = speed(&rt);
        assert!(
            (standing - top * 0.8 * 0.8).abs() < 1e-9,
            "{standing} of {top}"
        );
        assert_eq!(by, LimitSource::Battery);

        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(10.0, 0.0)])
            .unwrap();
        rt.tick_with_envelope(100, derated);
        assert!((speed(&rt).0 - standing).abs() < 1e-9, "driving, the same");
    }

    /// The speed an alarm other than the battery's leaves the robot is reported as
    /// its alarm grade's, not as the battery's: a robot slowed by a lost IMU link
    /// does not read as slowed by its pack. Beside a low pack, the lower of the two
    /// takes the speed axis, and each is kept for its own source.
    #[test]
    fn an_alarm_other_than_the_battery_reports_its_own_speed() {
        use probe_fleet_interface::LimitSource;

        let speed = |rt: &RobotRuntime| {
            let report = rt.drive_overlay().onto(None).expect("a speed is reported");
            let limit = report
                .axes
                .get(probe_motion::drive_limits::Axis::Speed)
                .clone()
                .unwrap();
            (limit.value, limit.source)
        };
        let lowered = |grade: AlarmGrade, top: f64| {
            SafetyMonitor::speed_limit(Some(grade))
                .apply(&VelocityCommand::new(top, 0.0))
                .linear
        };
        let mut imu = ActiveAlarms::NONE;
        imu.raise(codes::IMU_COMM_LOSS);

        // A full pack: only the link's warning slows the robot.
        let mut rt = make_runtime();
        let top = rt.shaper.profile().max_linear_speed;
        rt.tick_into(100, MotionEnvelope::UNRESTRICTED, &imu, |_| {});
        let (value, by) = speed(&rt);
        assert!(
            (value - lowered(AlarmGrade::Warning, top)).abs() < 1e-9,
            "{value} of {top}"
        );
        assert_eq!(by, LimitSource::AlarmGrade);
        assert!(
            rt.drive_overlay().battery_speed_mps.is_infinite(),
            "the pack holds nothing"
        );

        // A low pack beside it: the battery keeps its own, the warning goes lower.
        let derated = MotionEnvelope::new(f64::INFINITY, f64::INFINITY, 0.8);
        rt.battery = 0.18;
        rt.tick_into(100, derated, &imu, |_| {});
        let overlay = rt.drive_overlay();
        let battery = lowered(AlarmGrade::Caution, top) * 0.8;
        let alarm = lowered(AlarmGrade::Warning, top) * 0.8;
        assert!((overlay.battery_speed_mps - battery).abs() < 1e-9);
        assert!((overlay.alarm_speed_mps - alarm).abs() < 1e-9);
        assert_eq!(
            speed(&rt),
            (overlay.alarm_speed_mps, LimitSource::AlarmGrade)
        );

        // The link back, the pack's own speed is the battery's again.
        rt.tick_into(100, derated, &ActiveAlarms::NONE, |_| {});
        let (value, by) = speed(&rt);
        assert!((value - battery).abs() < 1e-9, "{value} of {battery}");
        assert_eq!(by, LimitSource::Battery);
    }

    /// A full pack holds the robot no lower than its profile: no battery speed.
    #[test]
    fn a_full_battery_reports_no_speed_of_its_own() {
        let mut rt = make_runtime();
        rt.tick(100);
        assert!(rt.drive_overlay().battery_speed_mps.is_infinite());
    }

    // RATIONALE: `with_position` stores x/y bit-exact — getters must
    //            return the stored literal sentinels.
    #[allow(clippy::float_cmp)]
    #[test]
    fn config_builder() {
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION);
        let config = RobotRuntimeConfig::new(Uuid::new_v4(), caps)
            .with_kinematics(KinematicsModel::Differential, 0.6)
            .with_position(1.0, 2.0, 0.5)
            .with_velocity_limits(2.0, 1.5);
        let rt = RobotRuntime::new(config);
        assert_eq!(rt.x(), 1.0);
        assert_eq!(rt.y(), 2.0);
    }

    #[test]
    fn tick_zero_is_noop() {
        let mut rt = make_runtime();
        let events = rt.tick(0);
        assert!(events.is_empty());
    }

    // ── MotionEnvelope plumbing tests ─────────────

    #[test]
    fn tick_and_tick_with_envelope_unrestricted_match() {
        // Parity: tick() must be bit-identical to tick_with_envelope(UNRESTRICTED), so
        // callers of the delegate keep their exact trajectories.
        let run = |use_envelope: bool| -> Vec<(f64, f64, f64)> {
            let config = RobotRuntimeConfig::new(Uuid::nil(), Capabilities::new())
                .with_position(0.0, 0.0, 0.0);
            let mut rt = RobotRuntime::new(config);
            rt.initialize().unwrap();
            let task = TaskSpec::new(Uuid::nil(), "navigate");
            rt.start_navigation(&task, vec![Waypoint::new(3.0, 0.0)])
                .unwrap();
            let mut trail = Vec::new();
            for _ in 0..40 {
                if use_envelope {
                    let _ = rt.tick_with_envelope(100, MotionEnvelope::UNRESTRICTED);
                } else {
                    let _ = rt.tick(100);
                }
                trail.push((rt.x(), rt.y(), rt.current_velocity().linear));
            }
            trail
        };
        let a = run(false);
        let b = run(true);
        assert_eq!(
            a, b,
            "tick() and tick_with_envelope(UNRESTRICTED) must agree"
        );
    }

    #[test]
    fn start_path_hands_back_the_buffer_it_does_not_keep() {
        let mut rt = make_runtime();
        let first = vec![Waypoint::new(5.0, 0.0)];
        let (result, previous) = rt.start_path(Uuid::nil(), first);
        result.unwrap();
        assert_eq!(previous.capacity(), 0, "no path before the first");

        // Refused while navigating: the new path comes straight back.
        let second = vec![Waypoint::new(1.0, 0.0), Waypoint::new(2.0, 0.0)];
        let (result, refused) = rt.start_path(Uuid::nil(), second);
        assert!(result.is_err());
        assert_eq!(refused.len(), 2);

        // After the first path is cancelled, a new one takes over and the old
        // buffer comes back.
        rt.cancel_task();
        let (result, previous) = rt.start_path(Uuid::nil(), vec![Waypoint::new(3.0, 0.0)]);
        result.unwrap();
        assert!(previous.capacity() >= 1);
    }

    /// A release that reaches the runtime ahead of its path holds for that path
    /// from its start: the robot stands at the end of it, the path not done, and
    /// drives on once released further. A release for another path holds nothing.
    #[test]
    fn a_release_ahead_of_its_path_holds_from_the_path_start() {
        let mut rt = make_runtime();
        let path = Uuid::new_v4();
        let line = || vec![Waypoint::new(2.0, 0.0), Waypoint::new(4.0, 0.0)];
        rt.release_path(path, 1);
        rt.release_path(path, 0);
        let (result, _) = rt.start_path(path, line());
        result.unwrap();
        assert_eq!(rt.path_follower.released(), Some(1), "the larger held");
        for _ in 0..300 {
            let _ = rt.tick(100);
        }
        assert!(
            (rt.x() - 2.0).abs() < 0.2,
            "stands at the first: {}",
            rt.x()
        );
        assert_eq!(rt.run_state(), RobotRunState::Navigating, "not done");

        rt.release_path(path, 2);
        for _ in 0..300 {
            let _ = rt.tick(100);
        }
        assert!((rt.x() - 4.0).abs() < 0.2, "driven to the end: {}", rt.x());
        assert_eq!(rt.run_state(), RobotRunState::Idle);

        rt.release_path(Uuid::new_v4(), 1);
        let (result, _) = rt.start_path(Uuid::new_v4(), line());
        result.unwrap();
        assert_eq!(rt.path_follower.released(), None, "another path's release");
    }

    #[test]
    fn tick_into_hands_over_the_same_events_and_keeps_the_buffer() {
        let navigate = || {
            let mut rt = make_runtime();
            let task = TaskSpec::new(Uuid::nil(), "navigate");
            rt.start_navigation(&task, vec![Waypoint::new(0.5, 0.0)])
                .unwrap();
            rt
        };
        let mut collected = navigate();
        let mut streamed = navigate();
        let capacity = streamed.pending_events.capacity();
        for _ in 0..30 {
            let expected = collected.tick_with_envelope(100, MotionEnvelope::UNRESTRICTED);
            let mut got = Vec::new();
            streamed.tick_into(
                100,
                MotionEnvelope::UNRESTRICTED,
                &ActiveAlarms::NONE,
                |e| {
                    got.push(e);
                },
            );
            assert_eq!(format!("{got:?}"), format!("{expected:?}"));
        }
        assert!(
            collected
                .pending_events
                .capacity()
                .max(streamed.pending_events.capacity())
                <= capacity,
            "no tick grew the pending buffer"
        );
    }

    #[test]
    fn envelope_velocity_factor_limits_cruise_speed() {
        // factor = 0.3 must throttle the cruise speed even when the
        // planner issues its usual full-speed target. Sampled after
        // enough ticks for the ramp to settle.
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(50.0, 0.0)])
            .unwrap();

        let env = MotionEnvelope::new(f64::INFINITY, f64::INFINITY, 0.3);
        for _ in 0..60 {
            let _ = rt.tick_with_envelope(100, env);
        }
        let v = rt.current_velocity().linear;
        // max_linear = 1.5 × 0.3 = 0.45 m/s.
        assert!(
            v <= 0.45 + 1e-6,
            "cruise must respect envelope factor (0.45 m/s ceiling), got {v}",
        );
        assert!(v > 0.1, "must still make forward progress, got {v}");
    }

    #[test]
    fn envelope_accel_cap_slows_ramp_up() {
        // A tight accel cap must reduce how fast the runtime ramps from
        // rest compared to an unrestricted tick. Uses the first tick
        // after `start_navigation` so the ramp starts at 0.
        let accel_under = |env: MotionEnvelope| -> f64 {
            let mut rt = make_runtime();
            let task = TaskSpec::new(Uuid::new_v4(), "navigate");
            rt.start_navigation(&task, vec![Waypoint::new(50.0, 0.0)])
                .unwrap();
            rt.tick_with_envelope(100, env);
            rt.current_velocity().linear
        };
        let wide = accel_under(MotionEnvelope::UNRESTRICTED);
        let tight = accel_under(MotionEnvelope::new(0.1, f64::INFINITY, 1.0));
        assert!(
            tight < wide,
            "tight accel envelope must slow ramp-up (tight={tight}, wide={wide})",
        );
    }

    #[test]
    fn envelope_full_stop_freezes_navigation() {
        // FULL_STOP envelope must keep velocity at 0 even while the
        // planner asks for forward motion. Exercises the `shape_with_envelope`
        // integration path end-to-end.
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(10.0, 0.0)])
            .unwrap();

        for _ in 0..50 {
            let _ = rt.tick_with_envelope(100, MotionEnvelope::FULL_STOP);
        }
        assert!(
            rt.current_velocity().linear.abs() < 1e-6,
            "FULL_STOP envelope must hold velocity at 0, got {}",
            rt.current_velocity().linear,
        );
        assert!(
            rt.x().abs() < 0.05,
            "FULL_STOP envelope must stop progress, x={}",
            rt.x(),
        );
    }

    #[test]
    fn envelope_does_not_delay_emergency_stop() {
        // Even under an UNRESTRICTED envelope, an Emergency battery alarm
        // must snap the runtime into EmergencyStop without waiting on
        // any ramp. Regression guard for the envelope path: the alarm
        // short-circuit must not consult the envelope.
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(10.0, 0.0)])
            .unwrap();
        rt.tick_with_envelope(100, MotionEnvelope::UNRESTRICTED);

        // Drop battery below emergency threshold.
        rt.battery = 0.01;
        let events = rt.tick_with_envelope(100, MotionEnvelope::UNRESTRICTED);
        assert_eq!(rt.fault(), RobotFaultState::EmergencyStop);
        assert!(rt.current_velocity().is_stopped());
        let has_alarm = events.iter().any(|e| {
            matches!(
                e,
                RuntimeEvent::AlarmRaised {
                    grade: AlarmGrade::Emergency,
                    ..
                }
            )
        });
        assert!(has_alarm);
    }

    fn alarm_events(events: &[RuntimeEvent]) -> Vec<String> {
        events
            .iter()
            .filter(|e| {
                matches!(
                    e,
                    RuntimeEvent::AlarmRaised { .. } | RuntimeEvent::AlarmCleared { .. }
                )
            })
            .map(|e| format!("{e:?}"))
            .collect()
    }

    #[test]
    fn an_alarm_is_reported_once_while_it_stays_raised_and_once_when_it_clears() {
        let mut rt = make_runtime();
        rt.battery = 0.12;
        assert_eq!(alarm_events(&rt.tick(100)).len(), 1);
        for _ in 0..10 {
            assert!(
                alarm_events(&rt.tick(100)).is_empty(),
                "a held alarm repeats"
            );
        }
        rt.battery = 0.5;
        assert_eq!(
            alarm_events(&rt.tick(100)),
            vec!["AlarmCleared { code: BATTERY_SOC_WARNING }"]
        );
    }

    #[test]
    fn another_alarm_of_the_same_grade_is_reported_on_its_own() {
        let mut rt = make_runtime();
        let mut safety = ActiveAlarms::NONE;
        safety.raise(codes::BMS_CELL_OV_WARNING);
        let mut events = Vec::new();
        rt.tick_into(100, MotionEnvelope::UNRESTRICTED, &safety, |e| {
            events.push(e);
        });
        assert_eq!(alarm_events(&events).len(), 1);

        safety.raise(codes::BMS_CELL_UV_WARNING); // Warning as well
        events.clear();
        rt.tick_into(100, MotionEnvelope::UNRESTRICTED, &safety, |e| {
            events.push(e);
        });
        assert_eq!(
            alarm_events(&events),
            vec!["AlarmRaised { code: BMS_CELL_UV_WARNING, grade: Warning }"]
        );
    }

    #[test]
    fn a_model_override_changes_what_an_alarm_does() {
        let config = make_config().with_alarm_table(
            AlarmTable::catalog().with_grade(codes::BATTERY_SOC_WARNING, AlarmGrade::Emergency),
        );
        let mut rt = RobotRuntime::new(config);
        rt.initialize().unwrap();
        rt.battery = 0.12;
        rt.tick(100);
        assert_eq!(rt.fault(), RobotFaultState::EmergencyStop);
    }

    /// Drives `path` under `envelope` to its end, its last leg limited to 0.2 m/s:
    /// the fastest the robot went before that leg and on it, and where it ended.
    fn into_a_slow_last_leg(path: Vec<Waypoint>, envelope: MotionEnvelope) -> (f64, f64, f64) {
        let config = RobotRuntimeConfig::new(Uuid::nil(), Capabilities::new())
            .with_position(0.0, 0.0, 0.0)
            .with_start_warning(crate::StartWarningConfig {
                warning_ms: 0,
                ..crate::StartWarningConfig::default()
            });
        let mut rt = RobotRuntime::new(config);
        rt.initialize().unwrap();
        let slow_leg = path.len() - 1;
        let task = TaskSpec::new(Uuid::nil(), "navigate");
        rt.start_navigation(&task, path).unwrap();
        let (mut before, mut on) = (0.0f64, 0.0f64);
        for _ in 0..5_000 {
            rt.tick_into(20, envelope, &ActiveAlarms::NONE, |_| {});
            let v = rt.current_velocity().ground_speed();
            if rt.path_follower.leg_index() < slow_leg {
                before = before.max(v);
            } else {
                on = on.max(v);
            }
            if rt.run == RobotRunState::Idle {
                break;
            }
        }
        (before, on, rt.x())
    }

    fn slow(x: f64) -> Waypoint {
        Waypoint::new(x, 0.0).with_leg(crate::types::Leg {
            speed_limit: Some(0.2),
            ..crate::types::Leg::FREE
        })
    }

    /// A leg its link limits is driven at the limit from where it begins: the robot
    /// slows ahead of it at the rate its velocity shaper slows down, and drives the
    /// leg before at speed.
    #[test]
    fn a_leg_with_a_speed_limit_is_driven_at_it_from_where_it_begins() {
        let (before, on, x) = into_a_slow_last_leg(
            vec![Waypoint::new(4.0, 0.0), slow(6.0)],
            MotionEnvelope::UNRESTRICTED,
        );
        assert!(before > 0.8, "the leg before at speed: {before}");
        assert!(on <= 0.2 + 1e-9, "the limited leg: {on}");
        assert!(x > 5.8, "reached the end: {x}");
    }

    /// A short leg between does not leave the robot too little room to slow into a
    /// slow leg past it: it slows over both.
    #[test]
    fn a_slow_leg_past_a_short_one_is_driven_at_its_limit_from_where_it_begins() {
        let reach = |x: f64| Waypoint {
            arrival_m: Some(1.5),
            ..Waypoint::new(x, 0.0)
        };
        let (before, on, x) = into_a_slow_last_leg(
            vec![reach(10.0), reach(10.5), slow(20.0)],
            MotionEnvelope::UNRESTRICTED,
        );
        assert!(before > 1.2, "the legs before at speed: {before}");
        assert!(on <= 0.2 + 1e-9, "the limited leg: {on}");
        assert!(x > 19.8, "reached the end: {x}");
    }

    /// The pack's regenerative braking limit slows the robot down more gently than
    /// its profile: a slow leg ahead is slowed into from farther back, at the rate
    /// the shaper slows down under it.
    #[test]
    fn a_slow_leg_ahead_is_slowed_into_at_the_rate_the_pack_allows() {
        let regen = MotionEnvelope::new_with_regen(f64::INFINITY, f64::INFINITY, 1.0, 0.1);
        let path = || vec![Waypoint::new(10.0, 0.0), slow(12.0)];
        let (before, on, x) = into_a_slow_last_leg(path(), regen);
        assert!(before > 0.8, "the leg before at speed: {before}");
        assert!(on <= 0.2 + 1e-9, "the limited leg: {on}");
        assert!(x > 11.8, "reached the end: {x}");
        let (_, on, _) = into_a_slow_last_leg(path(), MotionEnvelope::UNRESTRICTED);
        assert!(on <= 0.2 + 1e-9, "unrestricted: {on}");
    }

    /// A slow leg after a node the robot turns at is slowed into as well: the robot
    /// takes the next leg once it is within the node's arrival radius, still moving,
    /// so the stop it means to make there does not bound how fast it enters the leg.
    #[test]
    fn a_slow_leg_after_a_turn_is_entered_at_its_limit() {
        let tangent = |limit| crate::types::Leg {
            attitude: crate::types::Attitude::Tangent { offset: 0.0 },
            turn_at_start: true,
            speed_limit: limit,
            ..crate::types::Leg::FREE
        };
        let (before, on, _) = into_a_slow_last_leg(
            vec![
                Waypoint::new(10.0, 0.0).with_leg(tangent(None)),
                Waypoint::new(10.0, 2.0).with_leg(tangent(Some(0.01))),
            ],
            MotionEnvelope::UNRESTRICTED,
        );
        assert!(before > 0.8, "the leg before at speed: {before}");
        assert!(on <= 0.01 + 1e-9, "the limited leg: {on}");
    }

    /// As [`a_slow_leg_after_a_turn_is_entered_at_its_limit`], with the turn a leg
    /// ahead past a smooth join and both nodes taken 1.5 m short: the slow leg is
    /// read from the turn ahead, before the short leg to it is the current one.
    #[test]
    fn a_slow_leg_after_a_turn_ahead_is_entered_at_its_limit() {
        let tangent = |limit| crate::types::Leg {
            attitude: crate::types::Attitude::Tangent { offset: 0.0 },
            turn_at_start: true,
            speed_limit: limit,
            ..crate::types::Leg::FREE
        };
        let reach = |x| Waypoint {
            arrival_m: Some(1.5),
            ..Waypoint::new(x, 0.0).with_leg(tangent(None))
        };
        let (before, on, _) = into_a_slow_last_leg(
            vec![
                reach(10.0),
                reach(10.5),
                Waypoint::new(10.5, 2.0).with_leg(tangent(Some(0.01))),
            ],
            MotionEnvelope::UNRESTRICTED,
        );
        assert!(before > 0.8, "the legs before at speed: {before}");
        assert!(on <= 0.01 + 1e-9, "the limited leg: {on}");
    }

    /// A straight leg, a quarter circle and a straight leg meeting along their
    /// tangents are driven through without stopping: the bend at the speed its
    /// curvature allows under the lateral acceleration in force, the model's or the
    /// envelope's where narrower, and under the turn rate; each join, where the
    /// curvature steps, turned into ahead of it so the robot stays within the join
    /// offset of the drawn path the whole way.
    #[test]
    fn a_bend_is_driven_through_at_the_lateral_acceleration_allowed() {
        use crate::types::{Attitude, Leg};
        let along = Leg {
            attitude: Attitude::Tangent { offset: 0.0 },
            turn_at_start: false,
            ..Leg::FREE
        };
        let tuning = crate::path_follower::LegTuning {
            curve_lateral_accel: Some(0.5),
            ..crate::path_follower::LegTuning::default()
        };
        let narrow = MotionEnvelope::UNRESTRICTED.with_lateral_accel(0.2);
        for radius in [2.0_f64, 0.5] {
            for (envelope, lateral) in [(MotionEnvelope::UNRESTRICTED, 0.5_f64), (narrow, 0.2)] {
                let case = format!("radius {radius}, {lateral} m/s²");
                let arc =
                    probe_math::nurbs::Nurbs::arc([2.0, 0.0], 0.0, [2.0 + radius, radius]).unwrap();
                let path = vec![
                    Waypoint::new(2.0, 0.0).with_leg(Leg {
                        turn_at_start: true,
                        ..along
                    }),
                    Waypoint::new(2.0 + radius, radius)
                        .with_leg(along)
                        .with_curve(crate::curve::LegCurve::new(arc).unwrap()),
                    Waypoint::new(2.0 + radius, radius + 2.0).with_leg(along),
                ];
                let config = RobotRuntimeConfig::new(Uuid::nil(), Capabilities::new())
                    .with_position(0.0, 0.0, 0.0)
                    .with_leg_tuning(tuning)
                    .with_start_warning(crate::StartWarningConfig {
                        warning_ms: 0,
                        ..crate::StartWarningConfig::default()
                    });
                let mut rt = RobotRuntime::new(config);
                rt.initialize().unwrap();
                rt.start_navigation(&TaskSpec::new(Uuid::nil(), "navigate"), path)
                    .unwrap();
                let curvature = radius.recip();
                // The lateral limit, and the share of the shaper's turn rate a bend
                // may take.
                let turn = crate::path_follower::TURN_HEADROOM
                    * rt.shaper
                        .turning_speed(envelope)
                        .min(rt.path_follower.max_angular);
                let bend_top = (lateral / curvature).sqrt().min(turn / curvature);
                let (mut on_bend, mut worst, mut slowest) = (0, 0.0f64, f64::INFINITY);
                for tick in 0..5_000 {
                    rt.tick_into(20, envelope, &ActiveAlarms::NONE, |_| {});
                    let v = rt.current_velocity().ground_speed();
                    let (x, y) = (rt.x(), rt.y());
                    // Off the drawn path: the line before the bend, the bend, the
                    // line after it.
                    let off = if x < 2.0 {
                        y.abs()
                    } else if y < radius {
                        ((x - 2.0).hypot(y - radius) - radius).abs()
                    } else {
                        (x - 2.0 - radius).abs()
                    };
                    worst = worst.max(off);
                    if x >= 2.0 && y <= radius {
                        on_bend += 1;
                        assert!(v <= bend_top + 1e-6, "{case}: {v} at ({x}, {y})");
                    }
                    if tick > 50 && (x - 2.0 - radius).hypot(y - radius - 2.0) > 1.0 {
                        slowest = slowest.min(v);
                    }
                    if rt.run == RobotRunState::Idle {
                        break;
                    }
                }
                assert_eq!(rt.run, RobotRunState::Idle, "{case}: ended");
                let end = (rt.x() - 2.0 - radius).hypot(rt.y() - radius - 2.0);
                assert!(
                    end < 0.2,
                    "{case}: at the end, not ({}, {})",
                    rt.x(),
                    rt.y()
                );
                assert!(on_bend > 20, "{case}: drove the bend");
                assert!(
                    worst <= tuning.join_offset_m + 0.005,
                    "{case}: off the path by {worst}"
                );
                assert!(
                    slowest > 0.8 * bend_top.min(1.0),
                    "{case}: never stopped on the way: {slowest}"
                );
            }
        }
    }

    /// Drives a robot that slows down at `decel` and whose turn rate changes at
    /// `turn_rate` from 10 m short of a quarter circle of `radius`, round it and
    /// 6 m on, at a lateral acceleration of `lateral` m/s² and turning at most
    /// `top_turn` rad/s, turning round it or, a mecanum robot, `sliding` round it
    /// with one heading: how far off the drawn path it ran at worst (m), and the
    /// fastest its turn changed with its speed round the bend, `k·|v̇|`
    /// (rad/s²).
    fn round_a_bend_from_speed(
        radius: f64,
        lateral: f64,
        rates: (f64, f64),
        top_turn: f64,
        sliding: bool,
    ) -> (f64, f64) {
        let (worst, steepest, end) =
            round_a_bend_through(radius, lateral, rates, top_turn, sliding, None, 20);
        assert_eq!(end, PathEnd::Done, "radius {radius}: ended");
        (worst, steepest)
    }

    /// How a path a test drove ended.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum PathEnd {
        Done,
        Failed,
        Unfinished,
    }

    /// [`round_a_bend_from_speed`] on the wheels `lagging` builds, or on the
    /// virtual drive without it, ticking every `period_ms`. The robot is followed
    /// until its wheels stand, past the path's end too, and how the path ended is
    /// returned instead of checked.
    fn round_a_bend_through(
        radius: f64,
        lateral: f64,
        (decel, turn_rate): (f64, f64),
        top_turn: f64,
        sliding: bool,
        lagging: Option<TestDrive>,
        period_ms: u32,
    ) -> (f64, f64, PathEnd) {
        use crate::types::{Attitude, DriveMethod, DriveProfile, Leg};
        let along = Leg {
            attitude: if sliding {
                Attitude::Fixed { heading: 0.0 }
            } else {
                Attitude::Tangent { offset: 0.0 }
            },
            turn_at_start: false,
            ..Leg::FREE
        };
        let kinematics = if sliding {
            KinematicsModel::Mecanum
        } else {
            KinematicsModel::Differential
        };
        let tuning = crate::path_follower::LegTuning {
            curve_lateral_accel: Some(lateral),
            ..crate::path_follower::LegTuning::default()
        };
        let arc = probe_math::nurbs::Nurbs::arc([2.0, 0.0], 0.0, [2.0 + radius, radius]).unwrap();
        let path = vec![
            Waypoint::new(2.0, 0.0).with_leg(Leg {
                turn_at_start: true,
                ..along
            }),
            Waypoint::new(2.0 + radius, radius)
                .with_leg(along)
                .with_curve(crate::curve::LegCurve::new(arc).unwrap()),
            Waypoint::new(2.0 + radius, radius + 6.0).with_leg(along),
        ];
        let config = RobotRuntimeConfig::new(Uuid::nil(), Capabilities::new())
            .with_kinematics(kinematics, 0.5)
            .with_position(-8.0, 0.0, 0.0)
            .with_velocity_limits(1.5, top_turn)
            .with_leg_tuning(tuning)
            .with_start_warning(crate::StartWarningConfig {
                warning_ms: 0,
                ..crate::StartWarningConfig::default()
            });
        let mut rt = RobotRuntime::new(config);
        let mut profile = DriveProfile::for_method(DriveMethod::Straight);
        profile.linear_decel = decel;
        profile.angular_accel = turn_rate;
        profile.angular_decel = turn_rate;
        profile.max_angular_speed = top_turn;
        rt.shaper.set_profile(profile);
        if let Some(drive) = lagging {
            rt.set_drive(drive.build(kinematics));
        }
        rt.initialize().unwrap();
        rt.start_navigation(&TaskSpec::new(Uuid::nil(), "navigate"), path)
            .unwrap();
        let (mut worst, mut steepest) = (0.0f64, 0.0f64);
        let mut speed = 0.0;
        let mut end = PathEnd::Unfinished;
        let dt = f64::from(period_ms) / 1000.0;
        for _ in 0..200_000 / period_ms {
            rt.tick_into(
                u64::from(period_ms),
                MotionEnvelope::UNRESTRICTED,
                &ActiveAlarms::NONE,
                |e| match e {
                    RuntimeEvent::NavigationCompleted { .. } => end = PathEnd::Done,
                    RuntimeEvent::NavigationFailed { .. } => end = PathEnd::Failed,
                    _ => {}
                },
            );
            let (x, y) = (rt.x(), rt.y());
            let on_bend = x >= 2.0 && y < radius;
            let off = if x < 2.0 {
                y.abs()
            } else if on_bend {
                ((x - 2.0).hypot(y - radius) - radius).abs()
            } else {
                (x - 2.0 - radius).abs()
            };
            worst = worst.max(off);
            let now = rt.current_velocity().ground_speed();
            if on_bend {
                steepest = steepest.max((now - speed).abs() / dt / radius);
            }
            speed = now;
            if rt.run == RobotRunState::Idle && rt.measured_velocity().speed() < 1e-6 {
                break;
            }
        }
        (worst, steepest, end)
    }

    /// A robot that comes up to a bend at speed slows into it, turns round it and
    /// out of it within the join offset of the drawn path, whatever its radius,
    /// how fast the robot slows down, how fast its turn rate may change and how
    /// fast it may turn, and on a bend fast enough to take a differential drive's
    /// outer wheel to its top speed too: a bend driven faster than that wheel
    /// allows is turned tighter than drawn, the drive keeping its turn. Round
    /// the bend its turn `ω = v·k` changes by `k·v̇` as its speed does, so its speed
    /// changes there no faster than its turn can follow: slowed into a join or
    /// the bend's own limit at the rate the bend allows, from as far back as that
    /// takes, and sped up from it no faster. A robot slowing at its full rate
    /// round a bend, or entering a join faster than it may, would fall behind on
    /// its turn and run off the path by several times the offset.
    #[test]
    fn a_bend_come_up_to_at_speed_is_driven_within_the_join_offset() {
        let offset = crate::path_follower::LegTuning::default().join_offset_m;
        for radius in [0.5_f64, 1.0, 2.0, 3.0] {
            for lateral in [0.5_f64, 2.0] {
                for decel in [0.5_f64, 1.2, 3.0] {
                    for turn_rate in [0.2_f64, 0.6, 1.5] {
                        for top_turn in [0.8_f64, 3.0] {
                            let case = format!(
                                "radius {radius}, lateral {lateral}, slowing {decel}, turning {turn_rate} up to {top_turn}"
                            );
                            let (worst, steepest) = round_a_bend_from_speed(
                                radius,
                                lateral,
                                (decel, turn_rate),
                                top_turn,
                                false,
                            );
                            assert!(worst <= offset, "{case}: off the path by {worst}");
                            assert!(
                                steepest <= turn_rate + 1e-6,
                                "{case}: the turn changed with the speed at {steepest}"
                            );
                        }
                    }
                }
            }
        }
    }

    /// A robot that slides round a bend with one heading turns its velocity with
    /// no turn of its own, by `v²·k`, which its drive's acceleration bounds: it
    /// drives the bend no faster than that allows, whatever lateral acceleration
    /// the model drives its curves at, and keeps to the join offset of the path:
    /// out of a bend as tight as 0.5 m too, where it takes the line after a little
    /// before the join and slides on along the rest of the bend.
    #[test]
    fn a_robot_sliding_round_a_bend_keeps_to_what_its_drive_can_turn_its_velocity_by() {
        let offset = crate::path_follower::LegTuning::default().join_offset_m;
        for radius in [0.5_f64, 1.0, 2.0, 3.0] {
            for lateral in [0.5_f64, 2.0] {
                for decel in [0.5_f64, 1.2, 3.0] {
                    let case = format!("radius {radius}, lateral {lateral}, slowing {decel}");
                    let (worst, _) =
                        round_a_bend_from_speed(radius, lateral, (decel, 1.5), 3.0, true);
                    assert!(worst <= offset, "{case}: off the path by {worst}");
                }
            }
        }
    }

    /// A drive the runtime's tested numbers are measured on: wheel speeds that
    /// lag their targets by `tau` (s) and deliver `ratio` of them, as
    /// [`LaggingDrive`](crate::drive::LaggingDrive) does, each target reaching
    /// the wheels a tick `late` if so.
    #[derive(Clone, Copy, Debug)]
    struct TestDrive {
        tau: f64,
        ratio: f64,
        late: bool,
    }

    impl TestDrive {
        const fn lag(tau: f64, ratio: f64) -> Self {
            Self {
                tau,
                ratio,
                late: false,
            }
        }

        const fn late(ratio: f64) -> Self {
            Self {
                tau: 0.0,
                ratio,
                late: true,
            }
        }

        fn build(self, model: KinematicsModel) -> Box<dyn WheelDrive> {
            let drive = crate::drive::LaggingDrive::new(
                model,
                crate::motor::DEFAULT_MAX_STEER_RAD,
                self.tau,
                self.ratio,
            );
            if self.late {
                Box::new(OneTickLate {
                    pending: crate::drive::standing(model),
                    drive,
                })
            } else {
                Box::new(drive)
            }
        }
    }

    /// A drive whose targets reach its wheels a tick after they were given, as
    /// over a bus that carries each in the next cycle.
    #[derive(Debug)]
    struct OneTickLate {
        drive: crate::drive::LaggingDrive,
        pending: WheelVelocities,
    }

    impl WheelDrive for OneTickLate {
        fn drive(&mut self, target: &WheelVelocities, dt: f64) -> WheelVelocities {
            let due = std::mem::replace(&mut self.pending, *target);
            self.drive.drive(&due, dt)
        }

        fn feedback(&self) -> WheelVelocities {
            self.drive.feedback()
        }
    }

    /// The control periods the runtime's numbers are measured at, ms: a
    /// real-time Linux robot, the least a Windows one keeps, the usual, a slow
    /// model.
    const PERIODS: [u32; 4] = [5, 10, 20, 40];

    /// The drives the runtime's tested numbers are measured on at a control
    /// period of `period` (s), the virtual drive first: one late is a target
    /// reaching the wheels a period after it was given, one lagging a first-order
    /// lag of a period. The ratio is synthetic: no drive's measurements stand
    /// behind it.
    const fn drives(period: f64) -> [(&'static str, Option<TestDrive>); 6] {
        [
            ("virtual", None),
            ("ratio 0.97", Some(TestDrive::lag(0.0, 0.97))),
            ("a period late", Some(TestDrive::late(1.0))),
            ("a period late + 0.97", Some(TestDrive::late(0.97))),
            ("lag of a period", Some(TestDrive::lag(period, 1.0))),
            ("lag of a period + 0.97", Some(TestDrive::lag(period, 0.97))),
        ]
    }

    /// The bend of [`a_bend_is_driven_through_at_the_lateral_acceleration_allowed`]
    /// of `radius` under `envelope`, on the wheels `lagging` builds, ticking
    /// every `period_ms`: how far off the path the robot ran at worst until its
    /// wheels stood (m), and how the path ended.
    fn a_bend_at_lateral_through(
        radius: f64,
        envelope: MotionEnvelope,
        lagging: Option<TestDrive>,
        period_ms: u32,
    ) -> (f64, PathEnd) {
        use crate::types::{Attitude, Leg};
        let along = Leg {
            attitude: Attitude::Tangent { offset: 0.0 },
            turn_at_start: false,
            ..Leg::FREE
        };
        let arc = probe_math::nurbs::Nurbs::arc([2.0, 0.0], 0.0, [2.0 + radius, radius]).unwrap();
        let path = vec![
            Waypoint::new(2.0, 0.0).with_leg(Leg {
                turn_at_start: true,
                ..along
            }),
            Waypoint::new(2.0 + radius, radius)
                .with_leg(along)
                .with_curve(crate::curve::LegCurve::new(arc).unwrap()),
            Waypoint::new(2.0 + radius, radius + 2.0).with_leg(along),
        ];
        let config = RobotRuntimeConfig::new(Uuid::nil(), Capabilities::new())
            .with_leg_tuning(crate::path_follower::LegTuning {
                curve_lateral_accel: Some(0.5),
                ..crate::path_follower::LegTuning::default()
            })
            .with_start_warning(crate::StartWarningConfig {
                warning_ms: 0,
                ..crate::StartWarningConfig::default()
            });
        let mut rt = RobotRuntime::new(config);
        if let Some(drive) = lagging {
            rt.set_drive(drive.build(KinematicsModel::Differential));
        }
        rt.initialize().unwrap();
        rt.start_navigation(&TaskSpec::new(Uuid::nil(), "navigate"), path)
            .unwrap();
        let mut worst = 0.0f64;
        let mut end = PathEnd::Unfinished;
        for _ in 0..100_000 / period_ms {
            rt.tick_into(
                u64::from(period_ms),
                envelope,
                &ActiveAlarms::NONE,
                |e| match e {
                    RuntimeEvent::NavigationCompleted { .. } => end = PathEnd::Done,
                    RuntimeEvent::NavigationFailed { .. } => end = PathEnd::Failed,
                    _ => {}
                },
            );
            let (x, y) = (rt.x(), rt.y());
            let off = if x < 2.0 {
                y.abs()
            } else if y < radius {
                ((x - 2.0).hypot(y - radius) - radius).abs()
            } else {
                (x - 2.0 - radius).abs()
            };
            worst = worst.max(off);
            if rt.run == RobotRunState::Idle && rt.measured_velocity().speed() < 1e-6 {
                break;
            }
        }
        (worst, end)
    }

    /// [`into_a_slow_last_leg`] on the wheels `lagging` builds, ticking every
    /// `period_ms`, from `behind` (m) short of the origin: the fastest the robot
    /// moved on the last leg by its odometry (m/s), and how the path ended.
    fn into_a_slow_last_leg_through(
        path: Vec<Waypoint>,
        lagging: Option<TestDrive>,
        period_ms: u32,
        behind: f64,
    ) -> (f64, PathEnd) {
        let config = RobotRuntimeConfig::new(Uuid::nil(), Capabilities::new())
            .with_position(-behind, 0.0, 0.0)
            .with_start_warning(crate::StartWarningConfig {
                warning_ms: 0,
                ..crate::StartWarningConfig::default()
            });
        let mut rt = RobotRuntime::new(config);
        if let Some(drive) = lagging {
            rt.set_drive(drive.build(KinematicsModel::Differential));
        }
        rt.initialize().unwrap();
        let slow_leg = path.len() - 1;
        rt.start_navigation(&TaskSpec::new(Uuid::nil(), "navigate"), path)
            .unwrap();
        let mut on = 0.0f64;
        let mut end = PathEnd::Unfinished;
        for _ in 0..100_000 / period_ms {
            rt.tick_into(
                u64::from(period_ms),
                MotionEnvelope::UNRESTRICTED,
                &ActiveAlarms::NONE,
                |e| match e {
                    RuntimeEvent::NavigationCompleted { .. } => end = PathEnd::Done,
                    RuntimeEvent::NavigationFailed { .. } => end = PathEnd::Failed,
                    _ => {}
                },
            );
            if rt.run == RobotRunState::Navigating && rt.path_follower.leg_index() >= slow_leg {
                on = on.max(rt.measured_velocity().speed());
            }
            if rt.run == RobotRunState::Idle {
                break;
            }
        }
        (on, end)
    }

    /// The worst of `runs` (m) in mm against `limit` (m), with how many went over
    /// it or did not end.
    fn worst_of(runs: &[(f64, PathEnd)], limit: f64) -> String {
        let worst = runs.iter().map(|(w, _)| *w).fold(0.0, f64::max);
        let over = runs
            .iter()
            .filter(|(w, end)| *w > limit || *end != PathEnd::Done)
            .count();
        let failed = runs.iter().filter(|(_, end)| *end != PathEnd::Done).count();
        let failed = if failed == 0 {
            String::new()
        } else {
            format!(" · {failed} not done")
        };
        format!("{:.2} ({over}/{} over{failed})", worst * 1e3, runs.len())
    }

    /// The bend rows of [`lagging_drive_table`] on `lagging` wheels every
    /// `period_ms`.
    fn bend_cells(lagging: Option<TestDrive>, period_ms: u32) -> Vec<String> {
        let offset = crate::path_follower::LegTuning::default().join_offset_m;
        let narrow = MotionEnvelope::UNRESTRICTED.with_lateral_accel(0.2);
        let mut runs = Vec::new();
        for radius in [2.0, 0.5] {
            for envelope in [MotionEnvelope::UNRESTRICTED, narrow] {
                runs.push(a_bend_at_lateral_through(
                    radius, envelope, lagging, period_ms,
                ));
            }
        }
        let mut cells = vec![worst_of(&runs, offset + 0.005)];

        // How many runs went over, by each value of radius, lateral acceleration,
        // slowing, turn rate and top turn in turn.
        let mut over_by = [[0usize; 4]; 5];
        let (mut runs, mut steep) = (Vec::new(), 0);
        for (ri, radius) in [0.5, 1.0, 2.0, 3.0].into_iter().enumerate() {
            for (li, lateral) in [0.5, 2.0].into_iter().enumerate() {
                for (di, decel) in [0.5, 1.2, 3.0].into_iter().enumerate() {
                    for (ti, turn_rate) in [0.2, 0.6, 1.5].into_iter().enumerate() {
                        for (si, top_turn) in [0.8, 3.0].into_iter().enumerate() {
                            let (worst, steepest, end) = round_a_bend_through(
                                radius,
                                lateral,
                                (decel, turn_rate),
                                top_turn,
                                false,
                                lagging,
                                period_ms,
                            );
                            runs.push((worst, end));
                            steep += usize::from(steepest > turn_rate + 1e-6);
                            if worst > offset || end != PathEnd::Done {
                                for (axis, at) in [ri, li, di, ti, si].into_iter().enumerate() {
                                    over_by[axis][at] += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
        cells.push(worst_of(&runs, offset));
        cells.push(format!("{steep}/{} over", runs.len()));
        let [radii, laterals, slowings, rates, tops] = over_by;
        cells.push(format!(
            "r {}/{}/{}/{} · lat {}/{} · slow {}/{}/{} · rate {}/{}/{} · top {}/{}",
            radii[0],
            radii[1],
            radii[2],
            radii[3],
            laterals[0],
            laterals[1],
            slowings[0],
            slowings[1],
            slowings[2],
            rates[0],
            rates[1],
            rates[2],
            tops[0],
            tops[1]
        ));

        let mut runs = Vec::new();
        for radius in [0.5, 1.0, 2.0, 3.0] {
            for lateral in [0.5, 2.0] {
                for decel in [0.5, 1.2, 3.0] {
                    let (worst, _, end) = round_a_bend_through(
                        radius,
                        lateral,
                        (decel, 1.5),
                        3.0,
                        true,
                        lagging,
                        period_ms,
                    );
                    runs.push((worst, end));
                }
            }
        }
        cells.push(worst_of(&runs, offset));
        cells
    }

    /// The slow-leg rows of [`lagging_drive_table`] on `lagging` wheels every
    /// `period_ms`.
    fn slow_leg_cells(lagging: Option<TestDrive>, period_ms: u32) -> Vec<String> {
        let tangent = |limit| crate::types::Leg {
            attitude: crate::types::Attitude::Tangent { offset: 0.0 },
            turn_at_start: true,
            speed_limit: limit,
            ..crate::types::Leg::FREE
        };
        let reach = |x, leg| Waypoint {
            arrival_m: Some(1.5),
            ..Waypoint::new(x, 0.0).with_leg(leg)
        };
        let legs = [
            (vec![Waypoint::new(4.0, 0.0), slow(6.0)], 0.2),
            (
                vec![
                    reach(10.0, crate::types::Leg::FREE),
                    reach(10.5, crate::types::Leg::FREE),
                    slow(20.0),
                ],
                0.2,
            ),
            (
                vec![
                    Waypoint::new(10.0, 0.0).with_leg(tangent(None)),
                    Waypoint::new(10.0, 2.0).with_leg(tangent(Some(0.01))),
                ],
                0.01,
            ),
            (
                vec![
                    reach(10.0, tangent(None)),
                    reach(10.5, tangent(None)),
                    Waypoint::new(10.5, 2.0).with_leg(tangent(Some(0.01))),
                ],
                0.01,
            ),
        ];
        legs.into_iter()
            .map(|(path, limit)| {
                // Where the leg begins between two ticks moves what the robot
                // carries into it: started a fraction of a tick's travel apart,
                // the fastest and slowest of the four. A leg at 0.01 m/s outlasts
                // the drive; only a failure counts.
                let (mut most, mut least, mut failed) = (0.0f64, f64::INFINITY, false);
                for behind in [0.0, 0.004, 0.008, 0.012] {
                    let (on, end) =
                        into_a_slow_last_leg_through(path.clone(), lagging, period_ms, behind);
                    most = most.max(on);
                    least = least.min(on);
                    failed |= end == PathEnd::Failed;
                }
                let mark = if failed {
                    "Failed".to_owned()
                } else if most <= limit + 1e-9 {
                    "ok".to_owned()
                } else {
                    format!("OVER +{:.3}", most - limit)
                };
                format!("{most:.3} {mark} (least {least:.3})")
            })
            .collect()
    }

    /// Measures the runtime's tested bend and slow-leg numbers at each of
    /// [`PERIODS`] on each of [`drives`] and prints them as a table, one row a
    /// number on a drive, one column a period: whether a number holds on wheels
    /// that are late, lag their targets or deliver short of them, and how that
    /// changes with the control period. Run with
    /// `cargo test -p probe-robot --release --lib lagging_drive_table -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement printed as a table, not a check"]
    fn lagging_drive_table() {
        let rows = [
            (
                "bend r 2 / 0.5 at lateral 0.5 / 0.2 (4): off the path",
                "<= 15 mm",
            ),
            (
                "bend from speed, differential (144): off the path",
                "<= 10 mm",
            ),
            ("bend from speed: turn change over the turn rate", "0"),
            (
                "bend from speed: over by r 0.5/1/2/3 · lateral 0.5/2 · slowing 0.5/1.2/3 · turn rate 0.2/0.6/1.5 · top turn 0.8/3",
                "",
            ),
            (
                "bend from speed, mecanum sliding (24): off the path",
                "<= 10 mm",
            ),
            ("slow leg 0.2 after a line: speed on it", "<= 0.2 m/s"),
            ("slow leg 0.2 past a short leg: speed on it", "<= 0.2 m/s"),
            ("slow leg 0.01 after a turn: speed on it", "<= 0.01 m/s"),
            (
                "slow leg 0.01 past a turn ahead: speed on it",
                "<= 0.01 m/s",
            ),
        ];
        let columns: Vec<Vec<Vec<String>>> = PERIODS
            .iter()
            .map(|&ms| {
                drives(f64::from(ms) / 1000.0)
                    .iter()
                    .map(|(_, lagging)| {
                        let mut cells = bend_cells(*lagging, ms);
                        cells.extend(slow_leg_cells(*lagging, ms));
                        cells
                    })
                    .collect()
            })
            .collect();
        let periods: Vec<_> = PERIODS.iter().map(|ms| format!("{ms} ms")).collect();
        println!("| number | held to | drive | {} |", periods.join(" | "));
        println!("|---|---|---|{}", "---|".repeat(periods.len()));
        for (row, (label, limit)) in rows.iter().enumerate() {
            for (at, (name, _)) in drives(0.0).iter().enumerate() {
                let cells: Vec<_> = columns.iter().map(|p| p[at][row].as_str()).collect();
                println!("| {label} | {limit} | {name} | {} |", cells.join(" | "));
            }
        }
    }

    /// Drives a single-steer robot, wheels 1 m apart and steering 45° either way,
    /// round the quarter circle of `radius` from (2, 0) and 2 m on, `backward`
    /// with its back to the way it goes or facing it, curves at a lateral
    /// acceleration of 0.5 m/s²: how far off the drawn path it ran at worst (m),
    /// the most its wheel steered (rad), and how the path ended.
    fn single_steer_round_a_bend(radius: f64, backward: bool) -> (f64, f64, PathEnd) {
        use crate::types::{Attitude, Leg};
        let offset = if backward { std::f64::consts::PI } else { 0.0 };
        let along = Leg {
            attitude: Attitude::Tangent { offset },
            turn_at_start: false,
            ..Leg::FREE
        };
        let arc = probe_math::nurbs::Nurbs::arc([2.0, 0.0], 0.0, [2.0 + radius, radius]).unwrap();
        let path = vec![
            Waypoint::new(2.0 + radius, radius)
                .with_leg(along)
                .with_curve(crate::curve::LegCurve::new(arc).unwrap()),
            Waypoint::new(2.0 + radius, radius + 2.0).with_leg(along),
        ];
        let config = RobotRuntimeConfig::new(Uuid::nil(), Capabilities::new())
            .with_kinematics(KinematicsModel::SingleSteer, 1.0)
            .with_position(2.0, 0.0, offset)
            .with_leg_tuning(crate::path_follower::LegTuning {
                curve_lateral_accel: Some(0.5),
                ..crate::path_follower::LegTuning::default()
            })
            .with_start_warning(crate::StartWarningConfig {
                warning_ms: 0,
                ..crate::StartWarningConfig::default()
            });
        let mut rt = RobotRuntime::new(config);
        rt.initialize().unwrap();
        rt.start_navigation(&TaskSpec::new(Uuid::nil(), "navigate"), path)
            .unwrap();
        let (mut worst, mut steered) = (0.0f64, 0.0f64);
        let mut end = PathEnd::Unfinished;
        for _ in 0..10_000 {
            rt.tick_into(
                20,
                MotionEnvelope::UNRESTRICTED,
                &ActiveAlarms::NONE,
                |e| match e {
                    RuntimeEvent::NavigationCompleted { .. } => end = PathEnd::Done,
                    RuntimeEvent::NavigationFailed { .. } => end = PathEnd::Failed,
                    _ => {}
                },
            );
            let (x, y) = (rt.x(), rt.y());
            let off = if y < radius {
                ((x - 2.0).hypot(y - radius) - radius).abs()
            } else {
                (x - 2.0 - radius).abs()
            };
            worst = worst.max(off);
            if let WheelVelocities::SingleSteer { steering_angle, .. } = rt.drive.feedback() {
                steered = steered.max(steering_angle.abs());
            }
            if rt.run == RobotRunState::Idle && rt.measured_velocity().speed() < 1e-6 {
                break;
            }
        }
        (worst, steered, end)
    }

    /// Measures a single-steer robot round a bend backward against forward: how
    /// far off the drawn path it runs and how far its wheel steers. Run with
    /// `cargo test -p probe-robot --release --lib single_steer_backward_table -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement printed as a table, not a check"]
    fn single_steer_backward_table() {
        println!("| radius | way | off the path, mm | steered, deg | end |");
        println!("|---|---|---|---|---|");
        for radius in [1.5, 2.0, 3.0] {
            for backward in [false, true] {
                let (worst, steered, end) = single_steer_round_a_bend(radius, backward);
                println!(
                    "| {radius} | {} | {:.2} | {:.1} | {end:?} |",
                    if backward { "backward" } else { "forward" },
                    worst * 1e3,
                    steered.to_degrees()
                );
            }
        }
    }

    /// How a differential robot drove a line, a quarter circle and a line under a
    /// jerk-limited profile: how far off the path it ran (m), its fastest speed on
    /// the bend against the speed its lateral limit allows there, its largest lateral
    /// acceleration on the bend against that limit, how fast it was going as the path
    /// ended (m/s), how the path ended, and how long it took (ms).
    struct JerkRun {
        off: f64,
        over: f64,
        lateral: f64,
        arrival: f64,
        end: PathEnd,
        ms: u64,
    }

    /// Drives the bend of [`round_a_bend_through`] at a model lateral acceleration of
    /// 0.5 m/s² narrowed to `lateral` by the envelope, slowing at `decel` (m/s²) with
    /// `jerk` (m/s³, `0.0` = none), ticking every `period_ms`. It speeds up no faster
    /// than it slows down.
    fn jerk_round_a_bend(
        radius: f64,
        lateral: f64,
        (decel, jerk): (f64, f64),
        period_ms: u32,
    ) -> JerkRun {
        drive_round_a_bend(
            radius,
            lateral,
            (0.8_f64.min(decel), decel, jerk),
            period_ms,
        )
    }

    /// As [`jerk_round_a_bend`], speeding up at `accel` (m/s²) whatever the robot
    /// slows down at, as a site that tunes only how it slows down leaves it.
    fn drive_round_a_bend(
        radius: f64,
        lateral: f64,
        (accel, decel, jerk): (f64, f64, f64),
        period_ms: u32,
    ) -> JerkRun {
        use crate::types::{Attitude, DriveMethod, DriveProfile, Leg};
        let along = Leg {
            attitude: Attitude::Tangent { offset: 0.0 },
            turn_at_start: false,
            ..Leg::FREE
        };
        let tuning = crate::path_follower::LegTuning {
            curve_lateral_accel: Some(0.5),
            ..crate::path_follower::LegTuning::default()
        };
        let arc = probe_math::nurbs::Nurbs::arc([2.0, 0.0], 0.0, [2.0 + radius, radius]).unwrap();
        let path = vec![
            Waypoint::new(2.0, 0.0).with_leg(Leg {
                turn_at_start: true,
                ..along
            }),
            Waypoint::new(2.0 + radius, radius)
                .with_leg(along)
                .with_curve(crate::curve::LegCurve::new(arc).unwrap()),
            Waypoint::new(2.0 + radius, radius + 6.0).with_leg(along),
        ];
        let config = RobotRuntimeConfig::new(Uuid::nil(), Capabilities::new())
            .with_kinematics(KinematicsModel::Differential, 0.5)
            .with_position(-8.0, 0.0, 0.0)
            .with_velocity_limits(1.5, 3.0)
            .with_leg_tuning(tuning)
            .with_start_warning(crate::StartWarningConfig {
                warning_ms: 0,
                ..crate::StartWarningConfig::default()
            });
        let mut rt = RobotRuntime::new(config);
        let mut profile = DriveProfile::for_method(DriveMethod::Straight);
        profile.linear_decel = decel;
        profile.linear_accel = accel;
        profile.angular_accel = 1.5;
        profile.angular_decel = 1.5;
        profile.max_angular_speed = 3.0;
        profile.linear_jerk = jerk;
        rt.shaper.set_profile(profile);
        rt.initialize().unwrap();
        rt.start_navigation(&TaskSpec::new(Uuid::nil(), "navigate"), path)
            .unwrap();
        let envelope = MotionEnvelope::UNRESTRICTED.with_lateral_accel(lateral);
        let allowed = lateral.min(0.5);
        let bend_speed = (allowed * radius).sqrt();
        let mut run = JerkRun {
            off: 0.0,
            over: 0.0,
            lateral: 0.0,
            arrival: 0.0,
            end: PathEnd::Unfinished,
            ms: 0,
        };
        for tick in 1..=200_000 / period_ms {
            let before = rt.current_velocity().ground_speed();
            rt.tick_into(
                u64::from(period_ms),
                envelope,
                &ActiveAlarms::NONE,
                |e| match e {
                    RuntimeEvent::NavigationCompleted { .. } => run.end = PathEnd::Done,
                    RuntimeEvent::NavigationFailed { .. } => run.end = PathEnd::Failed,
                    _ => {}
                },
            );
            let (x, y) = (rt.x(), rt.y());
            let on_bend = x >= 2.0 && y < radius;
            let off = if x < 2.0 {
                y.abs()
            } else if on_bend {
                ((x - 2.0).hypot(y - radius) - radius).abs()
            } else {
                (x - 2.0 - radius).abs()
            };
            run.off = run.off.max(off);
            let v = rt.current_velocity();
            if on_bend {
                run.over = run.over.max(v.ground_speed() / bend_speed);
                run.lateral = run.lateral.max((v.linear * v.angular).abs() / allowed);
            }
            if run.end != PathEnd::Unfinished {
                run.arrival = before;
                run.ms = u64::from(tick * period_ms);
                break;
            }
        }
        run
    }

    #[test]
    fn a_gentle_jerk_still_enters_a_bend_no_faster_than_its_lateral_limit_allows() {
        for (lateral, period_ms) in [(0.5, 20), (0.2, 20), (0.2, 40)] {
            let run = jerk_round_a_bend(1.0, lateral, (1.2, 0.5), period_ms);
            assert_eq!(run.end, PathEnd::Done, "{lateral} at {period_ms} ms");
            assert!(
                run.over <= 1.01,
                "{lateral} at {period_ms} ms: {}",
                run.over
            );
            assert!(run.off < 0.025, "{lateral} at {period_ms} ms: {}", run.off);
        }
    }

    /// A robot stopping at the end of a path that is not precise has all but
    /// stopped by the time it comes within the end's arrival distance, where its
    /// speed is cut to nothing at once: with or without a jerk, whether it was
    /// still speeding up as it began to slow, and on a profile that leaves it no
    /// faster rate than the one it slows at.
    #[test]
    fn a_robot_has_all_but_stopped_as_it_reaches_the_end_of_a_path() {
        let settle = crate::path_follower::LegTuning::default().settle_mps;
        for (radius, lateral, decel, jerk) in [
            (1.0, 0.5, 1.2, 0.0),
            (1.0, 0.2, 0.5, 0.5),
            (2.0, 0.2, 0.5, 0.5),
            (1.0, 0.5, 1.2, 1.0),
            (2.0, 0.5, 0.3, 5.0),
        ] {
            let case = format!("radius {radius}, lateral {lateral}, slowing {decel}, jerk {jerk}");
            let run = jerk_round_a_bend(radius, lateral, (decel, jerk), 20);
            assert_eq!(run.end, PathEnd::Done, "{case}");
            assert!(
                run.arrival <= 2.0 * settle,
                "{case}: arrived at {}",
                run.arrival
            );
        }
    }

    /// Measures how a jerk-limited profile slows into a bend and a stop, against the
    /// same profile without jerk, every period of [`PERIODS`]. Run with
    /// `cargo test -p probe-robot --release --lib jerk_table -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement printed as a table, not a check"]
    fn jerk_table() {
        println!(
            "| P, ms | radius | lateral | slowing | jerk | off the path, mm | bend speed / allowed | lateral / allowed | arriving, m/s | end |"
        );
        println!("|---|---|---|---|---|---|---|---|---|---|");
        for period_ms in PERIODS {
            for radius in [1.0, 2.0] {
                for lateral in [0.5, 0.2] {
                    for decel in [1.2, 0.5, 0.3] {
                        for jerk in [0.0, 5.0, 2.0, 1.0, 0.5] {
                            let run = jerk_round_a_bend(radius, lateral, (decel, jerk), period_ms);
                            println!(
                                "| {period_ms} | {radius} | {lateral} | {decel} | {jerk} | {:.2} | {:.3} | {:.3} | {:.2} | {:?} |",
                                run.off * 1e3,
                                run.over,
                                run.lateral,
                                run.arrival,
                                run.end
                            );
                        }
                    }
                }
            }
        }
    }

    /// How a differential robot started from standing and stopped at the end of a
    /// straight leg: how long it took (ms), the farthest it ran beside the line (m),
    /// how far it covered from when it last slowed from its top speed to standing
    /// (m), how fast it was going as the path ended (m/s), and how the path ended.
    struct StartStop {
        ms: u64,
        off: f64,
        slowing_m: f64,
        arrival: f64,
        end: PathEnd,
    }

    /// Drives a straight leg `length` m long from standing, speeding up at `accel`,
    /// slowing down at `decel` (m/s²) with `jerk` (m/s³, `0.0` = none) to a top speed
    /// of 1.5 m/s, ticking every `period_ms`.
    fn start_and_stop(
        length: f64,
        (accel, decel, jerk): (f64, f64, f64),
        period_ms: u32,
    ) -> StartStop {
        use crate::types::{Attitude, DriveMethod, DriveProfile, Leg};
        let along = Leg {
            attitude: Attitude::Tangent { offset: 0.0 },
            turn_at_start: false,
            ..Leg::FREE
        };
        let config = RobotRuntimeConfig::new(Uuid::nil(), Capabilities::new())
            .with_kinematics(KinematicsModel::Differential, 0.5)
            .with_velocity_limits(1.5, 3.0)
            .with_start_warning(crate::StartWarningConfig {
                warning_ms: 0,
                ..crate::StartWarningConfig::default()
            });
        let mut rt = RobotRuntime::new(config);
        let mut profile = DriveProfile::for_method(DriveMethod::Straight);
        profile.linear_accel = accel;
        profile.linear_decel = decel;
        profile.linear_jerk = jerk;
        rt.shaper.set_profile(profile);
        rt.initialize().unwrap();
        rt.start_navigation(
            &TaskSpec::new(Uuid::nil(), "navigate"),
            vec![Waypoint::new(length, 0.0).with_leg(along)],
        )
        .unwrap();
        let mut run = StartStop {
            ms: 0,
            off: 0.0,
            slowing_m: 0.0,
            arrival: 0.0,
            end: PathEnd::Unfinished,
        };
        // Each tick's position and speed: the slowdown begins where the speed last
        // stood within a hair of its top.
        let mut trace: Vec<(f64, f64)> = Vec::new();
        for tick in 1..=200_000 / period_ms {
            let before = rt.current_velocity().ground_speed();
            rt.tick_into(
                u64::from(period_ms),
                MotionEnvelope::UNRESTRICTED,
                &ActiveAlarms::NONE,
                |e| match e {
                    RuntimeEvent::NavigationCompleted { .. } => run.end = PathEnd::Done,
                    RuntimeEvent::NavigationFailed { .. } => run.end = PathEnd::Failed,
                    _ => {}
                },
            );
            run.off = run.off.max(rt.y().abs());
            trace.push((rt.x(), rt.current_velocity().ground_speed()));
            if run.end != PathEnd::Unfinished {
                run.arrival = before;
                run.ms = u64::from(tick * period_ms);
                let top = trace.iter().map(|&(_, v)| v).fold(0.0, f64::max);
                let from = trace
                    .iter()
                    .rev()
                    .find(|&&(_, v)| v >= top - 1e-3)
                    .map_or(rt.x(), |&(x, _)| x);
                run.slowing_m = rt.x() - from;
                break;
            }
        }
        run
    }

    /// Measures a seed model standing at a tuned 0.55 m/s² against the straight
    /// drive's 1.2 m/s², with and without a jerk, at a 20 ms period: a 2 m bend at
    /// the seed's 0.5 m/s² lateral limit, and a 10 m leg from standing to standing.
    /// The model speeds up at 0.8 m/s² throughout. Run with
    /// `cargo test -p probe-robot --release --lib stand_jerk_table -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement printed as a table, not a check"]
    fn stand_jerk_table() {
        println!(
            "| slowing | jerk | bend: off the path, mm | bend speed / allowed | lateral / allowed | arriving, m/s | s | 10 m: s | slowing over, m | arriving, m/s | end |"
        );
        println!("|---|---|---|---|---|---|---|---|---|---|---|");
        for (decel, jerk) in [
            (1.2, 0.0),
            (0.55, 0.0),
            (0.55, 2.0),
            (0.55, 1.4),
            (0.55, 1.0),
            (0.55, 0.7),
            (1.2, 1.4),
        ] {
            let bend = drive_round_a_bend(2.0, 0.5, (0.8, decel, jerk), 20);
            let line = start_and_stop(10.0, (0.8, decel, jerk), 20);
            #[allow(clippy::cast_precision_loss)]
            let s = |ms: u64| ms as f64 / 1000.0;
            println!(
                "| {decel} | {jerk} | {:.2} | {:.3} | {:.3} | {:.2} | {:.2} | {:.2} | {:.2} | {:.2} | {:?} {:?} |",
                bend.off * 1e3,
                bend.over,
                bend.lateral,
                bend.arrival,
                s(bend.ms),
                s(line.ms),
                line.slowing_m,
                line.arrival,
                bend.end,
                line.end
            );
            assert!(line.off < 1e-6);
        }
    }

    /// Drives `rt` for `ms` in 20 ms ticks under `safety`, returning its events.
    fn drive(rt: &mut RobotRuntime, safety: &ActiveAlarms, ms: u64) -> Vec<RuntimeEvent> {
        let mut events = Vec::new();
        for _ in 0..ms / 20 {
            rt.tick_into(20, MotionEnvelope::UNRESTRICTED, safety, |e| events.push(e));
        }
        events
    }

    // ── Start warning and indicator mode ──────────────────────────────

    /// A runtime with the default start warning, on a released brake.
    fn warned_runtime() -> RobotRuntime {
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION);
        let mut rt = RobotRuntime::new(RobotRuntimeConfig::new(Uuid::new_v4(), caps));
        rt.initialize().unwrap();
        rt
    }

    fn go(rt: &mut RobotRuntime) {
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(100.0, 0.0)])
            .unwrap();
    }

    #[test]
    fn the_first_automatic_start_warns_with_the_brake_held_then_drives() {
        use probe_device::IndicatorMode;

        let mut rt = warned_runtime();
        assert_eq!(rt.indicator_mode(), IndicatorMode::Idle);
        go(&mut rt);

        // Warned for two seconds: still, the brake not asked for, the warning shown.
        drive(&mut rt, &ActiveAlarms::NONE, 1_960);
        assert_eq!(rt.indicator_mode(), IndicatorMode::StartWarning);
        assert!(rt.current_velocity().is_stopped());
        assert!(!rt.wants_brake_released(), "held through the warning");
        assert!(rt.x().abs() < 1e-9);

        drive(&mut rt, &ActiveAlarms::NONE, 1_000);
        assert_eq!(rt.indicator_mode(), IndicatorMode::Active);
        assert!(rt.wants_brake_released());
        assert!(rt.current_velocity().speed() > 0.1, "under way");

        // A five-second pause starts again at once; one past the standstill warns.
        let mut danger = ActiveAlarms::NONE;
        danger.raise(codes::BMS_COMMUNICATION_LOST);
        for (pause_ms, warned) in [(5_000, false), (12_000, true)] {
            drive(&mut rt, &danger, pause_ms);
            assert_eq!(rt.indicator_mode(), IndicatorMode::Warning, "paused");
            drive(&mut rt, &ActiveAlarms::NONE, 20);
            // The resume hold (3 s) and any warning (2 s) both come before the start.
            let mut saw_warning = false;
            for _ in 0..400 {
                drive(&mut rt, &ActiveAlarms::NONE, 20);
                saw_warning |= rt.indicator_mode() == IndicatorMode::StartWarning;
                if !rt.current_velocity().is_stopped() {
                    break;
                }
            }
            assert_eq!(saw_warning, warned, "after a {pause_ms} ms pause");
            assert!(!rt.current_velocity().is_stopped(), "under way again");
        }
    }

    /// A start warned of, its brake still held, and stood again before the wheels
    /// turn, held to a speed of 0 or paused, never ended the standstill it warned
    /// of: let go after a brief stand, it warns again before it asks for the brake.
    #[test]
    fn a_warned_start_stood_again_before_the_brake_lets_go_warns_again() {
        use probe_device::IndicatorMode;

        let mut danger = ActiveAlarms::NONE;
        danger.raise(codes::BMS_COMMUNICATION_LOST);
        for paused in [false, true] {
            let mut rt = warned_runtime();
            rt.set_brake_report(Some(false));
            go(&mut rt);
            drive(&mut rt, &ActiveAlarms::NONE, 2_200);
            assert_ne!(rt.indicator_mode(), IndicatorMode::StartWarning, "warned");
            assert!(
                rt.wants_brake_released(),
                "past the warning it asks for the brake"
            );
            assert!(rt.x().abs() < 1e-9, "the brake held it");

            if paused {
                drive(&mut rt, &danger, 500);
            } else {
                rt.set_fleet_speed_cap(1, Some(0));
                drive(&mut rt, &ActiveAlarms::NONE, 500);
                rt.set_fleet_speed_cap(1, None);
            }
            rt.set_brake_report(Some(true));
            let mut warned = false;
            for _ in 0..400 {
                drive(&mut rt, &ActiveAlarms::NONE, 20);
                if rt.indicator_mode() == IndicatorMode::StartWarning {
                    warned = true;
                    assert!(!rt.wants_brake_released(), "held through the warning");
                }
                if !rt.current_velocity().is_stopped() {
                    break;
                }
            }
            assert!(warned, "warned again (paused {paused})");
            assert!(
                !rt.current_velocity().is_stopped(),
                "under way (paused {paused})"
            );
        }
    }

    #[test]
    fn manual_never_warns_and_a_full_stop_outranks_the_warning() {
        use probe_device::IndicatorMode;

        // Turned to manual, the path does not drive and nothing is warned.
        let mut rt = warned_runtime();
        go(&mut rt);
        rt.set_mode(RobotModeState::Manual);
        drive(&mut rt, &ActiveAlarms::NONE, 1_000);
        assert_ne!(rt.indicator_mode(), IndicatorMode::StartWarning);

        // Back on automatic, it warns, under a slowing alarm too; an E-Stop in the middle
        // shows the stop instead.
        rt.set_mode(RobotModeState::Automatic);
        let mut slowing = ActiveAlarms::NONE;
        slowing.raise(codes::BATTERY_SOC_WARNING);
        drive(&mut rt, &slowing, 500);
        assert_eq!(rt.indicator_mode(), IndicatorMode::StartWarning);
        let mut estop = ActiveAlarms::NONE;
        estop.raise(codes::ESTOP_REQUESTED);
        drive(&mut rt, &estop, 20);
        assert_eq!(rt.indicator_mode(), IndicatorMode::Emergency);
    }

    fn navigating() -> (RobotRuntime, Uuid) {
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(100.0, 0.0)])
            .unwrap();
        (rt, task.task_id)
    }

    #[test]
    fn a_danger_alarm_pauses_on_the_path_and_resumes_after_the_hold() {
        let (mut rt, task) = navigating();
        drive(&mut rt, &ActiveAlarms::NONE, 1_000);
        assert!(rt.current_velocity().speed() > 0.1, "under way");

        let mut danger = ActiveAlarms::NONE;
        danger.raise(codes::BMS_COMMUNICATION_LOST);
        let events = drive(&mut rt, &danger, 3_000);
        assert!(events.iter().any(|e| matches!(
            e,
            RuntimeEvent::SafetyPaused { code } if *code == codes::BMS_COMMUNICATION_LOST
        )));
        assert!(rt.current_velocity().speed().abs() < 1e-9, "stopped");
        assert!(rt.is_safety_paused());
        assert_eq!(rt.run_state(), RobotRunState::Navigating, "not a run state");
        assert_eq!(rt.current_task(), Some(task), "the task is kept");
        assert_eq!(rt.fault(), RobotFaultState::None, "not latched");

        // Cleared, but the robot waits out the 3 s hold.
        let events = drive(&mut rt, &ActiveAlarms::NONE, 2_900);
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, RuntimeEvent::SafetyResumed))
        );
        assert!(rt.current_velocity().speed().abs() < 1e-9);

        let events = drive(&mut rt, &ActiveAlarms::NONE, 1_000);
        assert!(
            events
                .iter()
                .any(|e| matches!(e, RuntimeEvent::SafetyResumed))
        );
        assert!(!rt.is_safety_paused());
        assert!(
            rt.current_velocity().speed() > 0.05,
            "moving on the same path"
        );
        assert_eq!(rt.current_task(), Some(task));
    }

    #[test]
    fn a_decelerating_pause_ramps_down_and_an_immediate_one_stops_at_once() {
        let speed_after_one_tick = |table: AlarmTable| {
            let mut rt = RobotRuntime::new(make_config().with_alarm_table(table));
            rt.initialize().unwrap();
            let task = TaskSpec::new(Uuid::new_v4(), "navigate");
            rt.start_navigation(&task, vec![Waypoint::new(100.0, 0.0)])
                .unwrap();
            drive(&mut rt, &ActiveAlarms::NONE, 2_000);
            let mut danger = ActiveAlarms::NONE;
            danger.raise(codes::BMS_COMMUNICATION_LOST);
            drive(&mut rt, &danger, 20);
            rt.current_velocity().speed()
        };
        let ramp = speed_after_one_tick(AlarmTable::catalog());
        let immediate = speed_after_one_tick(
            AlarmTable::catalog()
                .with_stop_mode(codes::BMS_COMMUNICATION_LOST, StopMode::Immediate),
        );
        assert!(ramp > 0.0, "the usual ramp takes more than one tick");
        assert!(immediate.abs() < 1e-9);
    }

    #[test]
    fn the_robot_drives_only_on_a_released_brake_and_wants_it_held_standing() {
        let mut rt = make_runtime();
        rt.set_brake_report(Some(false));
        drive(&mut rt, &ActiveAlarms::NONE, 200);
        assert!(!rt.wants_brake_released(), "standing, the brake is held");

        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(100.0, 0.0)])
            .unwrap();
        drive(&mut rt, &ActiveAlarms::NONE, 1_000);
        assert!(
            rt.wants_brake_released(),
            "a path to drive asks for the release"
        );
        assert!(
            rt.current_velocity().is_stopped(),
            "never against the held brake"
        );
        assert!(rt.x().abs() < 1e-9);

        rt.set_brake_report(Some(true));
        drive(&mut rt, &ActiveAlarms::NONE, 1_000);
        assert!(
            rt.current_velocity().speed() > 0.1,
            "under way once released"
        );

        // A pause ramps down on the released brake, then wants it held.
        let mut danger = ActiveAlarms::NONE;
        danger.raise(codes::BMS_COMMUNICATION_LOST);
        drive(&mut rt, &danger, 20);
        assert!(rt.current_velocity().speed() > 0.0);
        assert!(rt.wants_brake_released(), "still slowing down");
        drive(&mut rt, &danger, 3_000);
        assert!(rt.current_velocity().is_stopped());
        assert!(!rt.wants_brake_released(), "standing in the pause");

        // Resuming asks for the release again and waits for it.
        rt.set_brake_report(Some(false));
        drive(&mut rt, &ActiveAlarms::NONE, 4_000);
        assert!(rt.current_velocity().is_stopped());
        assert!(rt.wants_brake_released());
        rt.set_brake_report(Some(true));
        drive(&mut rt, &ActiveAlarms::NONE, 500);
        assert!(rt.current_velocity().speed() > 0.05);

        // A full stop wants it held at once.
        let mut emergency = ActiveAlarms::NONE;
        emergency.raise(codes::ESTOP_REQUESTED);
        drive(&mut rt, &emergency, 20);
        assert!(rt.current_velocity().is_stopped());
        assert!(!rt.wants_brake_released());
    }

    #[test]
    fn a_held_brake_stops_the_robot_while_it_slows_down_too() {
        for manual in [false, true] {
            let (mut rt, task) = navigating();
            rt.set_brake_report(Some(true));
            drive(&mut rt, &ActiveAlarms::NONE, 1_000);
            assert!(rt.current_velocity().speed() > 0.1, "under way");

            rt.set_brake_report(Some(false));
            let mut alarms = ActiveAlarms::NONE;
            if manual {
                rt.set_mode(RobotModeState::Manual);
            } else {
                alarms.raise(codes::BMS_COMMUNICATION_LOST);
            }
            drive(&mut rt, &alarms, 20);
            assert!(
                rt.current_velocity().is_stopped(),
                "a held brake vetoes the ramp down (manual: {manual})"
            );
            assert_eq!(rt.current_task(), Some(task), "the task is kept");

            // Back on automatic with the pause over: still held, so still standing.
            rt.set_mode(RobotModeState::Automatic);
            drive(&mut rt, &ActiveAlarms::NONE, 4_000);
            assert!(rt.current_velocity().is_stopped());
            assert!(rt.wants_brake_released());
            // Released: it ramps up from standstill, not from its old speed.
            rt.set_brake_report(Some(true));
            drive(&mut rt, &ActiveAlarms::NONE, 20);
            let first = rt.current_velocity().speed();
            assert!(first > 0.0 && first < 0.1, "from standstill: {first}");
        }
    }

    #[test]
    fn a_robot_without_a_brake_device_drives_without_waiting() {
        let (mut rt, _) = navigating();
        drive(&mut rt, &ActiveAlarms::NONE, 1_000);
        assert!(rt.current_velocity().speed() > 0.1);
        assert!(
            rt.wants_brake_released(),
            "nothing reads it, but the wish is the same"
        );
    }

    #[test]
    fn a_slow_factor_stricter_than_the_grade_wins() {
        let peak = |table: AlarmTable| {
            let mut rt = RobotRuntime::new(make_config().with_alarm_table(table));
            rt.initialize().unwrap();
            let task = TaskSpec::new(Uuid::new_v4(), "navigate");
            rt.start_navigation(&task, vec![Waypoint::new(100.0, 0.0)])
                .unwrap();
            let mut warning = ActiveAlarms::NONE;
            warning.raise(codes::BMS_CELL_OV_WARNING);
            drive(&mut rt, &warning, 4_000);
            rt.current_velocity().speed()
        };
        let by_grade =
            peak(AlarmTable::catalog().with_grade(codes::BMS_CELL_OV_WARNING, AlarmGrade::Warning));
        let by_factor = peak(
            AlarmTable::catalog()
                .with_grade(codes::BMS_CELL_OV_WARNING, AlarmGrade::Warning)
                .with_slow_factor(codes::BMS_CELL_OV_WARNING, 0.2),
        );
        assert!(by_factor < by_grade * 0.5, "{by_factor} vs {by_grade}");
        assert!(by_factor > 0.0);
    }

    /// Standing set 0 allows no motion, forward set 1 allows 0.6 m/s, rotate set 2 0.2.
    fn field_runtime() -> (RobotRuntime, Uuid) {
        use crate::field_set::{FieldSet, FieldSetSpec, Situation};
        let spec = |id, max_speed, situations: &[Situation]| FieldSetSpec {
            set: FieldSet { id, max_speed },
            situations: situations.to_vec(),
            protective_m: None,
        };
        let sets = FieldSetConfig::new(
            &[
                spec(0, 0.0, &[Situation::Standing, Situation::Reverse]),
                spec(1, 0.6, &[Situation::Forward]),
                spec(2, 0.2, &[Situation::Rotate]),
            ],
            None,
            None,
            None,
        )
        .unwrap();
        let mut rt = RobotRuntime::new(make_config().with_field_sets(sets));
        rt.initialize().unwrap();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(100.0, 0.0)])
            .unwrap();
        (rt, task.task_id)
    }

    /// Standing 0, forward 1, rotate 2, reverse 3, docking 5, transfer 6.
    fn staged_runtime() -> RobotRuntime {
        use crate::field_set::{FieldSet, FieldSetSpec, Situation};
        let spec = |id, max_speed, situations: &[Situation]| FieldSetSpec {
            set: FieldSet { id, max_speed },
            situations: situations.to_vec(),
            protective_m: None,
        };
        let sets = FieldSetConfig::new(
            &[
                spec(0, 0.0, &[Situation::Standing]),
                spec(1, 0.6, &[Situation::Forward]),
                spec(2, 0.2, &[Situation::Rotate]),
                spec(3, 0.3, &[Situation::Reverse]),
                spec(5, 0.1, &[Situation::Docking]),
                spec(6, 0.0, &[Situation::Transfer]),
            ],
            None,
            None,
            None,
        )
        .unwrap();
        let mut rt = RobotRuntime::new(make_config().with_field_sets(sets));
        rt.initialize().unwrap();
        rt
    }

    #[test]
    fn a_stage_of_work_picks_its_field_set_only_where_it_belongs() {
        let mut rt = staged_runtime();
        let ticked = |rt: &mut RobotRuntime| {
            rt.tick(10);
            rt.requested_field_set()
        };

        // A docking stage left set does not reach an ordinary path.
        rt.set_work_stage(Some(WorkStage::Docking));
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(5.0, 0.0)])
            .unwrap();
        assert_ne!(ticked(&mut rt), Some(5));
        rt.cancel_task();

        // On a docking leg it does; and it is gone once the leg ends.
        let dock = TaskSpec::new(Uuid::new_v4(), "dock");
        let leg = crate::types::Leg {
            attitude: crate::types::Attitude::Fixed { heading: 0.0 },
            turn_at_start: true,
            precise: true,
            speed_limit: None,
        };
        rt.start_navigation(&dock, vec![Waypoint::new(0.1, 0.0).with_leg(leg)])
            .unwrap();
        rt.set_work_stage(Some(WorkStage::Docking));
        assert_eq!(ticked(&mut rt), Some(5));
        rt.set_field_report(Some(5), 0);
        let end = run_to_end(&mut rt, 30);
        assert!(
            matches!(end, Some(RuntimeEvent::NavigationCompleted { .. })),
            "{end:?}"
        );
        assert_eq!(ticked(&mut rt), Some(0), "standing again");

        // Docked and standing: the transfer set.
        rt.set_work_stage(Some(WorkStage::Transfer));
        assert_eq!(ticked(&mut rt), Some(6));
    }

    #[test]
    fn the_robot_drives_no_faster_than_the_confirmed_field_set() {
        let (mut rt, _) = field_runtime();
        let mut peak = 0.0_f64;
        for _ in 0..200 {
            // A scanner that confirms whatever was asked on the previous tick.
            rt.set_field_report(rt.requested_field_set(), 0);
            rt.tick_into(
                20,
                MotionEnvelope::UNRESTRICTED,
                &ActiveAlarms::NONE,
                |_| {},
            );
            peak = peak.max(rt.current_velocity().ground_speed());
        }
        assert_eq!(rt.requested_field_set(), Some(1));
        assert!(peak > 0.5, "the forward set lets it drive: {peak}");
        assert!(peak <= 0.6 + 1e-9, "never above the set's speed: {peak}");
        assert!(
            !rt.active_alarms()
                .contains(codes::SAFETY_FIELD_SET_UNCONFIRMED)
        );
    }

    /// The speed a field set holds a robot on a low pack to is reported with the
    /// pack's derate the robot drives by: the report says no more than it drives.
    #[test]
    fn a_field_set_under_a_derate_reports_the_speed_the_robot_drives() {
        use probe_fleet_interface::LimitSource;

        let (mut rt, _) = field_runtime();
        rt.battery = 0.18;
        let derated = MotionEnvelope::new(f64::INFINITY, f64::INFINITY, 0.8);
        let mut peak = 0.0_f64;
        for _ in 0..200 {
            rt.set_field_report(rt.requested_field_set(), 0);
            rt.tick_into(20, derated, &ActiveAlarms::NONE, |_| {});
            peak = peak.max(rt.current_velocity().ground_speed());
        }
        let report = rt.drive_overlay().onto(None).expect("a speed is reported");
        let limit = report
            .axes
            .get(probe_motion::drive_limits::Axis::Speed)
            .clone()
            .unwrap();
        assert_eq!(limit.source, LimitSource::SlowingHeld);
        assert!((limit.value - 0.6 * 0.8).abs() < 1e-9, "{}", limit.value);
        assert!(
            peak <= limit.value + 1e-9,
            "no faster than reported: {peak}"
        );
        assert!(peak > limit.value - 0.01, "and as fast: {peak}");
    }

    /// A robot standing with field sets reports the battery's speed, not its
    /// standing set's top: the fleet plans the trip it sends it on before it
    /// sets off.
    #[test]
    fn a_standing_robot_with_field_sets_still_reports_its_battery_speed() {
        use probe_fleet_interface::LimitSource;

        let (mut rt, _) = field_runtime();
        rt.cancel_task();
        rt.battery = 0.18;
        let derated = MotionEnvelope::new(f64::INFINITY, f64::INFINITY, 0.8);
        rt.set_field_report(rt.requested_field_set(), 0);
        rt.tick_into(100, derated, &ActiveAlarms::NONE, |_| {});
        let overlay = rt.drive_overlay();
        assert!(
            overlay.field_speed_mps.is_infinite(),
            "standing: no field speed"
        );
        assert!(overlay.battery_speed_mps.is_finite(), "the pack slows it");
        let report = overlay.onto(None).expect("a speed is reported");
        let limit = report
            .axes
            .get(probe_motion::drive_limits::Axis::Speed)
            .clone()
            .unwrap();
        assert_eq!(
            (limit.value, limit.source),
            (overlay.battery_speed_mps, LimitSource::Battery)
        );
    }

    #[test]
    fn turning_the_switch_off_automatic_halts_the_task_and_back_on_resumes_it() {
        let (mut rt, task_id) = navigating();
        drive(&mut rt, &ActiveAlarms::NONE, 2_000);
        let cruising = rt.current_velocity().speed();
        assert!(cruising > 1.0);

        rt.set_mode(RobotModeState::Manual);
        rt.tick_into(
            20,
            MotionEnvelope::UNRESTRICTED,
            &ActiveAlarms::NONE,
            |_| {},
        );
        let first = rt.current_velocity().speed();
        assert!(
            first > 0.0 && first < cruising,
            "slows down the usual way, not at once: {first}"
        );
        drive(&mut rt, &ActiveAlarms::NONE, 3_000);
        assert!(rt.current_velocity().speed() < 1e-9, "stands still");
        assert_eq!(
            rt.run_state(),
            RobotRunState::Navigating,
            "the task is kept"
        );
        assert_eq!(rt.current_task(), Some(task_id));
        let held_at = rt.x();
        drive(&mut rt, &ActiveAlarms::NONE, 1_000);
        assert!((rt.x() - held_at).abs() < 1e-9, "does not creep while held");

        rt.set_mode(RobotModeState::Automatic);
        drive(&mut rt, &ActiveAlarms::NONE, 1_000);
        assert!(rt.current_velocity().speed() > 0.1, "goes on");
        assert!(rt.x() > held_at);

        for mode in [RobotModeState::Maintenance, RobotModeState::Unknown] {
            rt.set_mode(mode);
            drive(&mut rt, &ActiveAlarms::NONE, 4_000);
            assert!(rt.current_velocity().speed() < 1e-9, "{mode} holds it too");
        }
    }

    #[test]
    fn a_robot_the_fleet_holds_stands_on_its_path_and_goes_on_when_let_go() {
        let (mut rt, task_id) = navigating();
        drive(&mut rt, &ActiveAlarms::NONE, 2_000);
        let cruising = rt.current_velocity().speed();
        assert!(cruising > 1.0);

        rt.set_held(true);
        drive(&mut rt, &ActiveAlarms::NONE, 20);
        let first = rt.current_velocity().speed();
        assert!(
            first > 0.0 && first < cruising,
            "slows down the usual way, not at once: {first}"
        );
        drive(&mut rt, &ActiveAlarms::NONE, 3_000);
        assert!(rt.current_velocity().speed() < 1e-9, "stands still");
        assert_eq!(rt.run_state(), RobotRunState::Navigating);
        assert_eq!(rt.current_task(), Some(task_id), "the task is kept");
        let held_at = rt.x();
        drive(&mut rt, &ActiveAlarms::NONE, 1_000);
        assert!((rt.x() - held_at).abs() < 1e-9, "does not creep while held");

        rt.set_held(false);
        drive(&mut rt, &ActiveAlarms::NONE, 4_000);
        assert!(rt.x() > held_at, "goes on");
        assert!(!rt.is_held());
    }

    #[test]
    fn the_works_hold_and_the_fleets_let_go_only_of_their_own() {
        let (mut rt, task_id) = navigating();
        drive(&mut rt, &ActiveAlarms::NONE, 2_000);

        rt.set_work_held(true);
        rt.set_held(true);
        drive(&mut rt, &ActiveAlarms::NONE, 3_000);
        assert!(rt.current_velocity().speed() < 1e-9, "stands still");
        let held_at = rt.x();

        rt.set_held(false);
        drive(&mut rt, &ActiveAlarms::NONE, 1_000);
        assert!(
            (rt.x() - held_at).abs() < 1e-9,
            "the fleet letting go leaves the work's hold"
        );
        assert_eq!(rt.current_task(), Some(task_id), "the task is kept");

        rt.set_work_held(false);
        drive(&mut rt, &ActiveAlarms::NONE, 4_000);
        assert!(rt.x() > held_at, "goes on");
    }

    #[test]
    fn the_works_hold_goes_with_the_path() {
        let (mut rt, _) = navigating();
        rt.set_work_held(true);
        rt.cancel_task();
        assert!(!rt.is_work_held(), "a cancelled path takes it along");
    }

    #[test]
    fn a_robot_stopped_at_once_moves_on_from_standstill() {
        let table = AlarmTable::catalog()
            .with_stop_mode(codes::BMS_COMMUNICATION_LOST, StopMode::Immediate);
        let mut rt = RobotRuntime::new(make_config().with_alarm_table(table));
        rt.initialize().unwrap();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(100.0, 0.0)])
            .unwrap();
        drive(&mut rt, &ActiveAlarms::NONE, 2_000);
        assert!(rt.current_velocity().speed() > 0.5);

        let mut lost = ActiveAlarms::NONE;
        lost.raise(codes::BMS_COMMUNICATION_LOST);
        drive(&mut rt, &lost, 40);
        assert!(rt.current_velocity().speed() < 1e-9, "stopped at once");
        drive(&mut rt, &ActiveAlarms::NONE, 3_000);
        let mut first = 0.0;
        for _ in 0..50 {
            rt.tick_into(
                20,
                MotionEnvelope::UNRESTRICTED,
                &ActiveAlarms::NONE,
                |_| {},
            );
            first = rt.current_velocity().speed();
            if first > 0.0 {
                break;
            }
        }
        assert!(
            first > 0.0 && first < 0.1,
            "the first moving tick ramps up from standstill: {first}"
        );
    }

    #[test]
    fn a_robot_faster_than_its_confirmed_set_stops() {
        let (mut rt, _) = field_runtime();
        for _ in 0..200 {
            rt.set_field_report(rt.requested_field_set(), 0);
            rt.tick_into(
                20,
                MotionEnvelope::UNRESTRICTED,
                &ActiveAlarms::NONE,
                |_| {},
            );
        }
        assert!(rt.current_velocity().ground_speed() > 0.5);

        // The scanner falls back to the rotate set (0.2 m/s) on its own at 0.6 m/s.
        rt.set_field_report(Some(2), 0);
        drive(&mut rt, &ActiveAlarms::NONE, 60);
        assert!(rt.active_alarms().contains(codes::SAFETY_FIELD_OVERSPEED));
        assert_eq!(rt.fault(), RobotFaultState::EmergencyStop);
        assert!(rt.current_velocity().ground_speed() < 1e-9);
    }

    #[test]
    fn an_unconfirmed_field_set_holds_a_turn_on_the_spot_and_a_confirmed_one_lets_it_turn() {
        let (mut rt, _) = field_runtime();
        rt.cancel_task();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        // Behind the robot: the path starts with a turn on the spot.
        rt.start_navigation(&task, vec![Waypoint::new(-100.0, 0.0)])
            .unwrap();
        rt.set_field_report(None, 0);
        rt.tick_into(
            20,
            MotionEnvelope::UNRESTRICTED,
            &ActiveAlarms::NONE,
            |_| {},
        );
        assert!(
            rt.current_velocity().is_stopped(),
            "holds before the field confirms: {:?}",
            rt.current_velocity()
        );

        let mut turned_in_rotate_set = false;
        for _ in 0..10 {
            let confirmed = rt.requested_field_set();
            rt.set_field_report(confirmed, 0);
            rt.tick_into(
                20,
                MotionEnvelope::UNRESTRICTED,
                &ActiveAlarms::NONE,
                |_| {},
            );
            turned_in_rotate_set |=
                confirmed == Some(2) && rt.current_velocity().angular.abs() > 1e-9;
        }
        assert!(
            turned_in_rotate_set,
            "turns once the rotate set is confirmed"
        );
    }

    #[test]
    fn an_unconfirmed_field_set_holds_the_robot_and_pauses_it() {
        let (mut rt, _) = field_runtime();
        let events = drive(&mut rt, &ActiveAlarms::NONE, 1_000);
        assert!(
            rt.current_velocity().ground_speed() < 1e-9,
            "no confirmed set, no motion"
        );
        assert!(
            rt.active_alarms()
                .contains(codes::SAFETY_FIELD_SET_UNCONFIRMED)
        );
        assert!(rt.is_safety_paused());
        assert!(events.iter().any(|e| matches!(
            e,
            RuntimeEvent::SafetyPaused {
                code: codes::SAFETY_FIELD_SET_UNCONFIRMED
            }
        )));
        assert_eq!(
            rt.run_state(),
            RobotRunState::Navigating,
            "the task is kept"
        );

        // Paused, it asks for the standing set; once that is confirmed the alarm goes.
        rt.set_field_report(Some(0), 0);
        drive(&mut rt, &ActiveAlarms::NONE, 100);
        assert!(
            !rt.active_alarms()
                .contains(codes::SAFETY_FIELD_SET_UNCONFIRMED)
        );
    }

    /// One tick on a scanner that confirms whatever set the robot asks for, under
    /// `device` alarms; returns the set asked for after it.
    fn confirmed_tick(rt: &mut RobotRuntime, device: &ActiveAlarms) -> Option<u8> {
        let asked = rt.requested_field_set();
        rt.set_field_report(asked, 0);
        rt.tick_into(20, MotionEnvelope::UNRESTRICTED, device, |_| {});
        rt.requested_field_set()
    }

    fn protective_breach() -> ActiveAlarms {
        let mut breach = ActiveAlarms::NONE;
        breach.raise(codes::SAFETY_FIELD_SW_PROTECTIVE);
        breach
    }

    /// A protective field that stops a turn on the spot holds the robot on the
    /// rotate set, not the standing set, whose empty field would read as the breach
    /// cleared; the turn goes on once the rotate set's field is clear and the resume
    /// hold is out. See ADR-079 Am.14.
    #[test]
    fn a_protective_field_stopping_a_turn_holds_the_rotate_set_until_it_clears() {
        let (mut rt, _) = field_runtime();
        rt.cancel_task();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        // Behind the robot: the path starts with a turn on the spot.
        rt.start_navigation(&task, vec![Waypoint::new(-100.0, 0.0)])
            .unwrap();
        let mut turning = false;
        for _ in 0..50 {
            confirmed_tick(&mut rt, &ActiveAlarms::NONE);
            turning |= rt.current_velocity().angular.abs() > 1e-9;
        }
        assert!(turning, "under way on the spot");

        let breach = protective_breach();
        for _ in 0..100 {
            let asked = confirmed_tick(&mut rt, &breach);
            assert_eq!(asked, Some(2), "held on the set it resumes in");
        }
        assert!(rt.is_safety_paused());
        assert!(rt.current_velocity().angular.abs() < 1e-9, "stopped");

        let mut turned_at = None;
        for tick in 0..250_u64 {
            let asked = confirmed_tick(&mut rt, &ActiveAlarms::NONE);
            assert_eq!(asked, Some(2), "the hold is waited out on the rotate set");
            if turned_at.is_none() && rt.current_velocity().angular.abs() > 1e-9 {
                turned_at = Some(tick * 20);
            }
        }
        let at = turned_at.expect("turns on once the field is clear");
        assert!(at >= 2_900, "turned {at} ms after the field cleared");
    }

    /// A protective field that stops the robot driving forward holds it on the
    /// forward set; cancelled meanwhile, it stands on the standing set and the path
    /// ends with no failure.
    #[test]
    fn a_protective_field_stop_holds_the_forward_set_and_a_cancel_lets_it_stand() {
        let (mut rt, _) = field_runtime();
        for _ in 0..50 {
            confirmed_tick(&mut rt, &ActiveAlarms::NONE);
        }
        assert!(rt.current_velocity().speed() > 0.05, "under way");

        let breach = protective_breach();
        for _ in 0..50 {
            let asked = confirmed_tick(&mut rt, &breach);
            assert_eq!(asked, Some(1), "held on the forward set");
        }
        assert!(rt.current_velocity().speed().abs() < 1e-9, "stopped");

        rt.cancel_task();
        let mut events = Vec::new();
        for _ in 0..5 {
            let asked = rt.requested_field_set();
            rt.set_field_report(asked, 0);
            rt.tick_into(20, MotionEnvelope::UNRESTRICTED, &breach, |e| {
                events.push(e);
            });
        }
        assert_eq!(rt.requested_field_set(), Some(0), "stands once cancelled");
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, RuntimeEvent::NavigationFailed { .. })),
            "a cancel is no failure"
        );
    }

    /// Once a field stop is over, a pause for any other alarm stands the robot on the
    /// standing set as before.
    #[test]
    fn a_pause_for_another_alarm_after_a_field_stop_takes_the_standing_set() {
        let (mut rt, _) = field_runtime();
        for _ in 0..50 {
            confirmed_tick(&mut rt, &ActiveAlarms::NONE);
        }
        let breach = protective_breach();
        for _ in 0..25 {
            confirmed_tick(&mut rt, &breach);
        }
        for _ in 0..250 {
            confirmed_tick(&mut rt, &ActiveAlarms::NONE);
        }
        assert!(!rt.is_safety_paused(), "the field stop is over");
        assert!(rt.current_velocity().speed() > 0.05, "under way again");

        let mut danger = ActiveAlarms::NONE;
        danger.raise(codes::BMS_COMMUNICATION_LOST);
        for _ in 0..25 {
            confirmed_tick(&mut rt, &danger);
        }
        assert!(rt.is_safety_paused());
        assert_eq!(
            rt.requested_field_set(),
            Some(0),
            "stands on the standing set"
        );
    }

    /// A path given anew while a field stop holds the robot, its task let go to be
    /// sent round, drops the old path's motion: the robot stands on the standing set
    /// until it drives the new path.
    #[test]
    fn a_path_given_during_a_field_stop_drops_the_old_paths_motion() {
        let (mut rt, _) = field_runtime();
        for _ in 0..50 {
            confirmed_tick(&mut rt, &ActiveAlarms::NONE);
        }
        let breach = protective_breach();
        for _ in 0..25 {
            assert_eq!(confirmed_tick(&mut rt, &breach), Some(1));
        }

        rt.cancel_task();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        let (x, y) = (rt.odometry.x(), rt.odometry.y());
        // Behind the robot: the old path's forward motion is not the new one's.
        rt.start_navigation(&task, vec![Waypoint::new(x - 100.0, y)])
            .unwrap();
        for _ in 0..5 {
            confirmed_tick(&mut rt, &breach);
        }
        assert_eq!(rt.requested_field_set(), Some(0));
    }

    /// A model whose forward set of 1 m/s is drawn with four warning fields.
    fn sized_field_sets() -> FieldSetConfig {
        sized_field_sets_under(f64::INFINITY)
    }

    /// The sizing [`sized_field_sets_under`] draws with, for a slowing under `jerk`, m/s³.
    fn test_sizing(jerk: f64) -> crate::field_sizing::FieldSizing {
        crate::field_sizing::FieldSizing {
            reaction_s: 0.30,
            brake_decel: 1.0,
            supplement_m: 0.15,
            obstacle_speed: 0.0,
            warning_reaction_s: 0.15,
            normal_decel: 0.5,
            normal_jerk: jerk,
            speeding_accel: 0.8,
            creep_speed: 0.3,
            min_band_m: 0.30,
            max_reach_m: 10.0,
            max_warnings: 10,
        }
    }

    /// [`sized_field_sets`] with its warning fields drawn for a slowing under `jerk`,
    /// m/s³.
    fn sized_field_sets_under(jerk: f64) -> FieldSetConfig {
        use crate::field_set::{FieldSet, FieldSetSpec, Situation};
        let sizing = test_sizing(jerk);
        let spec = |id, max_speed, protective_m, situations: &[Situation]| FieldSetSpec {
            set: FieldSet { id, max_speed },
            situations: situations.to_vec(),
            protective_m: Some(protective_m),
        };
        FieldSetConfig::new(
            &[
                spec(0, 0.0, 0.2, &[Situation::Standing, Situation::Reverse]),
                spec(1, 1.0, 1.0, &[Situation::Forward, Situation::Rotate]),
            ],
            None,
            None,
            None,
        )
        .unwrap()
        .sized(&sizing)
        .unwrap()
    }

    /// A breach of the forward set's look-ahead raises no warning alarm; the same bit
    /// in the fast set is its nearest warning field and does. See ADR-079 Am.13.
    #[test]
    fn the_look_ahead_field_picks_the_set_and_raises_no_warning() {
        use crate::field_set::{FieldSet, FieldSetSpec, Situation};
        use crate::field_sizing::FieldSizing;
        let sizing = FieldSizing {
            reaction_s: 0.3,
            brake_decel: 1.0,
            supplement_m: 0.15,
            obstacle_speed: 0.0,
            warning_reaction_s: 0.15,
            normal_decel: 0.5,
            normal_jerk: f64::INFINITY,
            speeding_accel: 0.0,
            creep_speed: 0.3,
            min_band_m: 0.3,
            max_reach_m: 10.0,
            max_warnings: 10,
        };
        let spec = |id, max_speed, protective_m, situations: &[Situation]| FieldSetSpec {
            set: FieldSet { id, max_speed },
            situations: situations.to_vec(),
            protective_m: Some(protective_m),
        };
        let sets = FieldSetConfig::new(
            &[
                spec(
                    0,
                    0.3,
                    0.3,
                    &[Situation::Standing, Situation::Reverse, Situation::Rotate],
                ),
                spec(1, 0.3, 0.3, &[Situation::Forward]),
                spec(4, 1.6, 1.95, &[Situation::ForwardFast]),
            ],
            Some(0.3),
            None,
            None,
        )
        .unwrap()
        .sized(&sizing)
        .unwrap();
        let mut rt = RobotRuntime::new(make_config().with_field_sets(sets));
        rt.initialize().unwrap();
        let mut device = ActiveAlarms::NONE;
        device.raise(codes::SAFETY_FIELD_WARNING_1);

        rt.set_field_report(Some(1), 0b1);
        rt.tick_into(20, MotionEnvelope::UNRESTRICTED, &device, |_| {});
        assert!(
            !rt.active_alarms().contains(codes::SAFETY_FIELD_WARNING_1),
            "the forward set's look-ahead is no warning"
        );
        rt.set_field_report(Some(4), 0b1);
        rt.tick_into(20, MotionEnvelope::UNRESTRICTED, &device, |_| {});
        assert!(
            rt.active_alarms().contains(codes::SAFETY_FIELD_WARNING_1),
            "the fast set's nearest field warns"
        );
    }

    #[test]
    fn a_sized_model_slows_each_warning_field_to_its_own_step() {
        let sets = sized_field_sets();
        let plan = sets.plan(1).unwrap().clone();
        assert_eq!(plan.warnings(), 4);

        let peak_with = |field: u16| {
            let mut rt = RobotRuntime::new(make_config().with_field_sets(sets.clone()));
            rt.initialize().unwrap();
            let task = TaskSpec::new(Uuid::new_v4(), "navigate");
            rt.start_navigation(&task, vec![Waypoint::new(100.0, 0.0)])
                .unwrap();
            let mut safety = ActiveAlarms::NONE;
            safety.raise(crate::alarm::WARNING_FIELDS[usize::from(field) - 1]);
            let mut peak = 0.0_f64;
            for _ in 0..300 {
                rt.set_field_report(rt.requested_field_set(), 1 << (field - 1));
                rt.tick_into(20, MotionEnvelope::UNRESTRICTED, &safety, |_| {});
                peak = peak.max(rt.current_velocity().ground_speed());
            }
            peak
        };
        let outer = peak_with(4);
        assert!(
            (outer - plan.speed_inside(4)).abs() < 1e-6,
            "the outermost field's own step, not the grade's 0.7 m/s: {outer}"
        );
        assert!(outer > 0.7);
        let nearest = peak_with(1);
        assert!((nearest - 0.3).abs() < 1e-6, "creep: {nearest}");
    }

    #[test]
    fn a_robot_that_slows_gently_is_held_to_what_its_warning_fields_still_slow_it_from() {
        let sets = sized_field_sets();
        let plan = sets.plan(1).unwrap().clone();
        let mut rt = RobotRuntime::new(make_config().with_field_sets(sets));
        rt.initialize().unwrap();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(100.0, 0.0)])
            .unwrap();
        let regen =
            |decel| MotionEnvelope::new_with_regen(f64::INFINITY, f64::INFINITY, 1.0, decel);
        let run = |rt: &mut RobotRuntime, envelope: MotionEnvelope, ticks: u32| {
            let (mut peak, mut held) = (0.0_f64, false);
            for _ in 0..ticks {
                rt.set_field_report(rt.requested_field_set(), 0);
                rt.tick_into(20, envelope, &ActiveAlarms::NONE, |_| {});
                peak = peak.max(rt.current_velocity().ground_speed());
                held |= rt
                    .active_alarms()
                    .contains(codes::SPEED_HELD_BY_BATTERY_REGEN);
            }
            (peak, held, rt.current_velocity().ground_speed())
        };

        // Gentler than the 0.5 m/s² the fields were drawn for: below the set's 1 m/s,
        // still above the creep speed, and no alarm.
        let (peak, held, _) = run(&mut rt, regen(0.2), 300);
        assert!(peak < plan.speeds[4] - 0.05, "{peak}");
        assert!(peak > plan.speeds[1] + 0.05, "{peak}");
        assert!(!held);

        // Hardly any: down in the nearest field's creep band, and the alarm says why.
        let (_, held, now) = run(&mut rt, regen(0.02), 1500);
        assert!(now <= plan.speeds[1], "{now}");
        assert!(now > 0.3, "it moves on: {now}");
        assert!(held);
        assert!(!rt.active_alarms().contains(codes::SPEED_HELD_BY_PAYLOAD));
        assert_eq!(rt.run_state(), RobotRunState::Navigating);

        // Once the battery takes back enough again the set's own speed, and the alarm goes.
        let (peak, _, now) = run(&mut rt, MotionEnvelope::UNRESTRICTED, 300);
        assert!((peak - plan.speeds[4]).abs() < 1e-6, "{peak}");
        assert!(now > 0.9);
        assert!(
            !rt.active_alarms()
                .contains(codes::SPEED_HELD_BY_BATTERY_REGEN)
        );
    }

    /// Ticks a breach of a warning field takes to reach the runtime: scanner, safety
    /// outputs and drive. With the tick the runtime itself takes, 0.14 s of the 0.15 s
    /// reaction time the test bands are drawn with.
    const BREACH_LAG_TICKS: u32 = 6;

    /// A runtime on [`sized_field_sets_under`]`(drawn)` that speeds up at 0.8 m/s² and
    /// slows at 0.5 m/s² under `jerk`, sent 200 m ahead.
    fn jerk_runtime(drawn: f64, jerk: f64) -> RobotRuntime {
        use crate::types::{DriveMethod, DriveProfile};
        let mut rt =
            RobotRuntime::new(make_config().with_field_sets(sized_field_sets_under(drawn)));
        let mut profile = DriveProfile::for_method(DriveMethod::Straight);
        (
            profile.linear_accel,
            profile.linear_decel,
            profile.linear_jerk,
        ) = (0.8, 0.5, jerk);
        rt.shaper.set_profile(profile);
        rt.initialize().unwrap();
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(200.0, 0.0)])
            .unwrap();
        rt
    }

    /// One 20 ms tick with warning field `field` breached, 0 for none.
    fn tick_breached(rt: &mut RobotRuntime, field: usize) {
        let mut safety = ActiveAlarms::NONE;
        let bits = if field == 0 {
            0
        } else {
            // The speed follows the bits; past the codes, the last code stands.
            let codes = &crate::alarm::WARNING_FIELDS;
            safety.raise(codes[(field - 1).min(codes.len() - 1)]);
            1 << (field - 1)
        };
        rt.set_field_report(rt.requested_field_set(), bits);
        rt.tick_into(20, MotionEnvelope::UNRESTRICTED, &safety, |_| {});
    }

    /// The way, m, `rt` drives from the moment warning field `field` is breached, the
    /// runtime told [`BREACH_LAG_TICKS`] later and field `before` breached till then,
    /// until it is last faster than `to`: zero when it never is. Ends once the robot has
    /// stayed at or below `to` for a second after the runtime was told: a jerk-limited
    /// ramp settles onto its target by steps of a tick's jerk, never to exactly none.
    fn way_after_breach(rt: &mut RobotRuntime, (before, field): (usize, usize), to: f64) -> f64 {
        let x0 = rt.x();
        let (mut last_over, mut settled) = (None, 0);
        for tick in 0..5000 {
            tick_breached(
                rt,
                if tick < BREACH_LAG_TICKS {
                    before
                } else {
                    field
                },
            );
            let speed = rt.current_velocity().ground_speed();
            if speed > to + 1e-3 {
                last_over = Some(rt.x());
                settled = 0;
            } else if tick >= BREACH_LAG_TICKS {
                settled += 1;
                if settled >= 50 {
                    return last_over.map_or(0.0, |x| x - x0);
                }
            }
        }
        panic!(
            "field {field}: never landed at {to}: {} m/s, {} m/s²",
            rt.current_velocity().ground_speed(),
            rt.shaper.along_accel()
        );
    }

    /// A robot that slows under a jerk slows to a warning field's speed before it has
    /// driven across that field's band, the breach reaching it 0.14 s late: cruising at
    /// the field's own speed into it, from the outermost field in, and speeding up from
    /// standing toward that speed, breached at whatever speed did worst. At 0.7 to
    /// 2 m/s³ with its warning fields drawn for that jerk, and drawn for twice it or for
    /// none, where the robot is held to slower rungs instead. Each row is printed: run
    /// with `--nocapture` to read the way each band leaves.
    #[test]
    fn a_robot_slowing_under_a_jerk_ends_each_slowdown_inside_its_warning_band() {
        use crate::field_sizing::Rates;
        println!(
            "| drawn J | robot J | field | from | to | cruising, m | speeding up, m (breached at) | band, m |"
        );
        println!("|---|---|---|---|---|---|---|---|");
        for (drawn, jerk) in [
            (0.7, 0.7),
            (1.0, 1.0),
            (1.4, 1.4),
            (2.0, 2.0),
            (2.0, 1.0),
            (f64::INFINITY, 2.0),
        ] {
            let sets = sized_field_sets_under(drawn);
            let plan = sets.plan(1).unwrap().clone();
            let n = plan.warnings();
            assert!(n >= 2, "J {drawn}: {n}");
            let sizing = test_sizing(drawn);
            let rates = Rates {
                decel: 0.5,
                jerk,
                accel: 0.8,
            };
            let rung = |k: usize| sizing.speed_at(&plan, k, rates);
            let band = |field: usize| {
                let inner = if field == 1 {
                    plan.protective_m + plan.switch_m
                } else {
                    plan.bounds_m[field - 2]
                };
                plan.bounds_m[field - 1] - inner
            };

            // Cruising: up to the set's top speed, every field clear, then field by
            // field inward, each breached once the robot has settled at the one before.
            let mut rt = jerk_runtime(drawn, jerk);
            for _ in 0..400 {
                tick_breached(&mut rt, 0);
            }
            let mut cruising = vec![0.0; n + 1];
            for field in (1..=n).rev() {
                let from = rt.current_velocity().ground_speed();
                assert!(
                    (from - rung(field)).abs() < 1e-3,
                    "J {jerk}, field {field}: cruising at {from}"
                );
                let before = if field == n { 0 } else { field + 1 };
                // Inside warning field `i` the robot drives at most rung `i - 1`.
                cruising[field] = way_after_breach(&mut rt, (before, field), rung(field - 1));
                for _ in 0..200 {
                    tick_breached(&mut rt, field);
                }
            }

            for field in (1..=n).rev() {
                // Speeding up from standing toward this field's speed, the field outside it
                // breached from the start, breached at speeds up to that one.
                let before = if field == n { 0 } else { field + 1 };
                let (mut worst, mut at) = (0.0_f64, 0.0);
                for step in 0..12 {
                    let breach_at = rung(field) * (0.4 + 0.05 * f64::from(step));
                    let mut rt = jerk_runtime(drawn, jerk);
                    let mut ticks = 0;
                    while rt.current_velocity().ground_speed() < breach_at {
                        tick_breached(&mut rt, before);
                        ticks += 1;
                        assert!(ticks < 1000, "never reaches {breach_at}");
                    }
                    let way = way_after_breach(&mut rt, (before, field), rung(field - 1));
                    if way > worst {
                        (worst, at) = (way, breach_at);
                    }
                }
                let (from, to, band) = (rung(field), rung(field - 1), band(field));
                println!(
                    "| {drawn} | {jerk} | {field} | {from:.3} | {to:.3} | {:.3} | {worst:.3} ({at:.3}) | {band:.3} |",
                    cruising[field]
                );
                assert!(
                    cruising[field] <= band && worst <= band,
                    "drawn J {drawn}, robot J {jerk}, field {field}: {from} -> {to} took {} m cruising, {worst} m speeding up (breached at {at}), of {band}",
                    cruising[field]
                );
            }
        }
    }

    /// The kernel's limits for `loads` on this robot's hardware; empty without any.
    fn payload_limits(
        rt: &RobotRuntime,
        loads: Vec<probe_motion::drive_limits::LoadLimits>,
    ) -> CarriedLimits {
        use crate::payload_limits::carried_limits;
        use probe_motion::drive_limits::{Carried, RobotModelLimits};
        let robot = RobotModelLimits {
            hardware: rt.hardware_limits(),
            ..RobotModelLimits::default()
        };
        let carried = if loads.is_empty() {
            Carried::Empty
        } else {
            Carried::Loads(loads)
        };
        carried_limits(&robot, &carried).unwrap()
    }

    /// A payload weighing nothing that pins `set` on its limits.
    fn pinned(
        set: impl FnOnce(&mut probe_motion::drive_limits::Axes<Option<f64>>),
    ) -> probe_motion::drive_limits::LoadLimits {
        let mut load = probe_motion::drive_limits::LoadLimits {
            payload: "glass".into(),
            weight_kg: Some(0.0),
            ..probe_motion::drive_limits::LoadLimits::default()
        };
        set(&mut load.pinned.limits);
        load
    }

    /// Drives `rt` until it stands at the end of its path, returning its top speed.
    fn drive_to_stand(rt: &mut RobotRuntime, envelope: MotionEnvelope) -> f64 {
        let mut peak = 0.0_f64;
        for _ in 0..5_000 {
            rt.tick_into(20, envelope, &ActiveAlarms::NONE, |_| {});
            peak = peak.max(rt.current_velocity().ground_speed());
            if rt.run == RobotRunState::Idle && rt.measured_velocity().speed() < 1e-6 {
                break;
            }
        }
        peak
    }

    /// A robot carrying a payload drives no faster than it allows. Set down on the
    /// way, it keeps to that speed until it has stood; the next path it drives at
    /// its own.
    #[test]
    fn a_robot_keeps_to_its_payloads_speed_until_it_stands_without_it() {
        let mut rt = make_runtime();
        let glass = pinned(|limits| limits.speed_mps = Some(0.4));
        rt.set_drive_limits(payload_limits(&rt, vec![glass]));
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(4.0, 0.0)])
            .unwrap();
        for _ in 0..200 {
            rt.tick_into(
                20,
                MotionEnvelope::UNRESTRICTED,
                &ActiveAlarms::NONE,
                |_| {},
            );
        }
        assert!(
            (rt.current_velocity().ground_speed() - 0.4).abs() < 1e-9,
            "{}",
            rt.current_velocity().ground_speed()
        );

        rt.set_drive_limits(payload_limits(&rt, vec![]));
        let peak = drive_to_stand(&mut rt, MotionEnvelope::UNRESTRICTED);
        assert!(peak <= 0.4 + 1e-9, "set down on the way: {peak}");

        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(8.0, 0.0)])
            .unwrap();
        let peak = drive_to_stand(&mut rt, MotionEnvelope::UNRESTRICTED);
        assert!(peak > 1.0, "after standing: {peak}");
    }

    /// A payload's gentle deceleration slows a normal stop, never a full stop, and
    /// does not pass for the battery holding the robot back.
    #[test]
    fn a_payloads_deceleration_holds_back_neither_a_full_stop_nor_the_battery_alarm() {
        let sets = sized_field_sets();
        let creep = sets.plan(1).unwrap().speeds[1];
        let mut rt = RobotRuntime::new(make_config().with_field_sets(sets));
        rt.initialize().unwrap();
        let gentle = pinned(|limits| limits.decel_mps2 = Some(0.02));
        rt.set_drive_limits(payload_limits(&rt, vec![gentle]));
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(100.0, 0.0)])
            .unwrap();
        for _ in 0..1500 {
            rt.set_field_report(rt.requested_field_set(), 0);
            rt.tick_into(
                20,
                MotionEnvelope::UNRESTRICTED,
                &ActiveAlarms::NONE,
                |_| {},
            );
        }
        let before = rt.current_velocity().ground_speed();
        assert!(
            before > 0.3 && before <= creep,
            "it moves, held to what it can slow from: {before}"
        );
        assert!(
            !rt.active_alarms()
                .contains(codes::SPEED_HELD_BY_BATTERY_REGEN)
        );
        assert!(rt.active_alarms().contains(codes::SPEED_HELD_BY_PAYLOAD));

        rt.tick_into(100, MotionEnvelope::FULL_STOP, &ActiveAlarms::NONE, |_| {});
        let slowed = before - rt.current_velocity().ground_speed();
        assert!(slowed > 0.1, "a full stop at the profile's rate: {slowed}");
    }

    /// The acceleration across the way, m/s², of a robot whose velocity in the world
    /// went from `was` to `now` (m/s) over `dt` s; none standing.
    fn across_the_way(was: (f64, f64), now: (f64, f64), dt: f64) -> f64 {
        let speed = now.0.hypot(now.1);
        if speed > 1e-6 {
            (now.0 * (now.1 - was.1) - now.1 * (now.0 - was.0)) / (dt * speed)
        } else {
            0.0
        }
    }

    /// Drives a robot along a line, a quarter circle of `radius` and a line, carrying
    /// a payload whose lateral jerk is held to `lateral_jerk` (m/s³) when given,
    /// every `period_ms`: a differential one that turns round the bend, or with
    /// `slides` a mecanum one that holds its heading and turns its velocity alone.
    /// Returns the largest lateral jerk it ran at, the change of the acceleration
    /// across its way (m/s³), how far off the path (m), and how the path ended.
    fn lateral_jerk_round_a_bend(
        radius: f64,
        lateral_jerk: Option<f64>,
        period_ms: u32,
        slides: bool,
    ) -> (f64, f64, PathEnd) {
        let run = carried_round_a_bend(radius, (lateral_jerk, None), 0.0, period_ms, slides);
        (run.jerk, run.off, run.end)
    }

    /// How a robot drove [`carried_round_a_bend`].
    #[derive(Debug, PartialEq)]
    struct BendRun {
        /// The largest change of the acceleration across its way, m/s³.
        jerk: f64,
        /// The largest acceleration across its way, m/s².
        across: f64,
        /// How far off the path it ran, m.
        off: f64,
        end: PathEnd,
    }

    /// How far `(x, y)` stands from [`lateral_jerk_round_a_bend`]'s path round a
    /// bend of `radius`, m.
    fn off_the_bend(radius: f64, x: f64, y: f64) -> f64 {
        if x < 2.0 {
            y.abs()
        } else if y < radius {
            ((x - 2.0).hypot(y - radius) - radius).abs()
        } else {
            (x - 2.0 - radius).abs()
        }
    }

    /// Drives [`lateral_jerk_round_a_bend`]'s path from `start_y` m beside its
    /// first line, carrying a payload whose lateral jerk (m/s³) and lateral
    /// acceleration (m/s²) are held to `held`'s where given.
    fn carried_round_a_bend(
        radius: f64,
        held: (Option<f64>, Option<f64>),
        start_y: f64,
        period_ms: u32,
        slides: bool,
    ) -> BendRun {
        use crate::types::{Attitude, Leg};
        let along = Leg {
            attitude: if slides {
                Attitude::Fixed { heading: 0.0 }
            } else {
                Attitude::Tangent { offset: 0.0 }
            },
            turn_at_start: false,
            ..Leg::FREE
        };
        let kinematics = if slides {
            KinematicsModel::Mecanum
        } else {
            KinematicsModel::Differential
        };
        let arc = probe_math::nurbs::Nurbs::arc([2.0, 0.0], 0.0, [2.0 + radius, radius]).unwrap();
        let path = vec![
            Waypoint::new(2.0, 0.0).with_leg(Leg {
                turn_at_start: true,
                ..along
            }),
            Waypoint::new(2.0 + radius, radius)
                .with_leg(along)
                .with_curve(crate::curve::LegCurve::new(arc).unwrap()),
            Waypoint::new(2.0 + radius, radius + 6.0).with_leg(along),
        ];
        let config = make_config()
            .with_kinematics(kinematics, 0.5)
            .with_position(-8.0, start_y, 0.0)
            .with_velocity_limits(1.5, 3.0)
            .with_leg_tuning(crate::path_follower::LegTuning {
                curve_lateral_accel: Some(0.5),
                ..crate::path_follower::LegTuning::default()
            });
        let mut rt = RobotRuntime::new(config);
        let mut profile =
            crate::types::DriveProfile::for_method(crate::types::DriveMethod::Straight);
        profile.angular_accel = 1.5;
        profile.angular_decel = 1.5;
        profile.max_angular_speed = 3.0;
        rt.shaper.set_profile(profile);
        rt.initialize().unwrap();
        if held.0.is_some() || held.1.is_some() {
            rt.set_drive_limits(payload_limits(
                &rt,
                vec![pinned(|limits| {
                    limits.lateral_jerk_mps3 = held.0;
                    limits.lateral_accel_mps2 = held.1;
                })],
            ));
        }
        rt.start_navigation(&TaskSpec::new(Uuid::nil(), "navigate"), path)
            .unwrap();
        let dt = f64::from(period_ms) / 1000.0;
        let (mut worst_jerk, mut worst_off, mut last) = (0.0_f64, 0.0_f64, 0.0_f64);
        let mut worst_across = 0.0_f64;
        let mut was = (0.0_f64, 0.0_f64);
        let mut end = PathEnd::Unfinished;
        for _ in 0..200_000 / period_ms {
            rt.tick_into(
                u64::from(period_ms),
                MotionEnvelope::UNRESTRICTED,
                &ActiveAlarms::NONE,
                |e| match e {
                    RuntimeEvent::NavigationCompleted { .. } => end = PathEnd::Done,
                    RuntimeEvent::NavigationFailed { .. } => end = PathEnd::Failed,
                    _ => {}
                },
            );
            let v = rt.current_velocity();
            let lateral = if slides {
                let (sin, cos) = rt.theta().sin_cos();
                let now = (
                    v.linear * cos - v.lateral * sin,
                    v.linear * sin + v.lateral * cos,
                );
                across_the_way(std::mem::replace(&mut was, now), now, dt)
            } else {
                v.linear * v.angular
            };
            if end == PathEnd::Unfinished {
                worst_jerk = worst_jerk.max((lateral - last).abs() / dt);
                worst_across = worst_across.max(lateral.abs());
            }
            last = lateral;
            worst_off = worst_off.max(off_the_bend(radius, rt.x(), rt.y()));
            if rt.run == RobotRunState::Idle && rt.measured_velocity().speed() < 1e-6 {
                break;
            }
        }
        BendRun {
            jerk: worst_jerk,
            across: worst_across,
            off: worst_off,
            end,
        }
    }

    /// A payload's lateral jerk holds how fast the robot's turn changes where a bend
    /// begins and ends, so the sideways push on the load changes no faster: at
    /// `α ≤ j / v`, the robot turns in earlier or enters slower, and keeps to its
    /// path.
    #[test]
    fn a_payloads_lateral_jerk_holds_the_turn_into_and_out_of_a_bend() {
        let (free, _, end) = lateral_jerk_round_a_bend(1.0, None, 20, false);
        assert_eq!(end, PathEnd::Done);
        let limit = 0.3;
        assert!(free > 2.0 * limit, "the bend alone jerks at {free}");
        let (held, off, end) = lateral_jerk_round_a_bend(1.0, Some(limit), 20, false);
        assert_eq!(end, PathEnd::Done);
        assert!(held <= limit * 1.1, "held to {held}");
        assert!(off < 0.02, "off the path by {off}");
    }

    /// A robot sliding round a bend with one heading holds a payload's lateral jerk
    /// as a turning robot does: its follower turns its way of travel at a rate, in
    /// ahead of the bend and out after it, and its shaper changes that rate no
    /// faster than the jerk allows. It keeps to its path within the join's offset.
    #[test]
    fn a_payloads_lateral_jerk_holds_a_sliding_robots_way_round_a_bend() {
        let offset = crate::path_follower::LegTuning::default().join_offset_m;
        let (free, _, end) = lateral_jerk_round_a_bend(2.0, None, 20, true);
        assert_eq!(end, PathEnd::Done);
        for (radius, limit, period_ms) in [
            (2.0, 0.1, 20),
            (0.5, 0.3, 5),
            (1.0, 1.0, 40),
            (2.0, 1.0, 40),
        ] {
            let (held, off, end) = lateral_jerk_round_a_bend(radius, Some(limit), period_ms, true);
            assert_eq!(end, PathEnd::Done);
            assert!(free > 10.0 * limit, "the bend alone jerks at {free}");
            assert!(
                held <= limit * 1.1,
                "r {radius}, P {period_ms}: held to {held}"
            );
            assert!(
                off <= offset,
                "r {radius}, P {period_ms}: off the path by {off}"
            );
        }
    }

    /// A robot pushes its load across its way by `v·ω`, steering back onto its line
    /// as well as round a bend, whether it turns round the bend or slides along it
    /// with one heading: a payload whose lateral acceleration is held below the
    /// model's own keeps to it throughout, with a lateral jerk or without one, and
    /// the robot keeps within its path's join offset.
    #[test]
    fn a_loads_lateral_acceleration_holds_the_robot_steering_back_too() {
        let limit = 0.2;
        let offset = crate::path_follower::LegTuning::default().join_offset_m;
        for slides in [false, true] {
            let free = carried_round_a_bend(1.0, (None, None), 0.15, 20, slides).across;
            assert!(free > 2.0 * limit, "slides {slides}: free at {free}");
            for (jerk, period_ms) in [(None, 20), (None, 5), (None, 40), (Some(0.3), 20)] {
                for (radius, start_y) in [
                    (1.0, None),
                    (0.5, None),
                    (2.0, None),
                    (2.0, Some(0.15)),
                    (1.0, Some(-0.1)),
                ] {
                    let case = format!(
                        "slides {slides}, jerk {jerk:?}, P {period_ms}, r {radius}, from {start_y:?}"
                    );
                    let held = (jerk, Some(limit));
                    let y = start_y.unwrap_or(0.0);
                    let run = carried_round_a_bend(radius, held, y, period_ms, slides);
                    assert_eq!(run.end, PathEnd::Done, "{case}");
                    assert!(run.across <= limit, "{case}: across at {}", run.across);
                    if start_y.is_none() {
                        assert!(run.off <= offset, "{case}: off the path by {}", run.off);
                    }
                }
            }
        }
    }

    /// Where the model's own lateral acceleration sets a bend's, a payload whose
    /// number is no lower changes nothing: the robot drives its bends, steering
    /// back included, as it does carrying nothing, turning round them or sliding.
    #[test]
    fn a_models_own_lateral_acceleration_drives_a_carrying_robot_as_an_empty_one() {
        for slides in [false, true] {
            for (radius, start_y) in [(1.0, 0.0), (0.5, 0.0), (2.0, 0.15)] {
                let empty = carried_round_a_bend(radius, (None, None), start_y, 20, slides);
                for model_or_above in [0.5, 0.6] {
                    let carried = carried_round_a_bend(
                        radius,
                        (None, Some(model_or_above)),
                        start_y,
                        20,
                        slides,
                    );
                    assert_eq!(
                        carried, empty,
                        "slides {slides}, r {radius}, from {start_y}, held {model_or_above}"
                    );
                }
            }
        }
    }

    /// Measures how a payload's lateral jerk and lateral acceleration hold a bend,
    /// against the bend without them, every period of [`PERIODS`], turning round it
    /// and sliding with one heading, from on the line and from beside it. Run with
    /// `cargo test -p probe-robot --release --lib lateral_jerk_table -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement printed as a table, not a check"]
    fn lateral_jerk_table() {
        let held = [
            (None, None),
            (Some(1.0), None),
            (Some(0.3), None),
            (Some(0.1), None),
            (None, Some(0.2)),
            (Some(0.3), Some(0.2)),
        ];
        let shown = |v: Option<f64>| v.map_or_else(|| "none".to_owned(), |v| format!("{v}"));
        println!(
            "| P, ms | round the bend | radius | from, m | lateral jerk | lateral accel | jerk / allowed | across / allowed | off the path, mm | end |"
        );
        println!("|---|---|---|---|---|---|---|---|---|---|");
        for period_ms in PERIODS {
            for slides in [false, true] {
                let way = if slides { "slides" } else { "turns" };
                for radius in [0.5, 1.0, 2.0] {
                    for (jerk, accel) in held {
                        for start_y in [0.0, 0.15] {
                            if accel.is_none() && start_y > 0.0 {
                                continue;
                            }
                            let run = carried_round_a_bend(
                                radius,
                                (jerk, accel),
                                start_y,
                                period_ms,
                                slides,
                            );
                            let ratio = |measured: f64, limit: Option<f64>, unit: &str| {
                                limit.map_or_else(
                                    || format!("{measured:.3} {unit}"),
                                    |l| format!("{:.3}", measured / l),
                                )
                            };
                            println!(
                                "| {period_ms} | {way} | {radius} | {start_y} | {} | {} | {} | {} | {:.2} | {:?} |",
                                shown(jerk),
                                shown(accel),
                                ratio(run.jerk, jerk, "m/s\u{b3}"),
                                ratio(run.across, accel, "m/s\u{b2}"),
                                run.off * 1e3,
                                run.end,
                            );
                        }
                    }
                }
            }
        }
    }

    /// Held to the creep band by the battery and a payload alike, the robot names
    /// both causes; once the payload's limits rise as it stands, its alarm goes.
    #[test]
    fn a_tie_between_the_battery_and_a_payload_names_both() {
        let mut rt = RobotRuntime::new(make_config().with_field_sets(sized_field_sets()));
        rt.initialize().unwrap();
        let gentle = pinned(|limits| limits.decel_mps2 = Some(0.02));
        rt.set_drive_limits(payload_limits(&rt, vec![gentle]));
        let regen = MotionEnvelope::new_with_regen(f64::INFINITY, f64::INFINITY, 1.0, 0.02);
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(100.0, 0.0)])
            .unwrap();
        for _ in 0..1500 {
            rt.set_field_report(rt.requested_field_set(), 0);
            rt.tick_into(20, regen, &ActiveAlarms::NONE, |_| {});
        }
        let alarms = rt.active_alarms();
        assert!(alarms.contains(codes::SPEED_HELD_BY_BATTERY_REGEN));
        assert!(alarms.contains(codes::SPEED_HELD_BY_PAYLOAD));

        rt.cancel_task();
        rt.set_drive_limits(payload_limits(&rt, vec![]));
        // The cancel slows the robot at the payload's gentle deceleration.
        for _ in 0..5000 {
            rt.set_field_report(rt.requested_field_set(), 0);
            rt.tick_into(
                20,
                MotionEnvelope::UNRESTRICTED,
                &ActiveAlarms::NONE,
                |_| {},
            );
            if rt.run_state() == RobotRunState::Idle {
                break;
            }
        }
        assert_eq!(rt.run_state(), RobotRunState::Idle, "stands");
        rt.tick(20);
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(100.0, 0.0)])
            .unwrap();
        for _ in 0..300 {
            rt.set_field_report(rt.requested_field_set(), 0);
            rt.tick_into(
                20,
                MotionEnvelope::UNRESTRICTED,
                &ActiveAlarms::NONE,
                |_| {},
            );
        }
        assert!(!rt.active_alarms().contains(codes::SPEED_HELD_BY_PAYLOAD));
        assert!(rt.current_velocity().ground_speed() > 0.9);
    }

    /// A payload's jerk gives a trapezoidal profile an S-curve: the acceleration
    /// changes no faster than it allows.
    #[test]
    fn a_payloads_jerk_ramps_the_acceleration() {
        let mut rt = make_runtime();
        rt.set_drive_limits(payload_limits(
            &rt,
            vec![pinned(|limits| limits.jerk_mps3 = Some(1.0))],
        ));
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(20.0, 0.0)])
            .unwrap();
        let (mut last_speed, mut last_accel, mut steepest) = (0.0_f64, 0.0_f64, 0.0_f64);
        for _ in 0..500 {
            rt.tick_into(
                20,
                MotionEnvelope::UNRESTRICTED,
                &ActiveAlarms::NONE,
                |_| {},
            );
            let speed = rt.current_velocity().ground_speed();
            let accel = (speed - last_speed) / 0.02;
            steepest = steepest.max((accel - last_accel).abs() / 0.02);
            (last_speed, last_accel) = (speed, accel);
        }
        assert!(steepest <= 1.0 + 0.05, "{steepest}");
    }

    #[test]
    fn a_standing_robot_raises_no_alarm_for_its_regeneration_limit() {
        let mut rt = RobotRuntime::new(make_config().with_field_sets(sized_field_sets()));
        rt.initialize().unwrap();
        let none = MotionEnvelope::new_with_regen(f64::INFINITY, f64::INFINITY, 1.0, 0.0);
        for _ in 0..50 {
            rt.set_field_report(rt.requested_field_set(), 0);
            rt.tick_into(20, none, &ActiveAlarms::NONE, |_| {});
        }
        assert!(
            !rt.active_alarms()
                .contains(codes::SPEED_HELD_BY_BATTERY_REGEN)
        );
    }

    // ── Legs with an attitude rule ─────────────────────────────

    fn docking_leg(heading: f64, turn_at_start: bool) -> crate::types::Leg {
        crate::types::Leg {
            attitude: crate::types::Attitude::Fixed { heading },
            turn_at_start,
            precise: true,
            speed_limit: None,
        }
    }

    /// Ticks every 10 ms until the task ends; returns its last event.
    fn run_to_end(rt: &mut RobotRuntime, seconds: u64) -> Option<RuntimeEvent> {
        for _ in 0..seconds * 100 {
            for e in rt.tick(10) {
                if matches!(
                    e,
                    RuntimeEvent::NavigationCompleted { .. }
                        | RuntimeEvent::NavigationFailed { .. }
                ) {
                    return Some(e);
                }
            }
        }
        None
    }

    #[test]
    fn a_docking_leg_ends_within_millimetres_through_the_drive() {
        let mut rt = RobotRuntime::new(make_config().with_position(0.0, 0.02, 0.05));
        rt.initialize().unwrap();
        let task = TaskSpec::new(Uuid::new_v4(), "dock");
        let path = vec![Waypoint::new(1.0, 0.0).with_leg(docking_leg(0.0, true))];
        rt.start_navigation(&task, path).unwrap();

        let end = run_to_end(&mut rt, 60);

        assert!(
            matches!(end, Some(RuntimeEvent::NavigationCompleted { task_id }) if task_id == task.task_id),
            "{end:?}"
        );
        assert!((rt.x() - 1.0).abs() <= 0.003, "x {}", rt.x());
        assert!(rt.y().abs() <= 0.003, "y {}", rt.y());
        assert!(
            rt.theta().abs() <= 0.5_f64.to_radians(),
            "heading {}",
            rt.theta()
        );

        // And straight back out, heading kept.
        let back = TaskSpec::new(Uuid::new_v4(), "undock");
        let path = vec![Waypoint::new(0.0, 0.0).with_leg(docking_leg(0.0, false))];
        rt.start_navigation(&back, path).unwrap();
        let end = run_to_end(&mut rt, 60);
        assert!(
            matches!(end, Some(RuntimeEvent::NavigationCompleted { .. })),
            "{end:?}"
        );
        assert!(rt.x().abs() <= 0.003 && rt.y().abs() <= 0.003);
        assert!(rt.theta().abs() <= 1.0_f64.to_radians());
    }

    #[test]
    fn a_path_the_robot_cannot_drive_is_refused_before_anything_moves() {
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "dock");
        // A differential robot facing +x, told to leave toward +y with no turn.
        let path = vec![Waypoint::new(0.0, 1.0).with_leg(docking_leg(FRAC_PI_2, false))];
        let refused = rt.start_navigation(&task, path);
        assert!(
            matches!(
                refused,
                Err(RobotError::PathNotDrivable(PathFault {
                    leg: 0,
                    fault: crate::path_follower::LegFault::NoTurn,
                }))
            ),
            "{refused:?}"
        );
        assert_eq!(rt.run_state(), RobotRunState::Idle);
        assert_eq!(rt.current_task(), None);
        assert!(
            rt.drain_events()
                .iter()
                .any(|e| matches!(e, RuntimeEvent::NavigationRefused { task_id } if *task_id == task.task_id)),
            "the refusal is reported"
        );
    }

    #[test]
    fn a_leg_found_undrivable_on_the_way_drops_the_task_and_stands() {
        let mut rt = make_runtime();
        let task = TaskSpec::new(Uuid::new_v4(), "dock");
        // The free leg ends facing about +x; the next allows no turn to +y.
        let path = vec![
            Waypoint::new(1.0, 0.0),
            Waypoint::new(1.0, 1.0).with_leg(docking_leg(FRAC_PI_2, false)),
        ];
        rt.start_navigation(&task, path).unwrap();

        let end = run_to_end(&mut rt, 60);

        assert!(
            matches!(
                end,
                Some(RuntimeEvent::NavigationFailed { task_id, fault: PathFault { leg: 1, .. }, .. })
                    if task_id == task.task_id
            ),
            "{end:?}"
        );
        assert_eq!(rt.run_state(), RobotRunState::Idle);
        assert_eq!(rt.current_task(), None);
        assert!(rt.current_velocity().is_stopped());
    }

    /// A precise stop reached off its heading drops the task as missed, and says
    /// whether the waypoint left that to the sender to retry.
    #[test]
    fn a_missed_precise_stop_says_whether_its_sender_retries_it() {
        for retry in [false, true] {
            let mut rt = make_runtime();
            let task = TaskSpec::new(Uuid::new_v4(), "dock");
            let end = Waypoint::new(1.0, 0.0).with_leg(docking_leg(0.0, true));
            let end = if retry { end.with_retry_miss() } else { end };
            rt.start_navigation(&task, vec![end]).unwrap();
            for _ in 0..20 {
                rt.tick(10);
            }
            rt.odometry.reset_position(1.0, 0.0, 0.2);

            let ended = run_to_end(&mut rt, 10);

            assert!(
                matches!(
                    ended,
                    Some(RuntimeEvent::NavigationFailed {
                        fault: PathFault {
                            fault: crate::path_follower::LegFault::Missed,
                            ..
                        },
                        retried,
                        ..
                    }) if retried == retry
                ),
                "retry {retry}: {ended:?}"
            );
        }
    }

    /// Limits the fleet sets apply to the path the robot drives: one that strays
    /// past them drops its task; without limits it drives on.
    #[test]
    fn deviation_limits_set_on_the_runtime_watch_the_path() {
        let run = |deviation: Option<LegDeviation>| {
            let mut rt = make_runtime();
            rt.set_leg_deviation(deviation);
            let task = TaskSpec::new(Uuid::new_v4(), "navigate");
            rt.start_navigation(
                &task,
                vec![Waypoint::new(1.0, 0.0), Waypoint::new(1.0, 1.0)],
            )
            .unwrap();
            run_to_end(&mut rt, 200)
        };
        let tight = LegDeviation {
            line_m: 0.001,
            heading_rad: 0.001,
        };
        assert!(
            matches!(
                run(Some(tight)),
                Some(RuntimeEvent::NavigationFailed {
                    fault: PathFault {
                        fault: crate::path_follower::LegFault::Deviated,
                        ..
                    },
                    ..
                })
            ),
            "{:?}",
            run(Some(tight))
        );
        assert!(
            matches!(run(None), Some(RuntimeEvent::NavigationCompleted { .. })),
            "{:?}",
            run(None)
        );
    }

    /// An undocking stage covers the path's first leg alone: past the entry node the
    /// robot drives on without it.
    #[test]
    fn an_undocking_stage_ends_with_the_paths_first_leg() {
        let mut rt = make_runtime();
        rt.set_work_stage(Some(WorkStage::Undocking));
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(
            &task,
            vec![Waypoint::new(1.0, 0.0), Waypoint::new(2.0, 0.0)],
        )
        .unwrap();
        let mut seen = Vec::new();
        for _ in 0..2_000 {
            rt.tick(10);
            seen.push((rt.path_follower.leg_index(), rt.work_stage));
            if rt.path_follower.is_complete() {
                break;
            }
        }
        assert!(
            seen.iter()
                .any(|&(leg, stage)| leg == 0 && stage == Some(WorkStage::Undocking))
        );
        assert!(
            seen.iter()
                .filter(|(leg, _)| *leg > 0)
                .all(|&(_, stage)| stage.is_none()),
            "{seen:?}"
        );
    }

    #[test]
    fn deterministic_runs() {
        let run = || {
            let config = RobotRuntimeConfig::new(Uuid::nil(), Capabilities::new())
                .with_position(0.0, 0.0, 0.0);
            let mut rt = RobotRuntime::new(config);
            rt.initialize().unwrap();
            let task = TaskSpec::new(Uuid::nil(), "navigate");
            rt.start_navigation(&task, vec![Waypoint::new(3.0, 4.0)])
                .unwrap();
            let mut positions = Vec::new();
            for _ in 0..30 {
                rt.tick(100);
                positions.push((rt.x(), rt.y()));
            }
            positions
        };

        let a = run();
        let b = run();
        assert_eq!(a, b, "same input must produce identical trajectories");
    }

    /// A single-steer robot whose wheel is still steering moves along the angle the
    /// wheel has reached, not the one asked for: one tick into a 20° turn from
    /// straight, it turns at the servo's few degrees.
    #[test]
    fn a_robot_whose_wheel_is_still_steering_moves_along_the_angle_it_reached() {
        use crate::kinematics::{ForwardKinematics, SingleSteerFK};

        let mut rt =
            RobotRuntime::new(make_config().with_kinematics(KinematicsModel::SingleSteer, 1.0));
        rt.initialize().unwrap();
        rt.current_velocity = VelocityCommand::new(1.0, 20.0_f64.to_radians().tan());
        rt.move_wheels(20, 0.02);

        let WheelVelocities::SingleSteer {
            steering_angle: reached,
            drive_speed,
        } = rt.drive.feedback()
        else {
            panic!("single steer");
        };
        assert!(reached > 0.0 && reached < 3.0_f64.to_radians(), "{reached}");
        let moved = SingleSteerFK::ideal(1.0).forward(&WheelVelocities::SingleSteer {
            steering_angle: reached,
            drive_speed,
        });
        assert!(
            (rt.measured_velocity.omega - moved.omega).abs() < 1e-12,
            "{:?} vs {moved:?}",
            rt.measured_velocity
        );
        assert!(
            (rt.theta() - moved.omega * 0.02).abs() < 1e-12,
            "{}",
            rt.theta()
        );
    }

    /// The odometry moves by what the drives deliver: a drive that delivers half
    /// its target speed moves the robot half as far as it was asked.
    #[test]
    fn the_odometry_moves_by_what_the_drives_deliver() {
        let mut rt = make_runtime();
        rt.set_drive(Box::new(crate::drive::LaggingDrive::new(
            KinematicsModel::Differential,
            0.0,
            0.0,
            0.5,
        )));
        rt.current_velocity = VelocityCommand::new(1.0, 0.0);
        rt.move_wheels(1000, 1.0);
        assert!((rt.x() - 0.5).abs() < 1e-12, "{}", rt.x());
        assert!((rt.measured_velocity.vx - 0.5).abs() < 1e-12);
    }

    /// The band a payload shakes in, 0.4 to 0.6 m/s, crossed at 0.5 m/s².
    const SHAKES: probe_motion::drive_limits::VibrationBand =
        probe_motion::drive_limits::VibrationBand {
            low_mps: 0.4,
            high_mps: 0.6,
            min_accel_mps2: 0.5,
        };

    /// How a run went by [`SHAKES`]: the time inside it, s; the hardest the speed
    /// changed a moving tick wholly below or above it, m/s²; the gentlest it
    /// slowed a tick wholly inside it, m/s²; the hardest its acceleration
    /// changed, m/s³; the top speed, m/s; and how long the run took, s.
    #[derive(Debug)]
    struct BandRun {
        inside_s: f64,
        away_accel: f64,
        slowing_inside: f64,
        jerk: f64,
        peak: f64,
        total_s: f64,
        end: PathEnd,
    }

    /// Drives a robot of `kinematics` 8 m along a line under `envelope`, a tick
    /// every `period_ms`, carrying a payload that holds it to 1 m/s and its speeding
    /// up and slowing down to 0.2 m/s², shaking in [`SHAKES`] when `shakes`; the
    /// link caps the leg at `link`. `jerk` is the drive profile's linear jerk,
    /// m/s³; `0.0` for none.
    fn band_run(
        kinematics: KinematicsModel,
        period_ms: u32,
        shakes: bool,
        link: Option<f64>,
        envelope: MotionEnvelope,
        jerk: f64,
    ) -> BandRun {
        let mut rt = RobotRuntime::new(make_config().with_kinematics(kinematics, 0.5));
        let mut profile = *rt.shaper.profile();
        profile.linear_jerk = jerk;
        rt.shaper.set_profile(profile);
        rt.initialize().unwrap();
        let mut load = pinned(|limits| {
            limits.speed_mps = Some(1.0);
            limits.accel_mps2 = Some(0.2);
            limits.decel_mps2 = Some(0.2);
        });
        if shakes {
            load.pinned.bands = vec![SHAKES];
        }
        rt.set_drive_limits(payload_limits(&rt, vec![load]));
        let leg = crate::types::Leg {
            speed_limit: link,
            ..crate::types::Leg::FREE
        };
        rt.start_navigation(
            &TaskSpec::new(Uuid::nil(), "navigate"),
            vec![Waypoint::new(8.0, 0.0).with_leg(leg)],
        )
        .unwrap();
        let dt = f64::from(period_ms) / 1000.0;
        let (mut last, mut last_a, mut end) = (0.0_f64, 0.0_f64, PathEnd::Unfinished);
        let mut run = BandRun {
            inside_s: 0.0,
            away_accel: 0.0,
            slowing_inside: f64::INFINITY,
            jerk: 0.0,
            peak: 0.0,
            total_s: 0.0,
            end: PathEnd::Unfinished,
        };
        for _ in 0..60_000 / period_ms {
            rt.tick_into(
                u64::from(period_ms),
                envelope,
                &ActiveAlarms::NONE,
                |e| match e {
                    RuntimeEvent::NavigationCompleted { .. } => end = PathEnd::Done,
                    RuntimeEvent::NavigationFailed { .. } => end = PathEnd::Failed,
                    _ => {}
                },
            );
            let v = rt.current_velocity().ground_speed();
            let (low, high) = (SHAKES.low_mps + 1e-6, SHAKES.high_mps - 1e-6);
            if v > low && v < high {
                run.inside_s += dt;
            }
            // The last tick's snap to a stop is the shaper's dead zone, not a rate.
            let a = (v - last) / dt;
            if v > 0.0 && ((v <= low && last <= low) || (v >= high && last >= high)) {
                run.away_accel = run.away_accel.max(a.abs());
            }
            // Held at the low end, within the slack a jerk-limited ramp eases back
            // from, is not inside.
            let crossing = |s: f64| s > SHAKES.low_mps + 0.002 && s < high;
            if crossing(v) && crossing(last) && a < 0.0 {
                run.slowing_inside = run.slowing_inside.min(-a);
            }
            if v > 0.0 {
                run.jerk = run.jerk.max(((a - last_a) / dt).abs());
            }
            run.peak = run.peak.max(v);
            (last, last_a) = (v, a);
            run.total_s += dt;
            if end != PathEnd::Unfinished && rt.measured_velocity().speed() < 1e-6 {
                break;
            }
        }
        run.end = end;
        run
    }

    /// A robot never cruises in a band its payload shakes in, and crosses it at the
    /// band's acceleration where its payload holds it to less: it spends less than
    /// half the time inside, and away from the band keeps to the payload's rate.
    ///
    /// A profile with jerk gains less: the rate builds up before the band and
    /// eases back past it, as fast as the jerk lets it, so the robot crosses at it
    /// from end to end.
    #[test]
    fn a_band_is_crossed_at_its_rate_above_the_payloads() {
        let free = MotionEnvelope::UNRESTRICTED;
        let drive = KinematicsModel::Differential;
        let plain = band_run(drive, 20, false, None, free, 0.0);
        let banded = band_run(drive, 20, true, None, free, 0.0);
        assert_eq!(plain.end, PathEnd::Done);
        assert_eq!(banded.end, PathEnd::Done);
        assert!((banded.peak - 1.0).abs() < 1e-6, "{banded:?}");
        assert!(plain.inside_s > 1.8, "{plain:?}");
        assert!(banded.inside_s < 0.5 * plain.inside_s, "{banded:?}");
        assert!(banded.away_accel <= 0.2 + 1e-6, "{banded:?}");

        let plain = band_run(drive, 20, false, None, free, 1.0);
        let banded = band_run(drive, 20, true, None, free, 1.0);
        assert_eq!(banded.end, PathEnd::Done);
        assert!(
            banded.inside_s < 0.7 * plain.inside_s,
            "{plain:?} {banded:?}"
        );
    }

    /// Slowing down under a jerk onto the end of its path, a robot crosses a band
    /// at the band's rate from end to end, though the slowdown it plans onto the
    /// end is gentler, and builds that rate up and eases it back outside the band
    /// at the jerk, at every period.
    #[test]
    fn slowing_down_under_a_jerk_crosses_a_band_at_its_rate_from_end_to_end() {
        for period_ms in PERIODS {
            let run = band_run(
                KinematicsModel::Differential,
                period_ms,
                true,
                None,
                MotionEnvelope::UNRESTRICTED,
                1.0,
            );
            assert_eq!(run.end, PathEnd::Done, "P {period_ms}");
            assert!(
                run.slowing_inside >= SHAKES.min_accel_mps2 - 1e-6,
                "P {period_ms}: {run:?}"
            );
            assert!(run.jerk <= 1.0 * 1.1, "P {period_ms}: {run:?}");
        }
    }

    /// A slower leg whose link speed falls in a band is slowed into at the band's
    /// low end under a jerk: the robot is down to it as the leg begins, never
    /// inside the band on it.
    #[test]
    fn a_link_speed_in_a_band_is_slowed_into_at_its_low_end() {
        for period_ms in PERIODS {
            let mut rt = RobotRuntime::new(make_config());
            let mut profile = *rt.shaper.profile();
            profile.linear_jerk = 1.0;
            rt.shaper.set_profile(profile);
            rt.initialize().unwrap();
            let mut load = pinned(|limits| {
                limits.speed_mps = Some(1.0);
                limits.accel_mps2 = Some(0.2);
                limits.decel_mps2 = Some(0.2);
            });
            load.pinned.bands = vec![SHAKES];
            rt.set_drive_limits(payload_limits(&rt, vec![load]));
            let slow = crate::types::Leg {
                speed_limit: Some(0.5),
                ..crate::types::Leg::FREE
            };
            rt.start_navigation(
                &TaskSpec::new(Uuid::nil(), "navigate"),
                vec![
                    Waypoint::new(6.0, 0.0),
                    Waypoint::new(10.0, 0.0).with_leg(slow),
                ],
            )
            .unwrap();
            let mut on_slow = 0.0_f64;
            for _ in 0..60_000 / period_ms {
                rt.tick_into(
                    u64::from(period_ms),
                    MotionEnvelope::UNRESTRICTED,
                    &ActiveAlarms::NONE,
                    |_| {},
                );
                if rt.path_follower.leg_index() == 1 {
                    on_slow = on_slow.max(rt.current_velocity().ground_speed());
                }
            }
            // Within the slack a jerk-limited ramp eases back from rather than snap.
            assert!(
                on_slow <= SHAKES.low_mps + 0.002,
                "P {period_ms}: {on_slow}"
            );
        }
    }

    /// A robot whose battery takes back too little to slow down through a band at
    /// its rate does not enter it: it drives at the band's low end.
    #[test]
    fn a_robot_that_cannot_slow_through_a_band_stays_below_it() {
        let regen = MotionEnvelope::new_with_regen(f64::INFINITY, f64::INFINITY, 1.0, 0.3);
        let run = band_run(KinematicsModel::Differential, 20, true, None, regen, 0.0);
        assert_eq!(run.end, PathEnd::Done);
        assert!((run.peak - SHAKES.low_mps).abs() < 1e-9, "{run:?}");
        assert!(run.inside_s < 1e-9, "{run:?}");
    }

    /// Speeding up toward a band it cannot cross under its payload's gentle jerk,
    /// where crossing would rise to a sharper one, a robot is judged early enough
    /// to ease off onto the band's low end, not past it.
    #[test]
    fn a_robot_easing_off_under_a_jerk_stays_below_a_band_it_cannot_cross() {
        let regen = MotionEnvelope::new_with_regen(f64::INFINITY, f64::INFINITY, 1.0, 0.3);
        for period_ms in PERIODS {
            let mut rt = make_runtime();
            let mut load = pinned(|limits| {
                limits.speed_mps = Some(1.0);
                limits.accel_mps2 = Some(0.2);
                limits.jerk_mps3 = Some(0.5);
            });
            load.pinned.bands = vec![SHAKES];
            rt.set_drive_limits(payload_limits(&rt, vec![load]));
            rt.start_navigation(
                &TaskSpec::new(Uuid::nil(), "navigate"),
                vec![Waypoint::new(8.0, 0.0)],
            )
            .unwrap();
            let mut peak = 0.0_f64;
            for _ in 0..30_000 / period_ms {
                rt.tick_into(u64::from(period_ms), regen, &ActiveAlarms::NONE, |_| {});
                peak = peak.max(rt.current_velocity().ground_speed());
            }
            // Within the slack a jerk-limited ramp eases back from rather than snap.
            assert!(peak <= SHAKES.low_mps + 0.002, "P {period_ms}: {peak}");
        }
    }

    /// A band past [`SHAKES`], nearer than the robot eases [`SHAKES`]'s rate off
    /// in, is judged with it, at every period. One the robot cannot reach the rate
    /// of it would only ease into after crossing [`SHAKES`]: it holds below both.
    /// One it can, it crosses at that rate from end to end, run on from
    /// [`SHAKES`]'s without easing back in between.
    #[test]
    fn a_band_within_the_tail_of_another_is_judged_before_it_is_reached() {
        // Slowing down at no more than 0.7 m/s².
        let regen = MotionEnvelope::new_with_regen(f64::INFINITY, f64::INFINITY, 1.0, 0.7);
        for period_ms in PERIODS {
            for (min_accel_mps2, crosses) in [(0.9, false), (0.6, true)] {
                let next = probe_motion::drive_limits::VibrationBand {
                    low_mps: 0.7,
                    high_mps: 0.8,
                    min_accel_mps2,
                };
                let mut rt = RobotRuntime::new(make_config());
                let mut profile = *rt.shaper.profile();
                profile.linear_jerk = 1.0;
                rt.shaper.set_profile(profile);
                rt.initialize().unwrap();
                let mut load = pinned(|limits| {
                    limits.speed_mps = Some(1.0);
                    limits.accel_mps2 = Some(0.2);
                    limits.decel_mps2 = Some(0.2);
                });
                load.pinned.bands = vec![SHAKES, next];
                rt.set_drive_limits(payload_limits(&rt, vec![load]));
                rt.start_navigation(
                    &TaskSpec::new(Uuid::nil(), "navigate"),
                    vec![Waypoint::new(8.0, 0.0)],
                )
                .unwrap();
                let dt = f64::from(period_ms) / 1000.0;
                let (mut peak, mut last, mut rising_inside) = (0.0_f64, 0.0_f64, f64::INFINITY);
                let inside = |s: f64| s > next.low_mps + 1e-6 && s < next.high_mps - 1e-6;
                for _ in 0..30_000 / period_ms {
                    rt.tick_into(u64::from(period_ms), regen, &ActiveAlarms::NONE, |_| {});
                    let v = rt.current_velocity().ground_speed();
                    let a = (v - last) / dt;
                    if inside(v) && inside(last) && a > 0.0 {
                        rising_inside = rising_inside.min(a);
                    }
                    peak = peak.max(v);
                    last = v;
                }
                let at = format!("P {period_ms} · {min_accel_mps2}");
                if crosses {
                    assert!((peak - 1.0).abs() < 1e-3, "{at}: {peak}");
                    assert!(
                        rising_inside >= min_accel_mps2 - 1e-6,
                        "{at}: {rising_inside}"
                    );
                } else {
                    // Within the slack a jerk-limited ramp eases back from.
                    assert!(peak <= SHAKES.low_mps + 0.002, "{at}: {peak}");
                }
            }
        }
    }

    /// A laden robot whose load narrows how fast its turn may change backs out of
    /// a dock, turns about on the spot and drives off, at every period. Onto a
    /// precise leg it ends the turn wound down and departs turning no more; onto
    /// one that holds a heading but is not precise it departs inside the departure
    /// angle, what is left of the turn winding down within it as it holds the
    /// line; onto one that sets none it departs short of the heading, still
    /// turning toward it, as a robot turning first then driving does. Either way
    /// it never turns past the heading: a turn ended at the heading but still
    /// spinning would carry on past it, as fast as the narrowed deceleration lets
    /// it slow, onto a path deviation.
    #[test]
    fn a_laden_robot_ends_a_turn_about_wound_down_and_departs_on_its_heading() {
        let tuning = crate::path_follower::LegTuning::default();
        let tangent = crate::types::Attitude::Tangent { offset: 0.0 };
        for (attitude, precise, within) in [
            (tangent, true, Some(tuning.align_rad)),
            (tangent, false, Some(tuning.depart_rad)),
            (crate::types::Attitude::Free, false, None),
        ] {
            for period_ms in PERIODS {
                let case = format!("{attitude:?}, precise {precise}, P {period_ms}");
                let (departed, past) = laden_turn_about(attitude, precise, period_ms);
                if let Some(within) = within {
                    // What is left of the turn winds down within the angle it ends inside.
                    let winds = departed * departed / (2.0 * 0.257);
                    assert!(
                        winds <= within,
                        "{case}: departs turning at {departed} rad/s"
                    );
                }
                assert!(past <= 1_f64.to_radians(), "{case}: turns {past} rad past");
            }
        }
    }

    /// Drives a robot laden as [`a_laden_robot_ends_a_turn_about_wound_down_and_departs_on_its_heading`]
    /// tells back out of a dock and about onto a leg of `attitude`, `precise` or
    /// not, a tick every `period_ms`, returning how fast it turned as it drove
    /// off, rad/s, and the farthest it turned past the leg's heading, rad.
    fn laden_turn_about(
        attitude: crate::types::Attitude,
        precise: bool,
        period_ms: u32,
    ) -> (f64, f64) {
        use std::f64::consts::PI;
        let mut rt =
            RobotRuntime::new(make_config().with_kinematics(KinematicsModel::Differential, 0.5));
        rt.initialize().unwrap();
        let load = pinned(|limits| {
            limits.angular_accel_radps2 = Some(0.257);
            limits.jerk_mps3 = Some(0.5);
        });
        rt.set_drive_limits(payload_limits(&rt, vec![load]));
        let back = crate::types::Leg {
            attitude: crate::types::Attitude::Tangent { offset: PI },
            ..crate::types::Leg::FREE
        };
        let off = crate::types::Leg {
            attitude,
            turn_at_start: true,
            precise,
            ..crate::types::Leg::FREE
        };
        rt.start_navigation(
            &TaskSpec::new(Uuid::nil(), "navigate"),
            vec![
                Waypoint::new(-3.6, 0.0).with_leg(back),
                Waypoint::new(-8.6, 0.0).with_leg(off),
            ],
        )
        .unwrap();
        let (mut end, mut departed, mut past) = (None, None, 0.0_f64);
        for _ in 0..60_000 / period_ms {
            rt.tick_into(
                u64::from(period_ms),
                MotionEnvelope::UNRESTRICTED,
                &ActiveAlarms::NONE,
                |e| match e {
                    RuntimeEvent::NavigationCompleted { .. } => end = Some(PathEnd::Done),
                    RuntimeEvent::NavigationFailed { .. } => end = Some(PathEnd::Failed),
                    _ => {}
                },
            );
            let vel = rt.current_velocity();
            if rt.path_follower.leg_index() == 1 {
                if vel.linear.abs() > 1e-9 {
                    departed.get_or_insert(vel.angular);
                }
                // Turning up from 0 to π, past it reads as short of it the other way.
                past = past.max(-kinematics::delta_theta(rt.theta(), PI));
            }
            if end.is_some() {
                break;
            }
        }
        assert_eq!(end, Some(PathEnd::Done), "{attitude:?}, P {period_ms}");
        (departed.unwrap(), past)
    }

    /// A safety grade holds the speed the robot cruises at, not the steps it slows to
    /// a stop by: under the warning grade a robot cruising at the grade's 0.7 m/s lands
    /// on every step its braking curve plans below that, as it does with no grade,
    /// rather than asked on each held step for half of it.
    #[test]
    fn a_safety_grade_holds_the_cruise_and_leaves_the_braking_curve() {
        let run = |graded: bool| {
            let table =
                AlarmTable::catalog().with_grade(codes::BMS_CELL_OV_WARNING, AlarmGrade::Warning);
            let mut rt = RobotRuntime::new(make_config().with_alarm_table(table));
            let mut profile = *rt.shaper.profile();
            profile.linear_jerk = 2.0;
            rt.shaper.set_profile(profile);
            rt.initialize().unwrap();
            rt.start_navigation(
                &TaskSpec::new(Uuid::nil(), "navigate"),
                vec![Waypoint::new(8.0, 0.0)],
            )
            .unwrap();
            let mut alarms = ActiveAlarms::NONE;
            if graded {
                alarms.raise(codes::BMS_CELL_OV_WARNING);
            }
            let (mut steps, mut missed) = (0, Vec::new());
            for _ in 0..3_000 {
                let mut done = false;
                rt.tick_into(20, MotionEnvelope::UNRESTRICTED, &alarms, |e| {
                    done |= matches!(e, RuntimeEvent::NavigationCompleted { .. });
                });
                let speed = rt.current_velocity().ground_speed();
                // Steps down to the settling speed: the last ones close on the node
                // at it, and the robot stands from there, the tick the path ends.
                let settle = crate::path_follower::LegTuning::default().settle_mps;
                if let Some((step, _)) = rt.path_follower.planned_step()
                    && !done
                    && step < 0.7 - 1e-6
                    && step > settle + 1e-6
                {
                    steps += 1;
                    if (speed - step).abs() > 1e-9 {
                        missed.push((step, speed));
                    }
                }
                if done {
                    return (steps, missed);
                }
            }
            panic!("the path never ended");
        };
        for graded in [false, true] {
            let (steps, missed) = run(graded);
            assert!(steps > 20, "graded {graded}: {steps} steps planned");
            assert!(
                missed.is_empty(),
                "graded {graded}: {} of {steps} steps missed (planned, driven): {:?}",
                missed.len(),
                &missed[..missed.len().min(6)]
            );
        }
    }

    /// A safety grade that slows the robot into a band holds it at the band's low
    /// end, and slows it there as its payload lets it: the band's rate is not asked
    /// of a slowdown safety calls, nor taken over from the slowdown a robot under a
    /// jerk plans onto the end of its path.
    #[test]
    fn a_safety_slowdown_does_not_cross_at_the_bands_rate() {
        for (jerk, far) in [(0.0, 100.0), (1.0, 100.0), (1.0, 9.4)] {
            safety_slowdown_into_a_band(jerk, far);
        }
    }

    /// Drives a robot of linear jerk `jerk` (m/s³, `0.0` for none) toward a stop
    /// `far` metres on, under the warning grade from 10 s on, and checks it slows
    /// as its payload lets it.
    fn safety_slowdown_into_a_band(jerk: f64, far: f64) {
        let table =
            AlarmTable::catalog().with_grade(codes::BMS_CELL_OV_WARNING, AlarmGrade::Warning);
        let mut rt = RobotRuntime::new(make_config().with_alarm_table(table));
        let mut profile = *rt.shaper.profile();
        profile.linear_jerk = jerk;
        rt.shaper.set_profile(profile);
        rt.initialize().unwrap();
        let mut load = pinned(|limits| {
            limits.speed_mps = Some(1.0);
            limits.accel_mps2 = Some(0.2);
            limits.decel_mps2 = Some(0.2);
        });
        load.pinned.bands = vec![SHAKES];
        rt.set_drive_limits(payload_limits(&rt, vec![load]));
        rt.start_navigation(
            &TaskSpec::new(Uuid::nil(), "navigate"),
            vec![Waypoint::new(far, 0.0)],
        )
        .unwrap();
        drive(&mut rt, &ActiveAlarms::NONE, 10_000);
        let case = format!("jerk {jerk}, {far} m");
        if far > 50.0 {
            // Within the slack a jerk-limited ramp eases back from rather than snap.
            let v = rt.current_velocity().ground_speed();
            assert!((v - 1.0).abs() <= 0.002, "{case}: {v}");
        }

        let mut warning = ActiveAlarms::NONE;
        warning.raise(codes::BMS_CELL_OV_WARNING);
        let mut hardest = 0.0_f64;
        for _ in 0..250 {
            let before = rt.current_velocity().ground_speed();
            rt.tick_into(20, MotionEnvelope::UNRESTRICTED, &warning, |_| {});
            let after = rt.current_velocity().ground_speed();
            // The last tick's snap to a stop is the shaper's dead zone, not a rate.
            if after > 0.0 {
                hardest = hardest.max((before - after) / 0.02);
            }
        }
        assert!(hardest <= 0.2 + 1e-6, "{case}: {hardest}");
        if far > 50.0 {
            // Within the slack a jerk-limited ramp eases back from rather than snap.
            let held = rt.current_velocity().ground_speed() - SHAKES.low_mps;
            assert!(held.abs() <= 0.002, "{case}: {held}");
        }
    }

    /// A link whose speed falls in a band is driven at the band's low end.
    #[test]
    fn a_link_speed_in_a_band_drops_to_its_low_end() {
        let run = band_run(
            KinematicsModel::Differential,
            20,
            true,
            Some(0.5),
            MotionEnvelope::UNRESTRICTED,
            0.0,
        );
        assert_eq!(run.end, PathEnd::Done);
        assert!((run.peak - SHAKES.low_mps).abs() < 1e-9, "{run:?}");
    }

    /// Measures how a robot crosses [`SHAKES`], against a payload that does not
    /// shake, every period of [`PERIODS`], on a profile without jerk and one with.
    /// Run with
    /// `cargo test -p probe-robot --release --lib vibration_band_table -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement printed as a table, not a check"]
    fn vibration_band_table() {
        let free = MotionEnvelope::UNRESTRICTED;
        let regen = MotionEnvelope::new_with_regen(f64::INFINITY, f64::INFINITY, 1.0, 0.3);
        let cases = [
            ("no band", false, None, free),
            ("band", true, None, free),
            ("band, regen 0.3", true, None, regen),
            ("band, link 0.5", true, Some(0.5), free),
        ];
        println!(
            "| P, ms | drive | jerk | case | inside, s | away, m/s² | top, m/s | run, s | end |"
        );
        println!("|---|---|---|---|---|---|---|---|---|");
        for period_ms in PERIODS {
            for kinematics in [KinematicsModel::Differential, KinematicsModel::Mecanum] {
                for jerk in [0.0, 1.0] {
                    for (case, shakes, link, envelope) in cases {
                        let run = band_run(kinematics, period_ms, shakes, link, envelope, jerk);
                        println!(
                            "| {period_ms} | {kinematics:?} | {jerk} | {case} | {:.2} | {:.3} | {:.3} | {:.2} | {:?} |",
                            run.inside_s, run.away_accel, run.peak, run.total_s, run.end
                        );
                    }
                }
            }
        }
    }

    mod blocked;
    mod drive_drill;
    mod field_flip;
    mod ladder_jerk;
    mod node_stand;
    mod slowed_off_automatic;
    mod steer_check;
    mod stop_overrun;
    mod uturn_climb;
}
