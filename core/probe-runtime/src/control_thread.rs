//! `ControlThread` — fixed-interval robot control loop (20 ms, RT-mid).
//!
//! Reads the latest outputs from algorithm threads (`watch` channels),
//! applies safety limits, and drives [`RobotRuntime::tick`].
//!
//! Also spawns the algorithm threads that run port plugins at their own
//! cadences, publishing results through [`WatchSender`].

use std::thread::{self, JoinHandle};

use assert_no_alloc::{assert_no_alloc, permit_alloc};

use probe_localization::{LocalizationEstimate, LocalizationInput, LocalizationPort, PoseQuality};
use probe_navigation::{NavigationInput, NavigationOutput, NavigationPort};
use probe_perception::{PerceptionInput, PerceptionOutput, PerceptionPort};
use probe_robot::MotionEnvelope;
use probe_robot::alarm::{ActiveAlarms, codes};
use probe_robot::runtime::{RobotRuntime, RobotRuntimeConfig, RuntimeEvent};
use probe_robot::self_check::{CheckItem, CheckOccasion, CheckStep, SelfCheck, StepState};
use probe_robot::types::{Pose, RobotVelocity, Waypoint};
use probe_robot::{RobotFaultState, RobotModeState, RobotRunState};
use uuid::Uuid;

use crate::joystick_thread::SharedJoystickState;
use crate::pose_follow::{Follow, Found, Heard, PoseFollow, Wheels};
use crate::safety_thread::{BootVerdict, ResetFrontier, SafetyInputs};
use crate::thread::{
    HealthReader, Heartbeat, RuntimeHealthSnapshot, SharedHealth, ShutdownSignal, TickTimer,
};
use probe_robot::system_reset::{ResetButton, ResetPress};

// ── Latest-value channel ────────────────────────────────────────────────

/// Sender side of a "latest value" channel: an unread value is overwritten and
/// the receiver sees only the most recent one. Wait-free, no lock.
pub struct WatchSender<T> {
    tx: crate::exchange::LatestWriter<Option<T>>,
}

impl<T: Copy> WatchSender<T> {
    /// Send the latest value, replacing any unconsumed previous value.
    pub fn send_latest(&mut self, value: T) {
        self.tx.publish(Some(value));
    }
}

/// Receiver side of a "latest value" channel.
pub struct WatchReceiver<T> {
    rx: crate::exchange::LatestReader<Option<T>>,
    last: Option<T>,
}

impl<T: Copy> WatchReceiver<T> {
    /// The most recent value sent, or `None` before the first send.
    /// Wait-free, no lock.
    pub fn latest(&mut self) -> Option<&T> {
        self.last = self.rx.read();
        self.last.as_ref()
    }
}

/// Create a latest-value channel pair.
#[must_use]
pub fn watch_channel<T: Copy + Send>() -> (WatchSender<T>, WatchReceiver<T>) {
    let (tx, rx) = crate::exchange::latest(None);
    (WatchSender { tx }, WatchReceiver { rx, last: None })
}

// ── Command channel ────────────────────────────────────────────────────

/// Commands sent to the `ControlThread` from the `AsyncBridge`.
#[derive(Debug, Clone)]
pub enum ControlCommand {
    /// Initialize the robot (Initializing → Idle).
    Initialize,
    /// Start navigation with waypoints, driven only as far as the first
    /// `released` of them when `Some`, or more where a release for this path
    /// came ahead of it; `None` drives the path whole.
    ///
    /// The release rides on the start rather than a [`Self::ReleasePath`] sent
    /// just before it: a release for another path could land between the two
    /// and take the runtime's one slot for an early release, and the path would
    /// start unreleased and be driven whole, onto nodes the fleet gave to others.
    StartNavigation {
        task_id: uuid::Uuid,
        waypoints: Vec<probe_robot::types::Waypoint>,
        released: Option<usize>,
    },
    /// Let the robot drive only the first `count` waypoints of task `task_id`'s
    /// path, or more of it where it held fewer. One that reaches the runtime
    /// ahead of the path's `StartNavigation` holds for that path from its start.
    /// See [`probe_robot::RobotRuntime::release_path`].
    ReleasePath { task_id: uuid::Uuid, count: usize },
    /// Hold the robot's speed to at most `cap_mmps` (mm/s) for the fleet task it
    /// took as its `take`-th, or lift the cap where it is `None`. See
    /// [`probe_robot::RobotRuntime::set_fleet_speed_cap`].
    SpeedCap { take: u64, cap_mmps: Option<u32> },
    /// The fleet task the robot took as its `take`-th ended: lift its flow cap,
    /// unless the cap held is a later take's. See
    /// [`probe_robot::RobotRuntime::end_fleet_speed_cap`].
    SpeedCapEnd { take: u64 },
    /// Emergency stop. [`crate::async_bridge::AsyncHandle::send`] raises it on
    /// the safety inputs before queueing, so a full queue cannot hold it back.
    EmergencyStop,
    /// Clear the emergency stop and the work faults: those `through` covers, or
    /// every one so far when `None`. The async handle fills it at send time, so a
    /// stop raised or a fault reported after the clear was sent is not taken back
    /// with it.
    ClearEmergencyStop {
        through: Option<crate::safety_thread::ResetFrontier>,
    },
    /// Let go of the emergency stop software asked for, by the requests `through`
    /// covers, and stand on held as after a [`Self::Hold`]. Nothing is let go where
    /// anything else stops the robot ([`probe_robot::RobotRuntime::stopped_by`]) or a
    /// newer stop came. The async handle fills `through` as for
    /// [`Self::ClearEmergencyStop`].
    ReleaseStop {
        through: Option<crate::safety_thread::ResetFrontier>,
    },
    /// Cancel current task.
    CancelTask,
    /// The fleet holds the robot still (`true`) or lets it go on: its pause.
    Hold(bool),
    /// The robot's own work at equipment holds it still on its path (`true`) or
    /// lets it go on; apart from the fleet's hold, so neither lifts the other.
    HoldForWork(bool),
    /// The stage of work at equipment the handshake is in, for choosing the
    /// safety field set; `None` once the work is over.
    SetWorkStage(Option<probe_robot::WorkStage>),
    /// Give the start warning before the robot next drives off in automatic,
    /// however briefly it stood. Sent ahead of the path it warns. See
    /// [`probe_robot::RobotRuntime::warn_next_start`].
    WarnNextStart,
    /// Where a person says the robot stands. A robot that does not know its place
    /// looks for itself around it; one that knows, or that moves, drops it.
    SetPose(Pose),
    /// Set navigation goal for `NavigationPort` plugin.
    SetGoal { goal: Pose },
    /// Cancel navigation goal.
    CancelGoal,
    /// How far the robot may stray from its legs, as the fleet set it from the
    /// robot's model; `None` watches nothing. See ADR-088.
    SetLegDeviation(Option<probe_robot::LegDeviation>),
    /// How the robot drives legs with an attitude rule: sent ahead of the paths of a
    /// take, so they are driven by what the take was judged by.
    SetLegTuning(probe_robot::LegTuning),
    /// When and how long the robot warns before a start, from the next one on.
    SetStartWarning(probe_robot::StartWarningConfig),
    /// How long the robot is blocked by its software protective field before that alarm
    /// rises to a danger, ms.
    SetBlockedDanger(u32),
    /// How long a press of the reset button asks for a system reset, ms, from the
    /// next press on.
    SetLongPress(u64),
    /// The limits the robot drives by for what it carries, with their ceiling.
    /// Boxed: they are far larger than any other command. See ADR-099.
    SetDriveLimits(Box<probe_robot::payload_limits::CarriedLimits>),
    /// Check the steering standing still: the robot's own check after a charge,
    /// [`DutySample::steer_check`] tells what it found. See ADR-090.
    CheckSteering,
}

// ── Queues ─────────────────────────────────────────────────────────────
//
// Wait-free single-producer single-consumer rings (ADR-078): no lock, no
// allocation after start-up. A full ring refuses the item instead of waiting.

const COMMAND_QUEUE_CAPACITY: usize = 64;
/// A full event ring drops the event, so it is sized far past what the async
/// bridge's 10 ms drain leaves behind (about 40 bytes an event).
const EVENT_QUEUE_CAPACITY: usize = 1024;

/// The one producer of [`ControlCommand`]s.
pub struct CommandSender(pub(crate) rtrb::Producer<ControlCommand>);

impl CommandSender {
    /// Queues a command without waiting.
    ///
    /// # Errors
    /// Hands the command back when the queue is full.
    pub fn send(&mut self, cmd: ControlCommand) -> Result<(), ControlCommand> {
        self.0.push(cmd).map_err(|rtrb::PushError::Full(cmd)| cmd)
    }
}

/// The one consumer of [`RuntimeEvent`]s.
pub struct EventReceiver(pub(crate) rtrb::Consumer<RuntimeEvent>);

impl EventReceiver {
    /// The oldest queued event, if any. Never waits.
    pub fn try_recv(&mut self) -> Option<RuntimeEvent> {
        self.0.pop().ok()
    }
}

/// The robot's latest motion, published every control tick as a latest value:
/// a continuous value never goes through a queue.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionSample {
    pub pose: Pose,
    /// Speed the runtime commands (m/s).
    pub speed: f64,
    /// How fast the robot moved over the last tick as its odometry measured it,
    /// in its own frame.
    pub velocity: RobotVelocity,
    /// What the robot drove by over the last tick beside its payload limits.
    pub drive: probe_robot::payload_limits::DriveOverlay,
}

/// What the robot is doing, published every control tick next to [`MotionSample`]. The
/// state change events say when an axis moved and can be lost to a lagging subscriber;
/// this says what holds now.
#[derive(Debug, Clone, Copy, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is a separate fact the robot reports, and any may hold with any"
)]
pub struct DutySample {
    pub run: RobotRunState,
    pub fault: RobotFaultState,
    /// The task the runtime holds, if any.
    pub task: Option<Uuid>,
    /// A pausing alarm holds the robot still, counting its resume hold.
    pub paused: bool,
    /// The fleet holds the robot still for traffic.
    pub held: bool,
    /// The operating mode a person set.
    pub mode: RobotModeState,
    /// The robot knows where it stands: the localization found the pose and has
    /// not lost it since. A runtime that does not wait for a first pose counts as
    /// localized from the start.
    pub localized: bool,
    /// The battery's state of charge, in `[0.0, 1.0]`; `None` while it is not known:
    /// before the first tick, and on a robot whose battery is a device until the
    /// device gives its first frame and while it is silent.
    pub battery: Option<f32>,
    /// The task whose path the runtime holds and the index of the waypoint it
    /// drives to next, kept once the path is driven
    /// ([`RobotRuntime::path_progress`]): next to the task, so the two are read
    /// from the same tick.
    pub path: Option<(Uuid, usize)>,
    /// Where the robot's steering checks stand: the latest one's round, and what
    /// it found once it has.
    pub steer_check: probe_robot::steer_check::SteerCheckReport,
    /// The robot holds `task` but a person moved it off the path it drives for it:
    /// it stands and waits for another ([`RobotRuntime::awaits_route`]).
    pub awaits_route: bool,
    /// What keeps the robot stopped beside a stop software asked for
    /// ([`RobotRuntime::stopped_by`]).
    pub stopped_by: Option<probe_robot::StopCause>,
}

impl DutySample {
    /// Starting up, no fault, no task: the value before the first tick.
    pub const START: Self = Self {
        run: RobotRunState::Initializing,
        fault: RobotFaultState::None,
        task: None,
        paused: false,
        held: false,
        mode: RobotModeState::Unknown,
        localized: false,
        battery: None,
        path: None,
        steer_check: probe_robot::steer_check::SteerCheckReport::NONE,
        awaits_route: false,
        stopped_by: None,
    };
}

impl MotionSample {
    /// At the origin, standing still: the value before the first tick.
    pub const REST: Self = Self {
        pose: Pose::ORIGIN,
        speed: 0.0,
        velocity: RobotVelocity::ZERO,
        drive: probe_robot::payload_limits::DriveOverlay::OPEN,
    };
}

/// Paths the control loop replaced or refused wait here to be freed off the
/// real-time path. Navigation commands are rare; a full ring frees in place.
const RETIRE_QUEUE_CAPACITY: usize = 16;

/// Reports of the drive limits the loop applies, newest last. They change only
/// when the limits do; a full ring keeps the newest back, which the runtime still
/// holds, for the next tick.
const REPORT_QUEUE_CAPACITY: usize = 8;

/// The async side of the control thread: its command and event queues, the
/// latest motion and raised alarms, and the ring returning buffers the loop no
/// longer holds. The async bridge takes it whole.
pub struct ControlLink {
    pub commands: CommandSender,
    pub events: EventReceiver,
    pub motion: WatchReceiver<MotionSample>,
    /// Every alarm raised as of the latest tick. The alarm events say when one
    /// changed; this says what holds now, so an event lost to a full queue is
    /// made good on the next read.
    pub alarms: WatchReceiver<ActiveAlarms>,
    pub duty: WatchReceiver<DutySample>,
    /// The start-up check: running, or as it finished.
    pub self_check: WatchReceiver<SelfCheck>,
    /// What the loop counts for the lifetime counters.
    pub tally: std::sync::Arc<crate::tally::Tally>,
    retired: rtrb::Consumer<Vec<Waypoint>>,
    reports: rtrb::Consumer<std::sync::Arc<probe_robot::payload_limits::DriveLimitsReport>>,
}

impl ControlLink {
    /// Frees the paths the control loop handed back.
    pub fn free_retired(&mut self) {
        while self.retired.pop().is_ok() {}
    }

    /// The newest report of the drive limits the loop applies since the last
    /// call, if any.
    pub fn latest_drive_report(
        &mut self,
    ) -> Option<std::sync::Arc<probe_robot::payload_limits::DriveLimitsReport>> {
        let mut latest = None;
        while let Ok(report) = self.reports.pop() {
            latest = Some(report);
        }
        latest
    }
}

/// The control loop's ends of the same queues.
pub(crate) struct LoopEnds {
    pub(crate) commands: rtrb::Consumer<ControlCommand>,
    pub(crate) events: rtrb::Producer<RuntimeEvent>,
    pub(crate) motion: WatchSender<MotionSample>,
    pub(crate) alarms: WatchSender<ActiveAlarms>,
    pub(crate) duty: WatchSender<DutySample>,
    pub(crate) self_check: WatchSender<SelfCheck>,
    pub(crate) tally: std::sync::Arc<crate::tally::Tally>,
    pub(crate) retire: rtrb::Producer<Vec<Waypoint>>,
    pub(crate) reports:
        rtrb::Producer<std::sync::Arc<probe_robot::payload_limits::DriveLimitsReport>>,
    /// The count of the drive limits last reported; see
    /// [`RobotRuntime::drive_report`].
    pub(crate) reported: Option<u64>,
}

/// Both sides of a fresh set of control queues.
pub(crate) fn control_link() -> (ControlLink, LoopEnds) {
    let (cmd_tx, cmd_rx) = rtrb::RingBuffer::new(COMMAND_QUEUE_CAPACITY);
    let (evt_tx, evt_rx) = rtrb::RingBuffer::new(EVENT_QUEUE_CAPACITY);
    let (motion_tx, motion_rx) = watch_channel();
    let (alarms_tx, alarms_rx) = watch_channel();
    let (duty_tx, duty_rx) = watch_channel();
    let (check_tx, check_rx) = watch_channel();
    let (retire_tx, retire_rx) = rtrb::RingBuffer::new(RETIRE_QUEUE_CAPACITY);
    let (report_tx, report_rx) = rtrb::RingBuffer::new(REPORT_QUEUE_CAPACITY);
    let tally = std::sync::Arc::new(crate::tally::Tally::default());
    (
        ControlLink {
            commands: CommandSender(cmd_tx),
            events: EventReceiver(evt_rx),
            motion: motion_rx,
            alarms: alarms_rx,
            duty: duty_rx,
            self_check: check_rx,
            tally: std::sync::Arc::clone(&tally),
            retired: retire_rx,
            reports: report_rx,
        },
        LoopEnds {
            commands: cmd_rx,
            events: evt_tx,
            motion: motion_tx,
            alarms: alarms_tx,
            duty: duty_tx,
            self_check: check_tx,
            tally,
            retire: retire_tx,
            reports: report_tx,
            reported: None,
        },
    )
}

// ── ControlThread config & handle ──────────────────────────────────────

/// Configuration for the control thread.
#[derive(Debug, Clone)]
pub struct ControlThreadConfig {
    /// Tick interval in milliseconds. Default: 20.
    pub interval_ms: u64,
    /// Robot runtime configuration.
    pub robot_config: RobotRuntimeConfig,
    /// Whether `Initialize` waits for the first pose.
    pub initial_pose: InitialPose,
    /// How the system panel's reset button is read.
    pub system_reset: SystemResetConfig,
}

/// How the system panel's reset button is read. See ADR-090.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemResetConfig {
    /// A press held this long or longer asks for a system reset, in ms.
    pub long_press_ms: u64,
    /// An agent starts the drive server again on the system-reset exit code. Without
    /// one a system reset is refused: the server would stay off.
    pub agent: bool,
}

impl Default for SystemResetConfig {
    fn default() -> Self {
        Self {
            long_press_ms: 10_000,
            agent: false,
        }
    }
}

/// How `Initialize` treats the search for the first pose (ADR-011).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InitialPose {
    /// Leave start-up at once, as a runtime without localization does.
    Immediate,
    /// Stay in start-up until the localization finds the pose. Past `timeout`
    /// (`None` = the localization's own) `LOCALIZATION_INIT_TIMEOUT` is raised and the
    /// robot keeps waiting; the alarm clears when the pose is found.
    Wait {
        timeout: Option<std::time::Duration>,
    },
}

/// Handle to a running control thread + algorithm threads.
pub struct ControlThreadHandle {
    join: Option<JoinHandle<()>>,
    algorithm_joins: Vec<JoinHandle<()>>,
    pub heartbeat: Heartbeat,
    /// The async side of the control queues, until the async bridge takes it.
    pub link: Option<ControlLink>,
    /// The manual-input slot — it **exists before any joystick does**.
    ///
    /// A joystick is attached after start-up (`RobotProcess::attach_joystick`), so the
    /// slot is created up front and the joystick thread attached later writes into the
    /// same one. Without a joystick it stays neutral (`active == false`). The joystick
    /// never changes the mode, and its input counts only while the operating switch is
    /// on manual ([`RobotRuntime::accepts_manual_input`]); the control loop does not
    /// drive by it yet.
    pub manual_input: SharedJoystickState,
    /// The writer for [`manual_input`](Self::manual_input), until a joystick
    /// thread takes it.
    pub manual_writer: Option<crate::joystick_thread::JoystickWriter>,
}

impl ControlThreadHandle {
    /// Join all threads (blocks until they exit).
    ///
    /// # Errors
    /// Returns [`RuntimeError::ThreadPanic`](crate::error::RuntimeError::ThreadPanic)
    /// if any algorithm thread or the control thread panicked before exiting.
    pub fn join(mut self) -> Result<(), crate::error::RuntimeError> {
        // Join algorithm threads first
        for jh in self.algorithm_joins.drain(..) {
            jh.join()
                .map_err(|e| crate::error::RuntimeError::ThreadPanic {
                    name: "AlgorithmThread".into(),
                    message: format!("{e:?}"),
                })?;
        }
        if let Some(handle) = self.join.take() {
            handle
                .join()
                .map_err(|e| crate::error::RuntimeError::ThreadPanic {
                    name: "ControlThread".into(),
                    message: format!("{e:?}"),
                })
        } else {
            Ok(())
        }
    }
}

// ── Spawn ──────────────────────────────────────────────────────────────

/// Spawn the control thread and algorithm threads.
///
/// Algorithm ports are moved into their own threads. `ControlThread` reads
/// their latest outputs via watch channels each tick. The localization reads the
/// robot's IMU through `imu`, which reads as none fitted until an IMU answers.
///
/// `health` is the safety thread's published cycle — alarm grade,
/// [`MotionEnvelope`] and health demand as one
/// value. The control loop takes **one** snapshot per tick, so the grade it
/// stops on and the envelope it shapes with always come from the same safety
/// cycle; it forwards the envelope to
/// [`RobotRuntime::tick_with_envelope`]. Passing an independent
/// view from [`health_channel`](crate::thread::health_channel) leaves the runtime with no alarm under an
/// `UNRESTRICTED` envelope — useful for tests that do not spin up the safety
/// thread.
///
/// # Panics
/// Panics if the OS rejects spawning any of the four worker threads
/// (localization / navigation / perception / control), or if `health` has no
/// reader slot left for the control loop. Either is unrecoverable — the robot
/// process cannot start.
// RATIONALE: every by-value argument (`health`, `shutdown`, `localization`,
// `navigation`, `perception`, channels) is moved
// into the spawned worker thread's closure. Borrowing would force callers to
// keep originals alive across the thread's lifetime, which is architecturally
// wrong.
#[allow(clippy::too_many_arguments, clippy::needless_pass_by_value)]
#[expect(
    clippy::expect_used,
    reason = "process start-up: the OS refusing a thread, or the health channel having no reader slot left, means the robot process cannot run at all, and there is no degraded mode to return to a caller that has not finished starting. Documented under # Panics."
)]
pub fn spawn(
    config: ControlThreadConfig,
    safety_inputs: std::sync::Arc<crate::safety_thread::SafetyInputs>,
    safety_feeds: crate::safety_thread::SafetyFeeds,
    health: SharedHealth,
    shutdown: ShutdownSignal,
    localization: Box<dyn LocalizationPort>,
    navigation: Box<dyn NavigationPort>,
    perception: Box<dyn PerceptionPort>,
    imu: crate::imu_feed::ImuInput,
) -> ControlThreadHandle {
    let heartbeat = Heartbeat::new();
    let health = health
        .subscribe()
        .expect("the health channel has a reader slot for the control loop");

    // Commands, events, motion and retired paths between the loop and the async side.
    let (link, ends) = control_link();

    // Read before the localization moves to its thread.
    let pose_watch = PoseWatch::new(localization.interval_ms());
    let pose_timeout_ms = match config.initial_pose {
        InitialPose::Immediate => None,
        InitialPose::Wait { timeout } => Some(
            u64::try_from(
                timeout
                    .unwrap_or_else(|| localization.initial_pose_timeout())
                    .as_millis(),
            )
            .unwrap_or(u64::MAX),
        ),
    };

    // Watch channels for algorithm outputs
    let (loc_tx, loc_rx) = watch_channel::<LocalizationSample>();
    let (wheels_tx, wheels_rx) = watch_channel::<Wheels>();
    let pose = PoseKeeper {
        watch: pose_watch,
        follow: PoseFollow::default(),
        estimates: loc_rx,
        wheels: wheels_tx,
        timeout_ms: pose_timeout_ms,
        localized: false,
    };
    let (nav_tx, nav_rx) = watch_channel::<NavigationOutput>();
    let (per_tx, per_rx) = watch_channel::<PerceptionSample>();
    let perception_watch = PerceptionWatch::new(per_rx, perception.interval_ms());

    // Navigation request: ControlThread → NavigationThread
    let (nav_requests_tx, nav_requests_rx) = nav_requests();

    // Spawn algorithm threads
    let mut algorithm_joins = Vec::new();

    let loc_shutdown = shutdown.clone();
    algorithm_joins.push(
        thread::Builder::new()
            .name("probe-localization".into())
            .spawn(move || {
                localization_loop(localization, imu, wheels_rx, loc_tx, loc_shutdown);
            })
            .expect("failed to spawn localization thread"),
    );

    let nav_shutdown = shutdown.clone();
    algorithm_joins.push(
        thread::Builder::new()
            .name("probe-navigation".into())
            .spawn(move || {
                navigation_loop(navigation, nav_tx, nav_requests_rx, nav_shutdown);
            })
            .expect("failed to spawn navigation thread"),
    );

    let per_shutdown = shutdown.clone();
    algorithm_joins.push(
        thread::Builder::new()
            .name("probe-perception".into())
            .spawn(move || {
                perception_loop(perception, per_tx, per_shutdown);
            })
            .expect("failed to spawn perception thread"),
    );

    // Spawn control thread
    let hb = heartbeat.clone();
    let ctrl_shutdown = shutdown.clone();
    // The manual-input slot exists from the start, even though a joystick attaches later.
    let (manual_writer, manual_input) = crate::joystick_thread::joystick_channel();

    let join = thread::Builder::new()
        .name("probe-control".into())
        .spawn(move || {
            crate::realtime::enter_or_stop(crate::realtime::ThreadClass::Control, &ctrl_shutdown);
            control_loop(
                config,
                safety_inputs,
                safety_feeds,
                health,
                ctrl_shutdown,
                hb,
                ends,
                nav_rx,
                perception_watch,
                pose,
                nav_requests_tx,
            );
        })
        .expect("failed to spawn control thread");

    ControlThreadHandle {
        join: Some(join),
        algorithm_joins,
        heartbeat,
        link: Some(link),
        manual_input,
        manual_writer: Some(manual_writer),
    }
}

// ── Navigation request ─────────────────────────────────────────────────

/// What navigation is asked to do: the goal last set, `None` once cancelled.
///
/// A state rather than a queue of commands: a navigation thread busy for many
/// control ticks reads the newest request, so a cancel cannot be lost behind goals
/// on the way to it.
#[derive(Debug, Clone, Copy)]
struct NavRequest {
    goal: Option<Pose>,
    /// Raised at every request, so the same goal asked again is a new one.
    number: u64,
}

/// The control loop's side of the navigation request.
struct NavRequests {
    tx: WatchSender<NavRequest>,
    number: u64,
}

impl NavRequests {
    fn ask(&mut self, goal: Option<Pose>) {
        self.number = self.number.wrapping_add(1);
        self.tx.send_latest(NavRequest {
            goal,
            number: self.number,
        });
    }
}

fn nav_requests() -> (NavRequests, WatchReceiver<NavRequest>) {
    let (tx, rx) = watch_channel();
    (NavRequests { tx, number: 0 }, rx)
}

// ── Control loop ───────────────────────────────────────────────────────

/// How far a degraded pose estimate holds the robot: 40 % of the commanded speed
/// (ADR-011). The `LOCALIZATION_DEGRADED` alarm's own grade scales on top of it.
const DEGRADED_POSE_ENVELOPE: MotionEnvelope =
    MotionEnvelope::new(f64::INFINITY, f64::INFINITY, 0.4);

/// What the pose estimate imposes on one tick.
#[derive(Debug, Clone, Copy, PartialEq)]
struct PoseVerdict {
    envelope: MotionEnvelope,
    /// Raise `LOCALIZATION_DEGRADED`.
    degraded: bool,
    /// Raise `LOCALIZATION_LOST`, a pause until the estimate comes back.
    lost: bool,
}

/// What the localization thread publishes each cycle: its latest estimate, how many
/// cycles have completed so far, and what the wheels said as the last of them began. A
/// failed cycle leaves the estimate as the port has it and the other two as they were.
#[derive(Debug, Clone, Copy)]
struct LocalizationSample {
    estimate: LocalizationEstimate,
    completed: u64,
    /// `None` for one that began before the control loop's first tick ended.
    from: Option<Wheels>,
}

impl LocalizationSample {
    /// What it says of the robot's place: a place only from a cycle that is `new`, and
    /// only one set against the pose the robot has now.
    fn heard(&self, new: bool, follow: &PoseFollow) -> Heard {
        let tracks = matches!(
            self.estimate.quality,
            PoseQuality::Tracking | PoseQuality::Degraded
        );
        match self.from.filter(|from| follow.is_current(from.frame)) {
            _ if !tracks => Heard::Lost,
            Some(from) if new => Heard::Found(Found {
                pose: self.estimate.pose,
                from: from.pose,
            }),
            _ => Heard::Nothing,
        }
    }
}

/// Turns the latest pose estimate into the tick's envelope and localization alarms
/// (ADR-011). A degraded estimate holds the robot to 40 %; a lost one pauses it, but
/// only once the robot has found its pose. Before that the search for the first pose
/// is part of start-up, not an error, and a model whose localization has no scan input
/// never leaves it. No estimate yet is no restriction either.
///
/// An estimate no cycle renews is lost whatever quality it carries: a localization
/// that keeps failing, hangs inside a cycle or died goes on reading as its last good
/// one otherwise. A completed cycle is the localization's word that it computed, not
/// that a new sensor sample reached it.
#[derive(Debug)]
struct PoseWatch {
    found: bool,
    completed_seen: u64,
    silent_ms: u64,
    silent_limit_ms: u64,
}

impl PoseWatch {
    fn new(interval_ms: u64) -> Self {
        Self {
            found: false,
            completed_seen: 0,
            silent_ms: 0,
            silent_limit_ms: silent_limit_ms(interval_ms),
        }
    }

    fn found(&self) -> bool {
        self.found
    }

    /// Times the silence on the control loop's own clock, for a tick `delta_ms`
    /// after the last one that read `completed` cycles. Returns whether a cycle
    /// completed since.
    fn heard(&mut self, completed: u64, delta_ms: u64) -> bool {
        let new = completed != self.completed_seen;
        if new {
            self.completed_seen = completed;
            self.silent_ms = 0;
        } else {
            self.silent_ms = self.silent_ms.saturating_add(delta_ms);
        }
        new
    }

    /// Whether no cycle has completed for longer than the localization may take.
    fn silent(&self) -> bool {
        self.silent_ms > self.silent_limit_ms
    }

    fn verdict(
        &mut self,
        estimate: Option<&LocalizationEstimate>,
        envelope: MotionEnvelope,
    ) -> PoseVerdict {
        let quality = estimate.map(|e| e.quality);
        if matches!(quality, Some(PoseQuality::Tracking | PoseQuality::Degraded)) {
            self.found = true;
        }
        let degraded = quality == Some(PoseQuality::Degraded);
        PoseVerdict {
            envelope: if degraded {
                envelope.min(DEGRADED_POSE_ENVELOPE)
            } else {
                envelope
            },
            degraded,
            lost: self.found && (quality == Some(PoseQuality::Lost) || self.silent()),
        }
    }
}

/// The control loop's side of the localization: what the latest estimate says of the
/// robot's pose, and what the next one is made from.
struct PoseKeeper {
    watch: PoseWatch,
    follow: PoseFollow,
    estimates: WatchReceiver<LocalizationSample>,
    wheels: WatchSender<Wheels>,
    /// How long start-up waits for the first pose, ms; `None` where it does not.
    timeout_ms: Option<u64>,
    /// The robot knew its pose as the last tick ended.
    localized: bool,
}

impl PoseKeeper {
    /// Whether start-up has the pose it waits for.
    fn is_ready(&self) -> bool {
        self.watch.found() || self.timeout_ms.is_none()
    }

    /// [`wait_for_start`] with the first pose as it stands.
    fn start_up(
        &self,
        runtime: &mut RobotRuntime,
        awaiting_start: &mut Option<u64>,
        boot: BootVerdict,
        delta_ms: u64,
    ) -> bool {
        let found = (self.watch.found(), boot);
        wait_for_start(runtime, awaiting_start, found, self.timeout_ms, delta_ms)
    }

    /// Keeps the robot's pose where the latest estimate finds it, and returns what the
    /// estimate imposes on the tick.
    fn follow(
        &mut self,
        runtime: &mut RobotRuntime,
        envelope: MotionEnvelope,
        delta_ms: u64,
    ) -> PoseVerdict {
        let sample = self.estimates.latest().copied();
        let new = self
            .watch
            .heard(sample.map_or(0, |s| s.completed), delta_ms);
        let heard = match sample {
            Some(_) if self.watch.silent() => Heard::Lost,
            Some(sample) => sample.heard(new, &self.follow),
            None => Heard::Nothing,
        };
        let so_far = (!self.watch.found(), is_at_rest(runtime));
        match self
            .follow
            .follow(heard, pose_of(runtime), so_far, delta_ms)
        {
            Follow::Leave => {}
            Follow::Correct(to) => runtime.correct_pose(to),
            Follow::Carry(to) => runtime.relocate(to, false),
            Follow::Relocate(to) => runtime.relocate(to, true),
        }
        runtime.set_misplaced(self.follow.unplaced());
        // The first place counts as found once it is the robot's: one far from where a
        // person said to look has yet to be agreed on.
        let first = matches!(heard, Heard::Found(_)) && !self.follow.unplaced();
        let sample = sample.filter(|_| self.watch.found() || first);
        let mut verdict = self
            .watch
            .verdict(sample.as_ref().map(|s| &s.estimate), envelope);
        verdict.lost |= self.watch.found() && self.follow.unplaced();
        self.localized = self.is_ready() && !verdict.lost;
        verdict
    }

    /// Has the localization look for the robot around `at`, where a person says it is.
    /// A robot that knows its place, or that moves, keeps to its own.
    fn look_around(&mut self, runtime: &mut RobotRuntime, at: Pose) {
        if !self.localized && is_at_rest(runtime) {
            runtime.relocate(at, false);
            self.follow.take_hint(at);
        }
    }

    /// Hands the pose the tick ended at over for the next estimate.
    fn hand_over(&mut self, runtime: &RobotRuntime) {
        self.wheels
            .send_latest(self.follow.wheels(pose_of(runtime)));
    }
}

/// Whether the robot's wheels do not move it: nothing asks them to, and what they read
/// is no more than their own jitter.
fn is_at_rest(runtime: &RobotRuntime) -> bool {
    let measured = runtime.measured_velocity();
    runtime.current_velocity().is_stopped()
        && measured.vx.hypot(measured.vy) < 0.01
        && measured.omega.abs() < 0.01
}

fn pose_of(runtime: &RobotRuntime) -> Pose {
    Pose::new(runtime.x(), runtime.y(), runtime.theta())
}

// RATIONALE: this is the thread body; every by-value argument is owned for
// the thread's lifetime (shutdown signal, channel endpoints, shared state).
// Borrowing is not an option across a `thread::spawn` boundary.
// cast_possible_truncation: `actual_delta.as_millis()` is u128 and only
// exceeds u64 after ~584 million years.
#[allow(
    clippy::too_many_arguments,
    clippy::needless_pass_by_value,
    clippy::cast_possible_truncation
)]
fn control_loop(
    config: ControlThreadConfig,
    safety_inputs: std::sync::Arc<crate::safety_thread::SafetyInputs>,
    mut safety_feeds: crate::safety_thread::SafetyFeeds,
    mut health: HealthReader,
    shutdown: ShutdownSignal,
    heartbeat: Heartbeat,
    mut ends: LoopEnds,
    mut nav_rx: WatchReceiver<NavigationOutput>,
    mut perception: PerceptionWatch,
    mut pose: PoseKeeper,
    mut nav_requests: NavRequests,
) {
    let mut timer = TickTimer::from_ms(config.interval_ms).recording(heartbeat.ticks());
    let mut reset_button = ResetButton::new(config.system_reset.long_press_ms);
    let (mut panel_losses, agent) = (0, config.system_reset.agent);
    let mut runtime = RobotRuntime::new(config.robot_config);

    tracing::info!("ControlThread started (interval={}ms)", config.interval_ms);

    let mut last_tick = std::time::Instant::now();
    let epoch = last_tick;
    // The part of a millisecond the last tick did not run for.
    let mut left_over = std::time::Duration::ZERO;
    // Safety cycles that sampled before the last E-Stop clear this loop made
    // still carry that E-Stop; they must not latch it again.
    let mut clears_seen = safety_inputs.estop_clears();
    let mut stop_alarms = StopAlarms::default();
    let mut dropped_events = 0_u64;
    let mut last_fault = RobotFaultState::None;
    // Once `Initialize` asked: the time start-up has waited for the first pose.
    let mut awaiting_start: Option<u64> = None;
    let mut check = StartUpCheck::new(&safety_inputs);
    let mut grading = Grading::new(&safety_inputs);
    while !shutdown.is_triggered() {
        let started = timer.begin();
        // Use actual elapsed time for physics accuracy.
        let (delta_ms, rest) = tick_span(
            started.duration_since(last_tick) + left_over,
            config.interval_ms * 2,
        );
        left_over = rest;
        last_tick = started;

        // One tick under the allocation guard (ADR-078 P4): debug builds and
        // tests abort on a heap call here, release builds skip the check.
        assert_no_alloc(|| {
            // 0. Is a person holding manual control? Read it **before the commands.**
            //
            //    The mode is the top axis of every decision, so this tick's commands
            //    must not be handled without it.
            //    So is the alarm table. One written just before a path was sent may
            //    still come a tick after the path: they are two ways in.
            grading.follow(&mut runtime, &safety_inputs);

            // 1. Process pending commands, handing each one's events over before the
            //    next, so the pending buffer holds one command's events at most.
            let boot = safety_inputs.boot_verdict();
            while let Ok(cmd) = ends.commands.pop() {
                if matches!(cmd, ControlCommand::Initialize)
                    && !start_up_over(pose.is_ready(), boot)
                {
                    awaiting_start.get_or_insert(0);
                    continue;
                }
                match cmd {
                    ControlCommand::SetPose(at) => pose.look_around(&mut runtime, at),
                    ControlCommand::SetLongPress(ms) => reset_button.set_long_press(ms),
                    cmd => handle_command(
                        &mut runtime,
                        cmd,
                        &mut nav_requests,
                        &mut ends.retire,
                        &safety_inputs,
                        &mut clears_seen,
                    ),
                }
                runtime.drain_events_into(|event| {
                    publish(&safety_inputs, &mut ends.events, &mut dropped_events, event);
                });
            }

            // 1b. The reset button, timed on this loop's clock and acted on at release.
            let now_ms = started.duration_since(epoch).as_millis() as u64;
            let panel = (&mut reset_button, &mut panel_losses, agent, now_ms);
            if let Some(event) = read_panel(panel, &mut runtime, &safety_inputs, &mut clears_seen) {
                publish(&safety_inputs, &mut ends.events, &mut dropped_events, event);
            }

            // 2. Sample the safety thread's latest cycle — **one wait-free read**
            //    for both signals this tick needs. Reading the grade and the
            //    envelope separately would let them come from different safety
            //    cycles: a robot could stop on this cycle's Emergency while still
            //    shaped by the previous cycle's unrestricted envelope.
            let health = health.snapshot();

            // 3. Act on the grade first — a full-stop grade latches the runtime
            //    into an E-Stop (or a fault, for Critical alone) before the tick runs.
            //    A cycle sampled before the last reset neither settles it nor latches
            //    again what it lowers.
            if health.estop_clears >= clears_seen {
                take_stops(&mut runtime, &health);
            }

            // 4. Tick the runtime (actual elapsed time for physics accuracy)
            //    under that same cycle's motion envelope, narrowed by the pose
            //    estimate's quality, and publish its events. The safety thread's
            //    alarms join the runtime's own; a cycle that sampled before the last
            //    clear no longer carries the E-Stop request.
            let mut safety_alarms = health.alarms;
            if health.estop_clears < clears_seen {
                safety_alarms.set(codes::ESTOP_REQUESTED, false);
            }
            safety_alarms.union(&stop_alarms.unsaid(&health.stops, &health.alarms, delta_ms));
            let verdict = pose.follow(&mut runtime, health.envelope, delta_ms);
            safety_alarms.set(codes::LOCALIZATION_DEGRADED, verdict.degraded);
            safety_alarms.set(codes::LOCALIZATION_LOST, verdict.lost);
            let init_overdue = pose.start_up(&mut runtime, &mut awaiting_start, boot, delta_ms);
            let first_pose = (pose.watch.found(), awaiting_start);
            check.publish(&mut ends, &runtime, first_pose, pose.timeout_ms);
            safety_alarms.set(codes::LOCALIZATION_INIT_TIMEOUT, init_overdue);
            perception.raise_into(&mut safety_alarms, delta_ms);
            runtime.set_field_report(health.field_set, health.field_warnings);
            runtime.set_brake_report(safety_inputs.brake_report());
            runtime.tick_into(delta_ms, verdict.envelope, &safety_alarms, |event| {
                publish(&safety_inputs, &mut ends.events, &mut dropped_events, event);
            });
            // The safety scanner's, the brake's and the indicator's device threads send
            // these on their next writes.
            safety_inputs.request_field_set(runtime.requested_field_set());
            safety_inputs.want_brake_released(runtime.wants_brake_released());
            safety_inputs.show(runtime.indicator_mode());

            // 5. Update battery in SafetyInputs (for SafetyThread to read)
            safety_feeds.set_battery(runtime.battery());

            tally_tick(&ends.tally, &runtime, delta_ms, last_fault);
            last_fault = runtime.fault();

            // 6. Publish the latest motion, raised alarms and duty
            pose.hand_over(&runtime);
            let battery = safety_inputs.known_battery();
            publish_state(
                &mut ends,
                &mut runtime,
                &safety_inputs,
                (pose.localized, battery),
            );

            // 7. Read the navigation output (not consumed yet)
            let _nav = nav_rx.latest();
        });

        heartbeat.beat();
        timer.wait(started);
    }

    if dropped_events > 0 {
        tracing::warn!("ControlThread: {dropped_events} RuntimeEvents dropped on a full queue");
    }
    tracing::info!("ControlThread shutting down");
}

/// Lowers what a requested reset may under `health`, and stops the robot for what it
/// demands, a cause gone since included.
fn take_stops(runtime: &mut RobotRuntime, health: &RuntimeHealthSnapshot) {
    let mut standing = health.alarms;
    standing.union(&health.stops);
    runtime.settle_reset(&standing);
    if health.is_full_stop() {
        runtime.full_stop(&standing);
    }
}

/// How long the alarm of a full stop stays raised at the least, in ms: a few state frames,
/// so that whoever reads the alarms has read it.
const CAUSE_READ_MS: u64 = 500;

/// The alarms of full stops whose cause came and went. One this loop never saw raised stays
/// so until a person's reset, or the stop would not say why; one it saw stays for
/// [`CAUSE_READ_MS`] and then goes with its cause, as any alarm does. See ADR-079.
#[derive(Debug, Default)]
struct StopAlarms {
    /// The stops nobody has reset, as last heard.
    stops: ActiveAlarms,
    /// Those of them this loop saw raised.
    seen: ActiveAlarms,
    /// Since the last new stop.
    ms: u64,
}

impl StopAlarms {
    /// The stops of `stops` to keep raised beside `alarms`, a tick of `delta_ms` later.
    fn unsaid(
        &mut self,
        stops: &ActiveAlarms,
        alarms: &ActiveAlarms,
        delta_ms: u64,
    ) -> ActiveAlarms {
        self.ms = if stops.without(&self.stops).is_empty() {
            self.ms.saturating_add(delta_ms)
        } else {
            0
        };
        self.stops = *stops;
        self.seen.union(alarms);
        self.seen = self.seen.within(stops);
        if self.ms < CAUSE_READ_MS {
            *stops
        } else {
            stops.without(&self.seen)
        }
    }
}

/// The whole milliseconds a tick runs for and the rest for the next one, out of
/// `elapsed`: the time since the last tick began with what that tick left over.
/// Ticks that hand the rest on run, summed, for as long as the clock ran; one
/// that drops it runs half a millisecond short on average, and the robot's
/// motion and its timers with it.
///
/// A tick runs for at least 1 ms and at most `most_ms`. Past either bound the
/// rest is dropped: the tick has run for more than the clock did, or the loop
/// stalled and its lost time is not made up.
fn tick_span(elapsed: std::time::Duration, most_ms: u64) -> (u64, std::time::Duration) {
    let whole = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
    if whole == 0 {
        return (1, std::time::Duration::ZERO);
    }
    if whole > most_ms {
        return (most_ms, std::time::Duration::ZERO);
    }
    let rest = std::time::Duration::from_nanos(u64::from(elapsed.subsec_nanos() % 1_000_000));
    (whole, rest)
}

/// Whether perception's latest output shows a target, which raises
/// `PERCEPTION_TARGET_DETECTED`: the path blocked, or any distance but the infinite
/// one that reports nothing in sight. A distance that is no number shows no target
/// gone. No output yet shows none. See ADR-079.
fn sees_target(out: Option<&PerceptionOutput>) -> bool {
    out.is_some_and(|out| {
        let nothing_in_sight = out.nearest_obstacle.is_infinite() && out.nearest_obstacle > 0.0;
        out.path_blocked || !nothing_in_sight
    })
}

/// What the perception thread publishes each cycle: its latest output, and how many
/// cycles have completed so far. A failed cycle leaves the output as it was and the
/// count where it was.
#[derive(Debug, Clone, Copy)]
struct PerceptionSample {
    output: PerceptionOutput,
    completed: u64,
}

/// An algorithm thread is silent after this many of its intervals without a completed
/// cycle, and never sooner than [`SILENT_FLOOR_MS`].
const SILENT_CYCLES: u64 = 5;
const SILENT_FLOOR_MS: u64 = 1_000;

fn silent_limit_ms(interval_ms: u64) -> u64 {
    interval_ms
        .saturating_mul(SILENT_CYCLES)
        .max(SILENT_FLOOR_MS)
}

/// The control loop's reading of perception: a target in its latest output, and
/// whether it has stopped completing cycles.
///
/// Silence is timed on the control loop's own clock, so a perception thread that keeps
/// failing, hangs inside a cycle, died, or never started all read the same: no
/// completed cycle for longer than the limit raises `PERCEPTION_UNRESPONSIVE`, a
/// Warning the robot drives on under, as its safety scanners still guard it. The
/// target verdict stays as perception last read it meanwhile. See ADR-079.
struct PerceptionWatch {
    rx: WatchReceiver<PerceptionSample>,
    completed_seen: u64,
    silent_ms: u64,
    silent_limit_ms: u64,
}

impl PerceptionWatch {
    fn new(rx: WatchReceiver<PerceptionSample>, interval_ms: u64) -> Self {
        Self {
            rx,
            completed_seen: 0,
            silent_ms: 0,
            silent_limit_ms: silent_limit_ms(interval_ms),
        }
    }

    /// Sets the perception alarms for a tick `delta_ms` after the last one.
    fn raise_into(&mut self, alarms: &mut ActiveAlarms, delta_ms: u64) {
        let sample = self.rx.latest().copied();
        let completed = sample.map_or(0, |s| s.completed);
        if completed == self.completed_seen {
            self.silent_ms = self.silent_ms.saturating_add(delta_ms);
        } else {
            self.completed_seen = completed;
            self.silent_ms = 0;
        }
        let output = sample.as_ref().map(|s| &s.output);
        alarms.set(codes::PERCEPTION_TARGET_DETECTED, sees_target(output));
        alarms.set(
            codes::PERCEPTION_UNRESPONSIVE,
            self.silent_ms > self.silent_limit_ms,
        );
    }
}

/// Whether start-up is over: the devices passed the start-up check and the first pose
/// is found (or not waited for), or a device failed it. A failure ends start-up at
/// once without the pose: the run axis drops to idle and the Critical the safety loop
/// raises latches the fault, so work is refused for the fault and not for
/// `initializing`. See ADR-090 and ADR-011.
fn start_up_over(pose_ok: bool, boot: BootVerdict) -> bool {
    match boot {
        BootVerdict::Failed => true,
        BootVerdict::Passed => pose_ok,
        BootVerdict::Pending => false,
    }
}

/// The control loop's part in the start-up check: it reads the safety loop's steps and
/// publishes the check whole.
struct StartUpCheck {
    /// `None` when another reader holds the safety loop's steps: the check shows the
    /// loop's own then.
    steps: Option<crate::exchange::Subscriber<SelfCheck>>,
    over: bool,
}

/// Keeps the runtime judging the robot as the safety loop does.
struct Grading(Option<crate::exchange::Subscriber<crate::judged_by::JudgedBy>>);

impl Grading {
    fn new(safety_inputs: &crate::safety_thread::SafetyInputs) -> Self {
        let judged = safety_inputs.judged_reader();
        if judged.is_none() {
            tracing::warn!("ControlThread: what it judges by is read elsewhere and never changes");
        }
        Self(judged)
    }

    /// Has `runtime` go by the operating switch and the alarm table as they are now.
    fn follow(
        &mut self,
        runtime: &mut RobotRuntime,
        safety_inputs: &crate::safety_thread::SafetyInputs,
    ) {
        let fresh = self
            .0
            .as_mut()
            .and_then(crate::exchange::Subscriber::read_fresh);
        if let Some(by) = fresh {
            runtime.set_alarm_table(by.alarm_table);
        }
        runtime.set_mode(safety_inputs.operating_mode());
    }
}

impl StartUpCheck {
    fn new(safety_inputs: &crate::safety_thread::SafetyInputs) -> Self {
        let steps = safety_inputs.boot_check_reader();
        if steps.is_none() {
            tracing::warn!("ControlThread: the start-up check's steps are read elsewhere");
        }
        Self { steps, over: false }
    }

    /// Publishes the check as this tick leaves it. It is over once the runtime has
    /// left start-up, not once the verdict reads over: before every device is attached
    /// the verdict reads passed on none of them.
    fn publish(
        &mut self,
        ends: &mut LoopEnds,
        runtime: &RobotRuntime,
        first_pose: (bool, Option<u64>),
        timeout_ms: Option<u64>,
    ) {
        self.over |= runtime.run_state() != RobotRunState::Initializing;
        let checked = self.steps.as_mut().map_or(
            SelfCheck::new(CheckOccasion::Boot),
            crate::exchange::Subscriber::read,
        );
        let check = start_up_check(checked, first_pose, timeout_ms, self.over);
        ends.self_check.send_latest(check);
    }
}

/// The start-up check: the safety loop's steps in `checked`, the search for the first
/// pose after them when the runtime waits for one, and over once start-up is.
///
/// `waited` = how long start-up has waited for the pose since `Initialize` asked, which
/// the step runs against `timeout_ms` with. Past it the step still runs: the robot goes
/// on searching, and `LOCALIZATION_INIT_TIMEOUT` says it is overdue. A start-up that
/// failed is over without the pose, its step left as it was.
fn start_up_check(
    mut checked: SelfCheck,
    (found, waited): (bool, Option<u64>),
    timeout_ms: Option<u64>,
    over: bool,
) -> SelfCheck {
    if let Some(limit) = timeout_ms {
        let item = CheckItem::FirstPose;
        checked.push(if found {
            CheckStep::new(item, StepState::Passed)
        } else {
            let step = CheckStep::new(item, StepState::Running);
            waited.map_or(step, |waited| step.timed(waited, limit))
        });
    }
    checked.finished = over;
    checked
}

/// Leaves start-up once it is over, if `Initialize` is waiting for it. Returns whether
/// the wait for the first pose has run past its timeout; time spent waiting only on
/// the devices, with the pose found, does not count toward it.
fn wait_for_start(
    runtime: &mut RobotRuntime,
    awaiting: &mut Option<u64>,
    (found, boot): (bool, BootVerdict),
    timeout_ms: Option<u64>,
    delta_ms: u64,
) -> bool {
    let Some(waited) = awaiting.as_mut() else {
        return false;
    };
    if start_up_over(found || timeout_ms.is_none(), boot) {
        *awaiting = None;
        if let Err(e) = runtime.initialize() {
            permit_alloc(|| tracing::warn!("Initialize failed: {e}"));
        }
        return false;
    }
    if found {
        return false;
    }
    *waited = waited.saturating_add(delta_ms);
    timeout_ms.is_some_and(|limit| *waited > limit)
}

/// A person's alarm reset, through the command or the reset button. Always taken: the
/// first safety cycle after it decides what it lowers (see ADR-079). A reset that was
/// sent `through` a frontier leaves a stop raised or a work fault reported after it.
fn alarm_reset(
    runtime: &mut RobotRuntime,
    safety_inputs: &SafetyInputs,
    clears_seen: &mut u64,
    through: Option<ResetFrontier>,
) {
    let by = SafetyInputs::clear_estop_through;
    clear_stops(runtime, safety_inputs, clears_seen, through, by);
}

/// Clears the stops asked for `through` a frontier, `by` a reset or a release, unless a
/// newer stop overtook it.
fn clear_stops(
    runtime: &mut RobotRuntime,
    safety_inputs: &SafetyInputs,
    clears_seen: &mut u64,
    through: Option<ResetFrontier>,
    by: fn(&SafetyInputs, ResetFrontier),
) {
    let through = through.unwrap_or_else(|| safety_inputs.frontier());
    if safety_inputs.estop_requests() > through.stops {
        permit_alloc(|| tracing::warn!("ClearEmergencyStop overtaken by a newer stop"));
        return;
    }
    by(safety_inputs, through);
    *clears_seen = safety_inputs.estop_clears();
    runtime.request_reset();
}

/// Lets go of the emergency stop software asked for, no other, and holds the robot
/// where it stands: nothing it did before the stop starts again by this. Work faults
/// stay for a person's reset. It warns before it next sets off, however briefly it
/// stood: people walk up to a stopped robot. See ADR-088.
fn release_stop(
    runtime: &mut RobotRuntime,
    safety_inputs: &crate::safety_thread::SafetyInputs,
    clears_seen: &mut u64,
    through: Option<crate::safety_thread::ResetFrontier>,
) {
    if runtime.stopped_by().is_some() {
        permit_alloc(|| tracing::warn!("ReleaseStop: another cause stops the robot"));
        return;
    }
    runtime.set_held(true);
    if !safety_inputs.is_estop_requested() {
        return;
    }
    runtime.warn_next_start();
    // No person's reset: a cause this loop has yet to hear of keeps the robot stopped.
    let by = SafetyInputs::release_estop_through;
    clear_stops(runtime, safety_inputs, clears_seen, through, by);
}

/// Reads the system panel's reset button at `now_ms`: a short press resets the alarms,
/// a long one asks for a system reset, which the robot takes or refuses as an event to
/// publish. The indicators show the button while it has something to say. A panel lost
/// since the last tick, however briefly, forgets the press: the time the button went
/// unread is no evidence it stayed down. `losses_seen` = the panel's losses as this
/// loop last read them. See ADR-090.
fn read_panel(
    (button, losses_seen, agent, now_ms): (&mut ResetButton, &mut u8, bool, u64),
    runtime: &mut RobotRuntime,
    safety_inputs: &crate::safety_thread::SafetyInputs,
    clears_seen: &mut u64,
) -> Option<RuntimeEvent> {
    let (pressed, losses) = safety_inputs.reset_button();
    let pressed = if losses == *losses_seen {
        pressed
    } else {
        *losses_seen = losses;
        None
    };
    let event = match button.update(pressed, now_ms) {
        Some(ResetPress::AlarmReset) => {
            alarm_reset(runtime, safety_inputs, clears_seen, None);
            None
        }
        Some(ResetPress::SystemReset) => Some(match runtime.system_reset_refusal(agent) {
            Some(reason) => {
                button.refused(now_ms);
                RuntimeEvent::SystemResetRefused { reason }
            }
            None => RuntimeEvent::SystemResetRequested,
        }),
        None => None,
    };
    safety_inputs.show_reset(button.indicator(now_ms));
    event
}

/// Adds what a tick of `delta_ms` drove to the tally, from the commanded velocity:
/// with no wheel encoder, the distance is the commanded one, and a push or a slip is
/// not in it. Counts the fault axis going into the E-Stop from `previous`.
fn tally_tick(
    tally: &crate::tally::Tally,
    runtime: &RobotRuntime,
    delta_ms: u64,
    previous: RobotFaultState,
) {
    let v = runtime.current_velocity();
    // Lossless: a tick is milliseconds long.
    #[allow(clippy::cast_precision_loss)]
    let seconds = delta_ms as f64 / 1_000.0;
    tally.add_distance(v.linear.hypot(v.lateral) * seconds);
    if runtime.fault() == RobotFaultState::EmergencyStop
        && previous != RobotFaultState::EmergencyStop
    {
        tally.count_estop_entry();
    }
}

/// Publishes the runtime's latest motion, alarms and duty after a tick, and hands back
/// the path it let go of. The alarms also go to
/// `safety`'s raised-since set: the latest-value channel keeps only the last, and an
/// alarm the control loop raised for one tick, such as a pose dropping in quality,
/// is still reported to the fleet once. They stand there as the control loop's
/// too, which the fleet link reads ahead of the bridge.
fn publish_state(
    ends: &mut LoopEnds,
    runtime: &mut RobotRuntime,
    safety: &crate::safety_thread::SafetyInputs,
    (localized, battery): (bool, Option<f32>),
) {
    retire_path(&mut ends.retire, runtime.take_let_go());
    safety.note_raised(runtime.active_alarms());
    ends.motion.send_latest(MotionSample {
        pose: Pose::new(runtime.x(), runtime.y(), runtime.theta()),
        speed: runtime.current_velocity().speed(),
        velocity: runtime.measured_velocity(),
        drive: runtime.drive_overlay(),
    });
    // The report goes by its reference count: nothing is allocated, and a full
    // ring hands back a count the runtime still holds, tried again next tick.
    if let (Some(report), generation) = runtime.drive_report()
        && ends.reported != Some(generation)
        && ends.reports.push(std::sync::Arc::clone(report)).is_ok()
    {
        ends.reported = Some(generation);
    }
    ends.alarms.send_latest(*runtime.active_alarms());
    ends.duty.send_latest(DutySample {
        run: runtime.run_state(),
        fault: runtime.fault(),
        task: runtime.current_task(),
        paused: runtime.is_safety_paused(),
        held: runtime.is_held(),
        mode: runtime.mode(),
        localized,
        battery,
        path: runtime.path_progress(),
        steer_check: runtime.steer_check(),
        awaits_route: runtime.awaits_route(),
        stopped_by: runtime.stopped_by(),
    });
}

/// Queues an event for the async bridge. A full queue drops it; only the first
/// drop is logged, so a stalled bridge does not turn every tick into log I/O.
///
/// A path dropped at a leg the robot could not drive reports its work fault to
/// `safety` first, wait-free: its alarm stands until a person resets, and it does
/// not hang on the event reaching anyone. A miss its sender retries reports none.
fn publish(
    safety: &crate::safety_thread::SafetyInputs,
    evt_tx: &mut rtrb::Producer<RuntimeEvent>,
    dropped: &mut u64,
    event: RuntimeEvent,
) {
    if let RuntimeEvent::NavigationFailed {
        fault,
        retried: false,
        ..
    } = &event
    {
        safety.report_work_fault(crate::safety_thread::WorkFault::of_leg(fault.fault));
    }
    // What stands the robot and lets it go again, whatever the grade of the alarm behind
    // it. Permitted: a log subscriber formats on the heap, and the robot stands.
    match &event {
        RuntimeEvent::SafetyPaused { code } => {
            permit_alloc(|| tracing::warn!("ControlThread: paused by {code:?}"));
        }
        RuntimeEvent::SafetyResumed => {
            permit_alloc(|| tracing::warn!("ControlThread: the pause is over"));
        }
        RuntimeEvent::AlarmRegraded { code, grade } => {
            permit_alloc(|| tracing::warn!("ControlThread: {code:?} is graded {grade:?} now"));
        }
        _ => {}
    }
    if evt_tx.push(event).is_err() {
        *dropped += 1;
        if *dropped == 1 {
            permit_alloc(|| {
                tracing::warn!(
                    "ControlThread: event queue full, RuntimeEvent dropped; further drops are counted"
                );
            });
        }
    }
}

/// Hands `path` back to be freed off this thread; an empty buffer owns no memory.
fn retire_path(retire: &mut rtrb::Producer<Vec<Waypoint>>, path: Vec<Waypoint>) {
    if path.capacity() > 0
        && let Err(rtrb::PushError::Full(path)) = retire.push(path)
    {
        // Permitted: the return ring is full, so this one is freed here.
        permit_alloc(|| drop(path));
    }
}

/// Applies one command. An E-Stop goes to the safety thread as well as the
/// runtime, so the brake engages and the whole process sees the full stop; a
/// clear releases both only when the runtime accepts it.
fn handle_command(
    runtime: &mut RobotRuntime,
    cmd: ControlCommand,
    nav_requests: &mut NavRequests,
    retire: &mut rtrb::Producer<Vec<Waypoint>>,
    safety_inputs: &crate::safety_thread::SafetyInputs,
    clears_seen: &mut u64,
) {
    match cmd {
        ControlCommand::Initialize => {
            if let Err(e) = runtime.initialize() {
                permit_alloc(|| tracing::warn!("Initialize failed: {e}"));
            }
        }
        ControlCommand::StartNavigation {
            task_id,
            waypoints,
            released,
        } => {
            if let Some(count) = released {
                runtime.release_path(task_id, count);
            }
            let (result, unused) = runtime.start_path(task_id, waypoints);
            retire_path(retire, unused);
            if let Err(e) = result {
                permit_alloc(|| tracing::warn!("StartNavigation failed: {e}"));
            }
        }
        ControlCommand::ReleasePath { task_id, count } => runtime.release_path(task_id, count),
        ControlCommand::SpeedCap { take, cap_mmps } => runtime.set_fleet_speed_cap(take, cap_mmps),
        ControlCommand::SpeedCapEnd { take } => runtime.end_fleet_speed_cap(take),
        ControlCommand::EmergencyStop => {
            // Already raised when it came through the async handle.
            if !safety_inputs.is_estop_requested() {
                safety_inputs.request_estop();
            }
            runtime.emergency_stop();
        }
        ControlCommand::ClearEmergencyStop { through } => {
            alarm_reset(runtime, safety_inputs, clears_seen, through);
        }
        ControlCommand::ReleaseStop { through } => {
            release_stop(runtime, safety_inputs, clears_seen, through);
        }
        ControlCommand::CancelTask => {
            runtime.cancel_task();
        }
        ControlCommand::Hold(held) => runtime.set_held(held),
        ControlCommand::HoldForWork(held) => runtime.set_work_held(held),
        ControlCommand::SetWorkStage(stage) => {
            runtime.set_work_stage(stage);
        }
        ControlCommand::WarnNextStart => runtime.warn_next_start(),
        // The loop takes them: the localization and the reset button are its own.
        ControlCommand::SetPose(_) | ControlCommand::SetLongPress(_) => {}
        ControlCommand::SetGoal { goal } => nav_requests.ask(Some(goal)),
        ControlCommand::CancelGoal => nav_requests.ask(None),
        ControlCommand::SetLegDeviation(deviation) => {
            runtime.set_leg_deviation(deviation);
        }
        ControlCommand::SetLegTuning(tuning) => runtime.set_leg_tuning(tuning),
        ControlCommand::SetStartWarning(config) => runtime.set_start_warning(config),
        ControlCommand::SetBlockedDanger(ms) => runtime.set_blocked_danger_ms(ms),
        ControlCommand::SetDriveLimits(limits) => {
            // Permitted: limits come only when the robot's settings or what it
            // carries change, seconds apart. Taken while the robot moves they are
            // narrowed into a new set, and the box and the limits they replace are
            // freed here.
            permit_alloc(|| runtime.set_drive_limits(*limits));
        }
        ControlCommand::CheckSteering => runtime.check_steering(),
    }
}

// ── Algorithm loops ────────────────────────────────────────────────────

// RATIONALE: thread body — owns `port`, `tx`, `shutdown` for its lifetime.
// cast_possible_truncation: `epoch.elapsed().as_millis() as u64` only
// overflows after ~584 million years of uptime.
#[allow(clippy::needless_pass_by_value, clippy::cast_possible_truncation)]
fn localization_loop(
    mut port: Box<dyn LocalizationPort>,
    mut imu: crate::imu_feed::ImuInput,
    mut wheels: WatchReceiver<Wheels>,
    mut tx: WatchSender<LocalizationSample>,
    shutdown: ShutdownSignal,
) {
    let mut timer = TickTimer::from_ms(port.interval_ms());
    let epoch = std::time::Instant::now();

    tracing::info!(
        "LocalizationThread started (algo={}, interval={}ms)",
        port.name(),
        port.interval_ms(),
    );

    // Dedup cycle errors: a misconfigured algorithm errors every tick, and a
    // 50 ms loop must not turn that into log spam.
    let mut last_err: Option<String> = None;
    let mut completed = 0_u64;
    let mut made_from = None;
    let mut hint_taken = 0;
    while !shutdown.is_triggered() {
        let started = timer.begin();

        let timestamp_ms = epoch.elapsed().as_millis() as u64;
        let (imu, imu_health) = imu.latest();
        let from = wheels.latest().copied();
        if let Some((frame, place)) = from.and_then(|w| w.hint)
            && frame != hint_taken
        {
            hint_taken = frame;
            port.reset(place);
        }
        let input = LocalizationInput {
            odometry_pose: from.map_or_else(|| port.output().pose, |w| w.pose),
            scan: None, // TODO: wire ScannerPort data
            scan_health: None,
            imu,
            imu_health,
            timestamp_ms,
        };
        match port.update(&input) {
            Ok(()) => {
                completed = completed.wrapping_add(1);
                made_from = from;
                if last_err.take().is_some() {
                    tracing::info!("LocalizationThread: {} recovered", port.name());
                }
            }
            Err(e) => {
                let msg = e.to_string();
                if last_err.as_deref() != Some(&msg) {
                    tracing::warn!("LocalizationThread: {} cycle failed: {msg}", port.name());
                    last_err = Some(msg);
                }
            }
        }
        // Published whether the cycle completed or not: output() stays the last
        // valid estimate, and the count tells the reader whether it is a new one.
        tx.send_latest(LocalizationSample {
            estimate: port.output(),
            completed,
            from: made_from,
        });
        timer.wait(started);
    }

    tracing::info!("LocalizationThread shutting down");
}

// RATIONALE: thread body — owns `port`, `tx`, `requests`, `shutdown`.
// cast_possible_truncation: overflow needs ~584 million years of uptime.
#[allow(clippy::needless_pass_by_value, clippy::cast_possible_truncation)]
fn navigation_loop(
    mut port: Box<dyn NavigationPort>,
    mut tx: WatchSender<NavigationOutput>,
    mut requests: WatchReceiver<NavRequest>,
    shutdown: ShutdownSignal,
) {
    let mut timer = TickTimer::from_ms(port.interval_ms());
    let epoch = std::time::Instant::now();

    tracing::info!(
        "NavigationThread started (algo={}, interval={}ms)",
        port.name(),
        port.interval_ms(),
    );

    let mut last_err: Option<String> = None;
    let mut taken = 0_u64;
    while !shutdown.is_triggered() {
        let started = timer.begin();

        // Take the newest request, once.
        if let Some(&NavRequest { goal, number }) = requests.latest()
            && number != taken
        {
            taken = number;
            match goal {
                Some(goal) => {
                    // Log the rejection reason instead of dropping it.
                    if let Err(e) = port.set_goal(goal) {
                        tracing::warn!("NavigationThread: {} rejected goal: {e}", port.name());
                    }
                }
                None => port.cancel(),
            }
        }

        let timestamp_ms = epoch.elapsed().as_millis() as u64;
        // Placeholder inputs until localization / perception feed them.
        let input = NavigationInput {
            pose: Pose::ORIGIN, // TODO: wire from localization via watch channel
            velocity: probe_robot::types::VelocityCommand::ZERO,
            nearest_obstacle: f64::INFINITY,
            timestamp_ms,
        };
        match port.update(&input) {
            Ok(()) => {
                if last_err.take().is_some() {
                    tracing::info!("NavigationThread: {} recovered", port.name());
                }
            }
            Err(e) => {
                let msg = e.to_string();
                if last_err.as_deref() != Some(&msg) {
                    tracing::warn!("NavigationThread: {} cycle failed: {msg}", port.name());
                    last_err = Some(msg);
                }
            }
        }
        tx.send_latest(port.output());
        timer.wait(started);
    }

    tracing::info!("NavigationThread shutting down");
}

// RATIONALE: thread body — owns `port`, `tx`, `shutdown`.
// cast_possible_truncation: overflow needs ~584 million years of uptime.
#[allow(clippy::needless_pass_by_value, clippy::cast_possible_truncation)]
fn perception_loop(
    mut port: Box<dyn PerceptionPort>,
    mut tx: WatchSender<PerceptionSample>,
    shutdown: ShutdownSignal,
) {
    let mut timer = TickTimer::from_ms(port.interval_ms());
    let mut completed = 0_u64;
    let epoch = std::time::Instant::now();

    tracing::info!(
        "PerceptionThread started (algo={}, interval={}ms)",
        port.name(),
        port.interval_ms(),
    );

    let mut last_err: Option<String> = None;
    while !shutdown.is_triggered() {
        let started = timer.begin();

        let timestamp_ms = epoch.elapsed().as_millis() as u64;
        let input = PerceptionInput {
            pose: Pose::ORIGIN, // TODO: wire from localization
            scan: None,         // TODO: wire ScannerPort data
            scan_health: None,
            timestamp_ms,
        };
        match port.update(&input) {
            Ok(()) => {
                completed = completed.wrapping_add(1);
                if last_err.take().is_some() {
                    tracing::info!("PerceptionThread: {} recovered", port.name());
                }
            }
            Err(e) => {
                let msg = e.to_string();
                if last_err.as_deref() != Some(&msg) {
                    tracing::warn!("PerceptionThread: {} cycle failed: {msg}", port.name());
                    last_err = Some(msg);
                }
            }
        }
        tx.send_latest(PerceptionSample {
            output: port.output(),
            completed,
        });
        timer.wait(started);
    }

    tracing::info!("PerceptionThread shutting down");
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_fleet_interface::types::{Capabilities, capability};
    use probe_localization::StubLocalization;
    use probe_navigation::StubNavigation;
    use probe_perception::StubPerception;
    fn link(handle: &mut ControlThreadHandle) -> &mut ControlLink {
        handle.link.as_mut().expect("control link")
    }

    /// The milliseconds a run of ticks runs for in all, each begun `micros` after
    /// the one before.
    fn ticked_ms(micros: impl Iterator<Item = u64>) -> u64 {
        let mut left_over = std::time::Duration::ZERO;
        micros
            .map(|us| {
                let (ms, rest) = tick_span(std::time::Duration::from_micros(us) + left_over, 40);
                left_over = rest;
                ms
            })
            .sum()
    }

    #[test]
    fn ticks_a_hair_early_and_late_run_for_as_long_as_the_clock() {
        // A 20 ms loop woken 30 us early and late by turns: cut to whole
        // milliseconds with nothing carried, its ticks run 19 and 20 ms.
        let jitter = (0..1_000).map(|i| if i % 2 == 0 { 19_970 } else { 20_030 });
        assert_eq!(ticked_ms(jitter), 20_000);
        // Ticks all a hair short of 20 ms still add up, to within the last rest.
        assert_eq!(ticked_ms(std::iter::repeat_n(19_999, 1_000)), 19_999);
    }

    #[test]
    fn a_tick_out_of_bounds_carries_nothing_on() {
        let us = std::time::Duration::from_micros;
        assert_eq!(tick_span(us(20_400), 40), (20, us(400)));
        // Under a millisecond the tick still runs for one, which uses the time up.
        assert_eq!(tick_span(us(900), 40), (1, us(0)));
        // A stall is cut to the bound, and its lost time is not made up later.
        assert_eq!(tick_span(us(95_700), 40), (40, us(0)));
        assert_eq!(tick_span(us(40_700), 40), (40, us(700)));
    }

    fn send(handle: &mut ControlThreadHandle, cmd: ControlCommand) {
        link(handle)
            .commands
            .send(cmd)
            .expect("command queue has room");
    }

    fn drain(handle: &mut ControlThreadHandle) -> Vec<RuntimeEvent> {
        let events = &mut link(handle).events;
        std::iter::from_fn(|| events.try_recv()).collect()
    }

    /// A path dropped at a stop it missed raises the missed leg's work fault, unless
    /// its sender retries the miss.
    #[test]
    fn a_missed_stop_its_sender_retries_raises_no_work_fault() {
        use probe_robot::alarm::codes;
        let (inputs, _feeds) = crate::safety_thread::SafetyInputs::new(1.0);
        let (mut events, _reader) = rtrb::RingBuffer::new(4);
        let mut dropped = 0;
        let missed = |retried| RuntimeEvent::NavigationFailed {
            task_id: uuid::Uuid::nil(),
            fault: probe_robot::PathFault {
                leg: 0,
                fault: probe_robot::LegFault::Missed,
            },
            retried,
        };
        let raised = || {
            let mut raw = ActiveAlarms::NONE;
            inputs.raise_work_faults(&mut raw);
            raw.contains(codes::PRECISE_LEG_MISSED)
        };
        publish(&inputs, &mut events, &mut dropped, missed(true));
        assert!(!raised(), "retried by its sender");
        publish(&inputs, &mut events, &mut dropped, missed(false));
        assert!(raised());
    }

    /// A reset under a Critical fault and a software emergency stop clears the stop's
    /// request to the safety thread at once; the first safety cycle after it, carrying
    /// the Critical cause alone, lowers the stop to the fault, which stays for a
    /// restart. A stop asked after the reset still stands.
    #[test]
    fn a_reset_under_a_critical_fault_clears_the_emergency_stop_request_too() {
        use probe_robot::alarm::codes;
        let mut rt = RobotRuntime::new(test_config().robot_config);
        rt.initialize().unwrap();
        let (inputs, _feeds) = crate::safety_thread::SafetyInputs::new(1.0);
        let (mut goals, _goal_reader) = nav_requests();
        let (mut retire, _retired_reader) = rtrb::RingBuffer::new(8);
        let mut clears = inputs.estop_clears();
        handle_command(
            &mut rt,
            ControlCommand::EmergencyStop,
            &mut goals,
            &mut retire,
            &inputs,
            &mut clears,
        );
        let mut active = ActiveAlarms::NONE;
        active.raise(codes::BMS_INTERNAL_FAULT);
        active.raise(codes::ESTOP_REQUESTED);
        rt.full_stop(&active);
        rt.tick_into(20, MotionEnvelope::FULL_STOP, &active, |_| {});
        assert_eq!(rt.fault(), RobotFaultState::EmergencyStop);

        handle_command(
            &mut rt,
            ControlCommand::ClearEmergencyStop { through: None },
            &mut goals,
            &mut retire,
            &inputs,
            &mut clears,
        );
        assert_eq!(
            rt.fault(),
            RobotFaultState::EmergencyStop,
            "nothing lowers before the next safety cycle"
        );
        assert!(
            !inputs.is_estop_requested(),
            "the stop's request is cleared"
        );
        assert_eq!(clears, inputs.estop_clears());
        assert!(clears > 0);

        // The next safety cycle carries the Critical cause alone: still a fault.
        let mut next = ActiveAlarms::NONE;
        next.raise(codes::BMS_INTERNAL_FAULT);
        rt.settle_reset(&next);
        assert_eq!(rt.fault(), RobotFaultState::Fault);
        rt.full_stop(&next);
        rt.tick_into(20, MotionEnvelope::FULL_STOP, &next, |_| {});
        assert_eq!(rt.fault(), RobotFaultState::Fault);

        // A stop asked after the reset stands.
        handle_command(
            &mut rt,
            ControlCommand::EmergencyStop,
            &mut goals,
            &mut retire,
            &inputs,
            &mut clears,
        );
        assert!(inputs.is_estop_requested());
        assert_eq!(rt.fault(), RobotFaultState::EmergencyStop);
    }

    /// A path started with its release holds to it from its first cycle, though a
    /// release for another path reached the runtime just before it.
    #[test]
    fn a_path_started_with_its_release_holds_to_it_past_a_release_for_another() {
        use probe_robot::types::Waypoint;
        let mut rt = RobotRuntime::new(test_config().robot_config);
        rt.initialize().unwrap();
        let (inputs, _feeds) = crate::safety_thread::SafetyInputs::new(1.0);
        let (mut goals, _goal_reader) = nav_requests();
        let (mut retire, _retired_reader) = rtrb::RingBuffer::new(8);
        let mut clears = inputs.estop_clears();
        let piece = uuid::Uuid::new_v4();
        for cmd in [
            ControlCommand::ReleasePath {
                task_id: uuid::Uuid::new_v4(),
                count: 5,
            },
            ControlCommand::StartNavigation {
                task_id: piece,
                waypoints: vec![Waypoint::new(2.0, 0.0), Waypoint::new(4.0, 0.0)],
                released: Some(1),
            },
        ] {
            handle_command(&mut rt, cmd, &mut goals, &mut retire, &inputs, &mut clears);
        }
        for _ in 0..300 {
            let _ = rt.tick(100);
        }
        assert!(
            (rt.x() - 2.0).abs() < 0.2,
            "stands at the first: {}",
            rt.x()
        );
        assert_eq!(
            rt.run_state(),
            probe_robot::RobotRunState::Navigating,
            "not done"
        );
    }

    /// The fleet's flow cap slows a cruising robot onto it over several ticks
    /// rather than at once; a cap of 0 stands it on its path, still navigating;
    /// the end of an earlier take cannot lift it; lifted, the robot drives on to
    /// the path's end.
    #[test]
    fn a_fleet_speed_cap_eases_the_robot_down_stands_it_and_lets_it_go() {
        use probe_robot::types::Waypoint;
        let mut rt = RobotRuntime::new(test_config().robot_config);
        rt.initialize().unwrap();
        let (inputs, _feeds) = crate::safety_thread::SafetyInputs::new(1.0);
        let (mut goals, _goal_reader) = nav_requests();
        let (mut retire, _retired_reader) = rtrb::RingBuffer::new(8);
        let mut clears = inputs.estop_clears();
        let mut send = |rt: &mut RobotRuntime, cmd| {
            handle_command(rt, cmd, &mut goals, &mut retire, &inputs, &mut clears);
        };
        send(
            &mut rt,
            ControlCommand::StartNavigation {
                task_id: uuid::Uuid::new_v4(),
                waypoints: vec![Waypoint::new(30.0, 0.0)],
                released: None,
            },
        );
        for _ in 0..100 {
            let _ = rt.tick(100);
        }
        let cruise = rt.current_velocity().linear;
        assert!(cruise > 0.3, "cruising: {cruise}");

        send(
            &mut rt,
            ControlCommand::SpeedCap {
                take: 1,
                cap_mmps: Some(200),
            },
        );
        let _ = rt.tick(100);
        assert!(
            rt.current_velocity().linear > 0.2,
            "eased onto, not cut: {}",
            rt.current_velocity().linear
        );
        for _ in 0..50 {
            let _ = rt.tick(100);
        }
        assert!(
            rt.current_velocity().linear <= 0.2 + 1e-6,
            "held to the cap: {}",
            rt.current_velocity().linear
        );
        assert!((rt.drive_overlay().fleet_speed_mps - 0.2).abs() < 1e-9);

        send(
            &mut rt,
            ControlCommand::SpeedCap {
                take: 1,
                cap_mmps: Some(0),
            },
        );
        for _ in 0..50 {
            let _ = rt.tick(100);
        }
        let stood_at = rt.x();
        assert!(rt.current_velocity().is_stopped(), "stands on a cap of 0");
        assert!(stood_at < 29.0, "short of the end: {stood_at}");
        assert_eq!(rt.run_state(), probe_robot::RobotRunState::Navigating);

        send(
            &mut rt,
            ControlCommand::SpeedCap {
                take: 0,
                cap_mmps: None,
            },
        );
        for _ in 0..20 {
            let _ = rt.tick(100);
        }
        assert!(
            (rt.x() - stood_at).abs() < 1e-6,
            "an earlier take lifts nothing"
        );

        send(
            &mut rt,
            ControlCommand::SpeedCap {
                take: 1,
                cap_mmps: None,
            },
        );
        for _ in 0..1000 {
            let _ = rt.tick(100);
        }
        assert!(
            (rt.x() - 30.0).abs() < 0.2,
            "drives on to the end: {}",
            rt.x()
        );
        assert!(rt.drive_overlay().fleet_speed_mps.is_infinite());
    }

    /// A fresh runtime standing at the origin facing +x that gives the start
    /// warning by `warning`, and a sender of commands to it.
    fn standing(
        warning: probe_robot::StartWarningConfig,
    ) -> (RobotRuntime, impl FnMut(&mut RobotRuntime, ControlCommand)) {
        let config = test_config().robot_config.with_start_warning(warning);
        let mut rt = RobotRuntime::new(config);
        rt.initialize().unwrap();
        let (inputs, _feeds) = crate::safety_thread::SafetyInputs::new(1.0);
        let (mut goals, goal_reader) = nav_requests();
        let (mut retire, retired_reader) = rtrb::RingBuffer::new(8);
        let mut clears = inputs.estop_clears();
        let send = move |rt: &mut RobotRuntime, cmd| {
            let _keep = (&goal_reader, &retired_reader);
            handle_command(rt, cmd, &mut goals, &mut retire, &inputs, &mut clears);
        };
        (rt, send)
    }

    #[test]
    fn a_start_warning_set_anew_is_given_at_the_next_start() {
        let (mut rt, mut send) = standing(test_config().robot_config.start_warning);
        send(
            &mut rt,
            ControlCommand::SetStartWarning(probe_robot::StartWarningConfig {
                standstill_ms: 1_000,
                warning_ms: 4_000,
            }),
        );
        send(
            &mut rt,
            ControlCommand::StartNavigation {
                task_id: uuid::Uuid::new_v4(),
                waypoints: vec![probe_robot::types::Waypoint::new(5.0, 0.0)],
                released: None,
            },
        );
        let mut stood_ms = 0;
        while rt.current_velocity().is_stopped() && stood_ms < 10_000 {
            let _ = rt.tick(100);
            stood_ms += 100;
        }
        assert!((4_000..=4_300).contains(&stood_ms), "{stood_ms}");
    }

    /// A robot a cap of 0 stood on a straight path asks for its brake held, as
    /// standing anywhere else: the cap is a stand. See ADR-079 D22.
    #[test]
    fn a_robot_stood_by_a_cap_of_0_wants_its_brake_held() {
        let (mut rt, mut send) = cruising(test_config().robot_config.start_warning);
        send(
            &mut rt,
            ControlCommand::SpeedCap {
                take: 1,
                cap_mmps: Some(0),
            },
        );
        for _ in 0..60 {
            let _ = rt.tick(100);
        }
        assert!(rt.current_velocity().is_stopped());
        assert!(!rt.wants_brake_released(), "standing, the brake is held");
        send(
            &mut rt,
            ControlCommand::SpeedCap {
                take: 1,
                cap_mmps: None,
            },
        );
        for _ in 0..20 {
            let _ = rt.tick(100);
        }
        assert!(rt.wants_brake_released(), "on once the cap lifts");
        assert!(!rt.current_velocity().is_stopped());
    }

    /// A robot held to a cap of 0 on a path that begins with a turn on the spot
    /// does not turn: a cap of 0 stands it, turning included, and its brake is
    /// held. Once the cap lifts it turns and drives.
    #[test]
    fn a_cap_of_0_holds_a_robot_from_turning_on_the_spot() {
        use probe_robot::types::Waypoint;
        let (mut rt, mut send) = standing(test_config().robot_config.start_warning);
        send(
            &mut rt,
            ControlCommand::StartNavigation {
                task_id: uuid::Uuid::new_v4(),
                waypoints: vec![Waypoint::new(0.0, 10.0)],
                released: None,
            },
        );
        send(
            &mut rt,
            ControlCommand::SpeedCap {
                take: 1,
                cap_mmps: Some(0),
            },
        );
        let heading = rt.theta();
        for _ in 0..30 {
            let _ = rt.tick(100);
            assert!(rt.current_velocity().is_stopped(), "no turn on a cap of 0");
        }
        assert!((rt.theta() - heading).abs() < 1e-9);
        assert!(!rt.wants_brake_released(), "standing, the brake is held");
        send(
            &mut rt,
            ControlCommand::SpeedCap {
                take: 1,
                cap_mmps: None,
            },
        );
        for _ in 0..100 {
            let _ = rt.tick(100);
        }
        assert!(
            rt.y() > 1.0,
            "turned and drove once the cap lifted: {}",
            rt.y()
        );
    }

    /// Starts a 30 m path on a fresh runtime that gives the start warning by
    /// `warning`, and drives it at its cruise speed, past the first start's
    /// warning; returns the runtime and a sender of commands to it.
    fn cruising(
        warning: probe_robot::StartWarningConfig,
    ) -> (RobotRuntime, impl FnMut(&mut RobotRuntime, ControlCommand)) {
        use probe_robot::types::Waypoint;
        let (mut rt, mut send) = standing(warning);
        send(
            &mut rt,
            ControlCommand::StartNavigation {
                task_id: uuid::Uuid::new_v4(),
                waypoints: vec![Waypoint::new(30.0, 0.0)],
                released: None,
            },
        );
        for _ in 0..100 {
            let _ = rt.tick(100);
        }
        assert!(rt.current_velocity().linear > 0.3, "cruising");
        (rt, send)
    }

    /// A robot stood on its path by a cap of 0 for longer than the standstill
    /// that calls for the start warning gives the warning, still, before it moves
    /// on once the cap lifts, as after a pause; a short stand moves on at once.
    #[test]
    fn a_long_stand_on_a_cap_of_0_is_warned_before_the_robot_moves_on() {
        use probe_device::IndicatorMode;
        let (mut rt, mut send) = cruising(probe_robot::StartWarningConfig::default());

        send(
            &mut rt,
            ControlCommand::SpeedCap {
                take: 1,
                cap_mmps: Some(0),
            },
        );
        for _ in 0..40 {
            let _ = rt.tick(100);
        }
        assert!(rt.current_velocity().is_stopped());
        send(
            &mut rt,
            ControlCommand::SpeedCap {
                take: 1,
                cap_mmps: None,
            },
        );
        let _ = rt.tick(100);
        let _ = rt.tick(100);
        assert!(
            !rt.current_velocity().is_stopped(),
            "a short stand: on at once"
        );

        send(
            &mut rt,
            ControlCommand::SpeedCap {
                take: 1,
                cap_mmps: Some(0),
            },
        );
        for _ in 0..200 {
            let _ = rt.tick(100);
        }
        let stood_at = rt.x();
        send(
            &mut rt,
            ControlCommand::SpeedCap {
                take: 1,
                cap_mmps: None,
            },
        );
        let mut warned = 0;
        for _ in 0..15 {
            let _ = rt.tick(100);
            if rt.indicator_mode() == IndicatorMode::StartWarning {
                warned += 1;
            }
        }
        assert!(warned >= 10, "warned before it moved on: {warned} ticks");
        assert!((rt.x() - stood_at).abs() < 1e-6, "still while it warns");
        for _ in 0..20 {
            let _ = rt.tick(100);
        }
        assert!(rt.x() > stood_at + 0.1, "on once warned: {}", rt.x());
    }

    /// The fleet's cap of `cap_mmps` for the first take.
    const fn cap(cap_mmps: Option<u32>) -> ControlCommand {
        ControlCommand::SpeedCap { take: 1, cap_mmps }
    }

    /// Stands a cruising robot on a cap of 0 well past the standstill that calls
    /// for the start warning, then lifts the cap and runs `ticks` ticks of its
    /// warning; returns the runtime and its sender.
    fn warning_after_a_long_stand(
        ticks: usize,
    ) -> (RobotRuntime, impl FnMut(&mut RobotRuntime, ControlCommand)) {
        use probe_device::IndicatorMode;
        let (mut rt, mut send) = cruising(probe_robot::StartWarningConfig::default());
        send(&mut rt, cap(Some(0)));
        for _ in 0..200 {
            let _ = rt.tick(100);
        }
        send(&mut rt, cap(None));
        for _ in 0..ticks {
            let _ = rt.tick(100);
        }
        assert_eq!(rt.indicator_mode(), IndicatorMode::StartWarning, "warning");
        (rt, send)
    }

    /// Runs `ticks` ticks and counts those the robot warned in, asserting it stood
    /// still with its brake held through each.
    fn warned_ticks(rt: &mut RobotRuntime, ticks: usize) -> usize {
        use probe_device::IndicatorMode;
        let stood_at = rt.x();
        let mut warned = 0;
        for _ in 0..ticks {
            let _ = rt.tick(100);
            if rt.indicator_mode() == IndicatorMode::StartWarning {
                warned += 1;
                assert!((rt.x() - stood_at).abs() < 1e-6, "still while it warns");
                assert!(!rt.wants_brake_released(), "the brake held while it warns");
            }
        }
        warned
    }

    /// A cap of 0 that stands the robot again while it warns ends the warning
    /// with the start it warned of not made: the stand goes on, and the robot
    /// warns again once the cap lifts, however long the warning would have run.
    /// See ADR-079 D24.
    #[test]
    fn a_warning_cut_short_by_a_cap_of_0_is_given_again_as_the_robot_moves_on() {
        let (mut rt, mut send) = warning_after_a_long_stand(5);
        send(&mut rt, cap(Some(0)));
        for _ in 0..40 {
            let _ = rt.tick(100);
        }
        assert!(rt.current_velocity().is_stopped());
        send(&mut rt, cap(None));
        let warned = warned_ticks(&mut rt, 15);
        assert!(
            warned >= 10,
            "warned again before it moved on: {warned} ticks"
        );
    }

    /// A pause in the warning drops it as well, and the robot warns again as the
    /// pause ends.
    #[test]
    fn a_warning_cut_short_by_a_pause_is_given_again_as_the_pause_ends() {
        let (mut rt, mut send) = warning_after_a_long_stand(5);
        send(&mut rt, ControlCommand::Hold(true));
        for _ in 0..40 {
            let _ = rt.tick(100);
        }
        send(&mut rt, ControlCommand::Hold(false));
        let warned = warned_ticks(&mut rt, 15);
        assert!(
            warned >= 10,
            "warned again as the pause ended: {warned} ticks"
        );
    }

    /// A task cancelled in the warning ends without the start; the robot's next
    /// task, set off from the same stand, is warned of.
    #[test]
    fn a_warning_cut_short_by_a_cancel_is_given_for_the_next_task() {
        use probe_robot::types::Waypoint;
        let (mut rt, mut send) = warning_after_a_long_stand(5);
        send(&mut rt, ControlCommand::CancelTask);
        for _ in 0..20 {
            let _ = rt.tick(100);
        }
        assert!(!rt.run_state().is_active(), "the cancel ended the task");
        let ahead = rt.x() + 10.0;
        send(
            &mut rt,
            ControlCommand::StartNavigation {
                task_id: uuid::Uuid::new_v4(),
                waypoints: vec![Waypoint::new(ahead, 0.0)],
                released: None,
            },
        );
        let warned = warned_ticks(&mut rt, 15);
        assert!(warned >= 10, "warned before the next task: {warned} ticks");
    }

    /// A cap below the profile's least speed, one the robot cannot hold steadily,
    /// reads as 0 and stands it; one at or above it is driven at.
    #[test]
    fn a_fleet_speed_cap_below_the_least_speed_stands_the_robot() {
        let (mut rt, mut send) = cruising(test_config().robot_config.start_warning);
        send(
            &mut rt,
            ControlCommand::SpeedCap {
                take: 1,
                cap_mmps: Some(30),
            },
        );
        for _ in 0..50 {
            let _ = rt.tick(100);
        }
        let stood_at = rt.x();
        for _ in 0..20 {
            let _ = rt.tick(100);
        }
        assert!((rt.x() - stood_at).abs() < 1e-6, "stands below 0.05 m/s");
        assert!(
            rt.drive_overlay().fleet_speed_mps.abs() < 1e-12,
            "said as 0"
        );

        send(
            &mut rt,
            ControlCommand::SpeedCap {
                take: 1,
                cap_mmps: Some(60),
            },
        );
        for _ in 0..50 {
            let _ = rt.tick(100);
        }
        let speed = rt.current_velocity().linear;
        assert!((speed - 0.06).abs() < 1e-6, "driven at the cap: {speed}");
    }

    /// The fleet's cap and its pause hold apart: a cap that comes during a pause
    /// holds once the pause lifts, and the pause still stands a capped robot.
    #[test]
    fn a_fleet_speed_cap_and_a_pause_hold_apart() {
        let (mut rt, mut send) = cruising(test_config().robot_config.start_warning);
        send(&mut rt, ControlCommand::Hold(true));
        send(
            &mut rt,
            ControlCommand::SpeedCap {
                take: 1,
                cap_mmps: Some(200),
            },
        );
        for _ in 0..50 {
            let _ = rt.tick(100);
        }
        assert!(rt.current_velocity().is_stopped(), "the pause stands it");
        send(&mut rt, ControlCommand::Hold(false));
        let mut top: f64 = 0.0;
        for _ in 0..100 {
            let _ = rt.tick(100);
            top = top.max(rt.current_velocity().linear);
        }
        assert!(top > 0.1 && top <= 0.2 + 1e-6, "on, under the cap: {top}");
    }

    /// An alarm the control loop raises for one tick and drops is still in the
    /// raised-since set the fleet's next frame takes, once.
    #[test]
    fn an_alarm_the_control_loop_raised_for_a_tick_is_reported_once() {
        use probe_robot::alarm::codes::LOCALIZATION_DEGRADED;
        let (safety, _feeds) = crate::safety_thread::SafetyInputs::new(1.0);
        let (_link, mut ends) = control_link();
        let mut rt = RobotRuntime::new(test_config().robot_config);
        for up in [true, false] {
            let mut alarms = ActiveAlarms::NONE;
            alarms.set(LOCALIZATION_DEGRADED, up);
            rt.tick_into(20, MotionEnvelope::FULL_STOP, &alarms, |_| {});
            publish_state(&mut ends, &mut rt, &safety, (true, Some(0.8)));
        }
        assert!(safety.take_raised_since().contains(LOCALIZATION_DEGRADED));
        assert!(
            !safety.take_raised_since().contains(LOCALIZATION_DEGRADED),
            "once"
        );
    }

    #[test]
    fn the_fleets_deviation_limits_reach_the_runtime() {
        let mut rt = RobotRuntime::new(test_config().robot_config);
        assert_eq!(rt.leg_deviation(), None, "none until the fleet sets them");
        let (inputs, _feeds) = crate::safety_thread::SafetyInputs::new(1.0);
        let (mut goals, _goal_reader) = nav_requests();
        let (mut retire, _retired_reader) = rtrb::RingBuffer::new(8);
        let mut clears = inputs.estop_clears();
        let limits = probe_robot::LegDeviation {
            line_m: 0.2,
            heading_rad: 0.3,
        };
        handle_command(
            &mut rt,
            ControlCommand::SetLegDeviation(Some(limits)),
            &mut goals,
            &mut retire,
            &inputs,
            &mut clears,
        );
        assert_eq!(rt.leg_deviation(), Some(limits));

        let tuning = probe_robot::LegTuning {
            creep_mps: 0.02,
            ..probe_robot::LegTuning::default()
        };
        handle_command(
            &mut rt,
            ControlCommand::SetLegTuning(tuning),
            &mut goals,
            &mut retire,
            &inputs,
            &mut clears,
        );
        assert_eq!(
            rt.leg_deviation(),
            Some(limits),
            "a tuning set anew leaves them"
        );
    }

    /// Drive limits taken while the robot moves narrow at once and wait to widen
    /// until it stands, and the tick it stands in swaps them in without freeing:
    /// every tick runs under the allocation guard, as the control loop does.
    #[test]
    fn drive_limits_taken_on_the_way_swap_in_once_the_robot_stands_without_freeing() {
        use probe_robot::payload_limits::DriveComposer;

        let mut rt = RobotRuntime::new(test_config().robot_config);
        rt.initialize().unwrap();
        let (inputs, _feeds) = crate::safety_thread::SafetyInputs::new(1.0);
        let (mut goals, _goal_reader) = nav_requests();
        let (mut retire, _retired_reader) = rtrb::RingBuffer::new(8);
        let mut clears = inputs.estop_clears();
        let hardware = rt.hardware_limits();
        // A payload's name in each limit's source, so the limits own memory to free, and
        // speeds it shakes at, a number of their own in each.
        let tuned_to = |speed: f64, shakes_at: &[f64]| {
            let mut settings = probe_fleet_interface::DriveSettings::default();
            settings.loads.resize_with(1, Default::default);
            settings.loads[0].payload = "glass".into();
            settings.loads[0].weight_kg = Some(0.0);
            settings.loads[0].pinned.limits.speed_mps = Some(speed);
            let bands: Vec<_> = shakes_at
                .iter()
                .map(|low| {
                    serde_json::json!({
                        "low_mps": low, "high_mps": low + 0.01, "min_accel_mps2": 0.1,
                    })
                })
                .collect();
            settings.loads[0].pinned.bands = serde_json::from_value(bands.into()).unwrap();
            let mut composer = DriveComposer::new(hardware);
            composer.set_settings(Some(&settings));
            Box::new(
                composer
                    .compose(probe_robot::Load::Present)
                    .unwrap()
                    .unwrap(),
            )
        };
        let (fast, slow, again) = (
            tuned_to(0.6, &[0.05]),
            tuned_to(0.3, &[0.05, 0.08]),
            tuned_to(0.6, &[0.03, 0.05, 0.08]),
        );
        let speed = |rt: &RobotRuntime| {
            rt.drive_limits()
                .and_then(|limits| limits.axes.speed_mps.as_ref())
                .map(|limit| limit.value)
        };
        let mut command = |rt: &mut RobotRuntime, cmd: ControlCommand| {
            assert_no_alloc(|| {
                handle_command(rt, cmd, &mut goals, &mut retire, &inputs, &mut clears);
            });
        };
        // Each tick publishes as the loop does: the report goes out without
        // allocating, as the limits it reports swap in.
        let (mut link, mut ends) = control_link();
        let mut tick = |rt: &mut RobotRuntime| {
            assert_no_alloc(|| {
                rt.tick_into(
                    20,
                    MotionEnvelope::UNRESTRICTED,
                    &ActiveAlarms::NONE,
                    |_| {},
                );
                publish_state(&mut ends, rt, &inputs, (true, Some(0.8)));
            });
        };
        let reported = |link: &mut ControlLink| {
            link.latest_drive_report()
                .and_then(|report| report.axes.speed_mps.clone())
                .map(|limit| (limit.value, limit.source))
        };
        let glass = probe_fleet_interface::LimitSource::Pinned {
            payload: "glass".into(),
        };

        command(&mut rt, ControlCommand::SetDriveLimits(fast));
        let path = vec![probe_robot::types::Waypoint::new(3.0, 0.0)];
        command(
            &mut rt,
            ControlCommand::StartNavigation {
                task_id: uuid::Uuid::new_v4(),
                waypoints: path,
                released: None,
            },
        );
        for _ in 0..50 {
            tick(&mut rt);
        }
        assert!(rt.current_velocity().ground_speed() > 0.1, "on its way");
        assert_eq!(reported(&mut link), Some((0.6, glass.clone())));
        command(&mut rt, ControlCommand::SetDriveLimits(slow));
        assert_eq!(speed(&rt), Some(0.3), "narrowed at once");
        command(&mut rt, ControlCommand::SetDriveLimits(again));
        assert_eq!(speed(&rt), Some(0.3), "kept until it stands");
        tick(&mut rt);
        assert_eq!(
            reported(&mut link),
            Some((0.3, glass.clone())),
            "as applied"
        );
        tick(&mut rt);
        assert_eq!(reported(&mut link), None, "reported once");
        for _ in 0..1_000 {
            tick(&mut rt);
        }
        assert!(rt.current_velocity().is_stopped());
        assert_eq!(speed(&rt), Some(0.6), "widened standing");
        assert_eq!(reported(&mut link), Some((0.6, glass)), "as swapped in");
    }

    fn test_config() -> ControlThreadConfig {
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION);
        // The start warning has tests of its own; these start without it.
        let robot_config = RobotRuntimeConfig::new(uuid::Uuid::new_v4(), caps).with_start_warning(
            probe_robot::StartWarningConfig {
                warning_ms: 0,
                ..probe_robot::StartWarningConfig::default()
            },
        );
        ControlThreadConfig {
            interval_ms: 20,
            robot_config,
            initial_pose: InitialPose::Immediate,
            system_reset: SystemResetConfig::default(),
        }
    }

    #[test]
    fn watch_channel_latest() {
        let (mut tx, mut rx) = watch_channel::<u32>();
        assert!(rx.latest().is_none());

        tx.send_latest(1);
        tx.send_latest(2);
        tx.send_latest(3);

        // Unread values are overwritten; only the latest survives.
        let val = rx.latest().unwrap();
        assert_eq!(*val, 3, "should always get the latest value");
    }

    #[test]
    fn spawn_and_shutdown() {
        let shutdown = ShutdownSignal::new();
        let (safety_inputs, safety_feeds) = crate::safety_thread::SafetyInputs::new(1.0);
        // No safety loop runs here to make the start-up check's verdict.
        safety_inputs.record_boot(crate::safety_thread::BootVerdict::Passed, 0);
        let safety_inputs = std::sync::Arc::new(safety_inputs);
        let (_publisher, health) = crate::thread::health_channel();

        let handle = spawn(
            test_config(),
            safety_inputs,
            safety_feeds,
            health,
            shutdown.clone(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
            crate::imu_feed::imu_channel().1,
        );

        cycles_pass(&handle.heartbeat, 2);

        shutdown.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn command_initialize() {
        let shutdown = ShutdownSignal::new();
        let (safety_inputs, safety_feeds) = crate::safety_thread::SafetyInputs::new(1.0);
        // No safety loop runs here to make the start-up check's verdict.
        safety_inputs.record_boot(crate::safety_thread::BootVerdict::Passed, 0);
        let safety_inputs = std::sync::Arc::new(safety_inputs);
        let (_publisher, health) = crate::thread::health_channel();

        let mut handle = spawn(
            test_config(),
            safety_inputs,
            safety_feeds,
            health,
            shutdown.clone(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
            crate::imu_feed::imu_channel().1,
        );

        // Send initialize command
        send(&mut handle, ControlCommand::Initialize);

        // Should have events (StateChanged: Initializing → Idle)
        let mut events = Vec::new();
        let has_state_change = eventually(|| {
            events.extend(drain(&mut handle));
            events.iter().any(|e| {
                matches!(
                    e,
                    RuntimeEvent::StateChanged {
                        to: probe_robot::RobotRunState::Idle,
                        ..
                    }
                )
            })
        });
        assert!(
            has_state_change,
            "should have Idle transition, events: {events:?}"
        );

        shutdown.trigger();
        handle.join().unwrap();
    }

    /// The operating switch sets the mode, read every tick; a held joystick does not.
    #[test]
    fn the_operating_switch_moves_the_mode_and_the_joystick_does_not() {
        use crate::joystick_thread::JoystickCommand;
        use probe_device::SwitchPosition;

        let shutdown = ShutdownSignal::new();
        let (safety_inputs, safety_feeds) = crate::safety_thread::SafetyInputs::new(1.0);
        // No safety loop runs here to make the start-up check's verdict.
        safety_inputs.record_boot(crate::safety_thread::BootVerdict::Passed, 0);
        let safety_inputs = std::sync::Arc::new(safety_inputs);
        let mut handle = spawn(
            test_config(),
            safety_inputs.clone(),
            safety_feeds,
            crate::thread::health_channel().1,
            shutdown.clone(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
            crate::imu_feed::imu_channel().1,
        );

        let drain_modes = |h: &mut ControlThreadHandle| {
            drain(h)
                .into_iter()
                .filter_map(|e| match e {
                    RuntimeEvent::ModeChanged { to, .. } => Some(to),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };

        // A person holds the joystick's enable button: the mode does not move.
        let mut writer = handle.manual_writer.take().expect("writer not taken");
        writer.set(JoystickCommand {
            active: true,
            ..JoystickCommand::NEUTRAL
        });
        cycles_pass(&handle.heartbeat, 6);
        assert!(
            drain_modes(&mut handle).is_empty(),
            "the joystick never changes the mode"
        );

        // The switch is turned to manual, then back to automatic.
        assert!(safety_inputs.set_software_switch(SwitchPosition::Manual));
        cycles_pass(&handle.heartbeat, 6);
        assert_eq!(
            drain_modes(&mut handle),
            [probe_robot::RobotModeState::Manual]
        );
        assert!(safety_inputs.set_software_switch(SwitchPosition::Automatic));
        cycles_pass(&handle.heartbeat, 6);
        assert_eq!(
            drain_modes(&mut handle),
            [probe_robot::RobotModeState::Automatic]
        );

        shutdown.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn a_refused_path_goes_back_to_the_async_side_to_be_freed() {
        use probe_robot::types::Waypoint;

        let shutdown = ShutdownSignal::new();
        let (safety_inputs, safety_feeds) = crate::safety_thread::SafetyInputs::new(1.0);
        // No safety loop runs here to make the start-up check's verdict.
        safety_inputs.record_boot(crate::safety_thread::BootVerdict::Passed, 0);
        let mut handle = spawn(
            test_config(),
            std::sync::Arc::new(safety_inputs),
            safety_feeds,
            crate::thread::health_channel().1,
            shutdown.clone(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
            crate::imu_feed::imu_channel().1,
        );
        send(&mut handle, ControlCommand::Initialize);
        for _ in 0..2 {
            send(
                &mut handle,
                ControlCommand::StartNavigation {
                    task_id: uuid::Uuid::new_v4(),
                    waypoints: vec![Waypoint::new(50.0, 0.0)],
                    released: None,
                },
            );
        }

        // The second start was refused while navigating; its buffer waits here.
        let mut returned = 0;
        let mut count = |handle: &mut ControlThreadHandle| {
            while link(handle).retired.pop().is_ok() {
                returned += 1;
            }
            returned
        };
        assert!(eventually(|| count(&mut handle) > 0));
        cycles_pass(&handle.heartbeat, 2);
        assert_eq!(count(&mut handle), 1, "and no other");

        shutdown.trigger();
        handle.join().unwrap();
    }

    /// A path let go by a stop or a cancel is freed off the loop, its curves with it: the
    /// loop aborts on a heap call of its own here, as nobody else holds them.
    #[test]
    fn a_path_let_go_leaves_the_loop_to_be_freed() {
        use probe_robot::curve::LegCurve;

        let mut config = test_config();
        config.robot_config = config.robot_config.with_leg_tuning(probe_robot::LegTuning {
            curve_lateral_accel: Some(0.5),
            ..probe_robot::LegTuning::default()
        });
        let shutdown = ShutdownSignal::new();
        let (safety_inputs, safety_feeds) = crate::safety_thread::SafetyInputs::new(1.0);
        safety_inputs.record_boot(crate::safety_thread::BootVerdict::Passed, 0);
        let mut handle = spawn(
            config,
            std::sync::Arc::new(safety_inputs),
            safety_feeds,
            crate::thread::health_channel().1,
            shutdown.clone(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
            crate::imu_feed::imu_channel().1,
        );
        send(&mut handle, ControlCommand::Initialize);
        assert!(eventually(|| {
            latest_duty(&mut handle).run == probe_robot::RobotRunState::Idle
        }));
        // Built anew for each path, so the loop holds the only one.
        let curve = || -> LegCurve {
            serde_json::from_value(serde_json::json!({
                "degree": 1,
                "knot_vector": [0.0, 0.0, 1.0, 1.0],
                "control_points": [
                    { "x": 0.0, "y": 0.0, "weight": 1.0 },
                    { "x": 50.0, "y": 0.0, "weight": 1.0 },
                ],
            }))
            .expect("a line is a curve")
        };
        for (n, ends) in [ControlCommand::CancelTask, ControlCommand::EmergencyStop]
            .into_iter()
            .enumerate()
        {
            let waypoints = vec![Waypoint::new(50.0, 0.0).with_curve(curve())];
            send(
                &mut handle,
                ControlCommand::StartNavigation {
                    task_id: uuid::Uuid::new_v4(),
                    waypoints,
                    released: None,
                },
            );
            let drives = |handle: &mut ControlThreadHandle, on: bool| {
                let done =
                    eventually(|| link(handle).duty.latest().map(|d| d.task.is_some()) == Some(on));
                assert!(done, "end {n}: task {on}");
            };
            drives(&mut handle, true);
            send(&mut handle, ends);
            drives(&mut handle, false);
            let retired = &mut link(&mut handle).retired;
            let paths = std::iter::from_fn(|| retired.pop().ok());
            assert_eq!(paths.filter(|path| !path.is_empty()).count(), 1, "end {n}");
        }
        shutdown.trigger();
        handle.join().unwrap();
    }

    /// Waits for the task `task_id` to end and returns its last event.
    fn task_end(handle: &mut ControlThreadHandle, task_id: uuid::Uuid) -> Option<RuntimeEvent> {
        let mut end = None;
        eventually(|| {
            end = drain(handle).into_iter().find(|e| {
                matches!(e,
                    RuntimeEvent::NavigationCompleted { task_id: t }
                    | RuntimeEvent::NavigationFailed { task_id: t, .. } if *t == task_id)
            });
            end.is_some()
        });
        end
    }

    /// A docking leg and a leg found undrivable on the way both run in the guarded
    /// control loop, which aborts the test binary on any heap call.
    #[test]
    fn legs_with_an_attitude_rule_run_in_the_real_time_loop() {
        use probe_robot::types::{Attitude, Leg};

        let shutdown = ShutdownSignal::new();
        let (safety_inputs, safety_feeds) = crate::safety_thread::SafetyInputs::new(1.0);
        // No safety loop runs here to make the start-up check's verdict.
        safety_inputs.record_boot(crate::safety_thread::BootVerdict::Passed, 0);
        let safety_inputs = std::sync::Arc::new(safety_inputs);
        let mut handle = spawn(
            test_config(),
            std::sync::Arc::clone(&safety_inputs),
            safety_feeds,
            crate::thread::health_channel().1,
            shutdown.clone(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
            crate::imu_feed::imu_channel().1,
        );
        send(&mut handle, ControlCommand::Initialize);
        let path_faults = || {
            let mut raised = ActiveAlarms::NONE;
            safety_inputs.raise_work_faults(&mut raised);
            raised.contains(probe_robot::alarm::codes::PATH_LEG_UNDRIVABLE)
        };
        let leg = |heading, turn_at_start| Leg {
            attitude: Attitude::Fixed { heading },
            turn_at_start,
            precise: true,
            speed_limit: None,
        };

        let dock = uuid::Uuid::new_v4();
        send(
            &mut handle,
            ControlCommand::StartNavigation {
                task_id: dock,
                waypoints: vec![Waypoint::new(0.05, 0.0).with_leg(leg(0.0, true))],
                released: None,
            },
        );
        let end = task_end(&mut handle, dock);
        assert!(
            matches!(end, Some(RuntimeEvent::NavigationCompleted { .. })),
            "{end:?}"
        );
        assert!(!path_faults());

        // The free leg ends facing +x; the next allows no turn to +y.
        let stuck = uuid::Uuid::new_v4();
        send(
            &mut handle,
            ControlCommand::StartNavigation {
                task_id: stuck,
                waypoints: vec![
                    Waypoint::new(0.4, 0.0),
                    Waypoint::new(0.4, 0.3).with_leg(leg(std::f64::consts::FRAC_PI_2, false)),
                ],
                released: None,
            },
        );
        let end = task_end(&mut handle, stuck);
        assert!(
            matches!(end, Some(RuntimeEvent::NavigationFailed { .. })),
            "{end:?}"
        );
        assert!(path_faults(), "the leg it gave up on stands for a person");

        shutdown.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn pose_published() {
        let shutdown = ShutdownSignal::new();
        let (safety_inputs, safety_feeds) = crate::safety_thread::SafetyInputs::new(1.0);
        // No safety loop runs here to make the start-up check's verdict.
        safety_inputs.record_boot(crate::safety_thread::BootVerdict::Passed, 0);
        let safety_inputs = std::sync::Arc::new(safety_inputs);
        let (_publisher, health) = crate::thread::health_channel();

        let mut handle = spawn(
            test_config(),
            safety_inputs,
            safety_feeds,
            health,
            shutdown.clone(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
            crate::imu_feed::imu_channel().1,
        );

        // Initialize
        send(&mut handle, ControlCommand::Initialize);

        // Should have a pose
        assert!(eventually(|| link(&mut handle).motion.latest().is_some()));

        shutdown.trigger();
        handle.join().unwrap();
    }

    /// Polls `check` until it holds. A check that never does is given up on after a minute.
    ///
    /// The safety and control threads run every 10 and 20 ms, but a loaded CI
    /// runner can starve them far past a fixed wait.
    fn eventually(mut check: impl FnMut() -> bool) -> bool {
        // A wall clock bound on what never comes.
        let deadline = std::time::Instant::now() + std::time::Duration::from_mins(1);
        loop {
            if check() {
                return true;
            }
            if std::time::Instant::now() > deadline {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// Waits until the loop of `heartbeat` has run `cycles` more, two at least: the last of
    /// them began after the call, so it saw all that was there by then. What has not
    /// happened by then, the loop had its chance to do.
    fn cycles_pass(heartbeat: &Heartbeat, cycles: u64) {
        let until = heartbeat.count() + cycles.max(2);
        assert!(eventually(|| heartbeat.count() >= until), "the loop runs");
    }

    /// The last fault the runtime reported, draining the event channel.
    fn last_fault(
        handle: &mut ControlThreadHandle,
        last: probe_robot::RobotFaultState,
    ) -> probe_robot::RobotFaultState {
        let mut fault = last;
        for e in drain(handle) {
            if let RuntimeEvent::FaultChanged { to, .. } = e {
                fault = to;
            }
        }
        fault
    }

    /// A software E-Stop reaches the safety thread (which engages the brake
    /// on a full stop), and a clear releases it without the control loop
    /// latching it again from a safety cycle that sampled before the clear.
    #[test]
    fn software_estop_goes_through_the_safety_thread_and_clears_for_good() {
        use probe_robot::{AlarmGrade, RobotFaultState};

        let shutdown = ShutdownSignal::new();
        let mut safety = crate::safety_thread::spawn(
            crate::safety_thread::SafetyThreadConfig::default(),
            shutdown.clone(),
        );
        let mut handle = spawn(
            test_config(),
            safety.inputs().clone(),
            safety.take_feeds().expect("feeds"),
            safety.health.clone(),
            shutdown.clone(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
            crate::imu_feed::imu_channel().1,
        );
        send(&mut handle, ControlCommand::Initialize);
        send(&mut handle, ControlCommand::EmergencyStop);

        assert!(eventually(|| safety.inputs().is_estop_requested()));
        assert!(eventually(|| {
            safety.health_snapshot().grade == Some(AlarmGrade::Emergency)
        }));
        let mut fault = RobotFaultState::None;
        assert!(eventually(|| {
            fault = last_fault(&mut handle, fault);
            fault == RobotFaultState::EmergencyStop
        }));
        // The request reaches the alarms only after a safety cycle and then a
        // control cycle.
        assert!(eventually(|| {
            handle
                .link
                .as_mut()
                .expect("link")
                .alarms
                .latest()
                .is_some_and(|a| a.contains(probe_robot::alarm::codes::ESTOP_REQUESTED))
        }));

        send(
            &mut handle,
            ControlCommand::ClearEmergencyStop { through: None },
        );
        assert!(eventually(|| {
            fault = last_fault(&mut handle, fault);
            fault == RobotFaultState::None
        }));
        // Several control and safety cycles: long enough for a stale full
        // stop to latch the E-Stop again if anything allowed it.
        cycles_pass(&safety.heartbeat, 10);
        cycles_pass(&handle.heartbeat, 10);

        assert!(!safety.inputs().is_estop_requested());
        assert_eq!(safety.health_snapshot().grade, None);
        assert_eq!(
            last_fault(&mut handle, fault),
            RobotFaultState::None,
            "the clear must hold, not be latched again by a pre-clear safety cycle"
        );

        shutdown.trigger();
        handle.join().unwrap();
        safety.join().unwrap();
    }

    fn estimate(quality: PoseQuality) -> LocalizationEstimate {
        LocalizationEstimate {
            pose: Pose::ORIGIN,
            quality,
            accuracy: None,
            timestamp_ms: 0,
        }
    }

    #[test]
    fn only_a_degraded_pose_narrows_the_envelope_and_raises_the_alarm() {
        let mut watch = PoseWatch::new(50);
        let verdict = watch.verdict(
            Some(&estimate(PoseQuality::Degraded)),
            MotionEnvelope::UNRESTRICTED,
        );
        assert!(verdict.degraded);
        assert!(!verdict.lost);
        assert!((verdict.envelope.velocity_factor - 0.4).abs() < 1e-9);

        // A narrower envelope from the safety thread stays narrower.
        let verdict = watch.verdict(
            Some(&estimate(PoseQuality::Degraded)),
            MotionEnvelope::FULL_STOP,
        );
        assert_eq!(verdict.envelope, MotionEnvelope::FULL_STOP);

        for estimate in [None, Some(estimate(PoseQuality::Tracking))] {
            let verdict = watch.verdict(estimate.as_ref(), MotionEnvelope::UNRESTRICTED);
            assert_eq!(
                verdict.envelope,
                MotionEnvelope::UNRESTRICTED,
                "{estimate:?}"
            );
            assert!(!verdict.degraded && !verdict.lost, "{estimate:?}");
        }
    }

    #[test]
    fn a_lost_pose_pauses_only_after_the_first_pose_was_found() {
        let mut watch = PoseWatch::new(50);
        let lost = estimate(PoseQuality::Lost);
        // The search for the first pose is start-up, however long it takes.
        for _ in 0..3 {
            assert!(
                !watch
                    .verdict(Some(&lost), MotionEnvelope::UNRESTRICTED)
                    .lost
            );
        }
        watch.verdict(
            Some(&estimate(PoseQuality::Tracking)),
            MotionEnvelope::UNRESTRICTED,
        );
        let verdict = watch.verdict(Some(&lost), MotionEnvelope::UNRESTRICTED);
        assert!(verdict.lost);
        assert_eq!(
            verdict.envelope,
            MotionEnvelope::UNRESTRICTED,
            "the pause is the alarm's"
        );
        assert!(
            !watch
                .verdict(
                    Some(&estimate(PoseQuality::Tracking)),
                    MotionEnvelope::UNRESTRICTED
                )
                .lost
        );
    }

    /// Quality codes the switched localization reports.
    const TRACKING: u8 = 0;
    const DEGRADED: u8 = 1;
    const LOST: u8 = 2;
    /// The cycle fails and leaves the estimate as it was.
    const FAILING: u8 = 3;
    /// The cycle does not return while this stands.
    const HANGING: u8 = 4;
    /// The robot is found at [`CARRIED_TO`], where its wheels did not drive it.
    const CARRIED: u8 = 5;
    /// The robot is at [`CARRIED_TO`], and is found only by looking around there.
    const HIDDEN: u8 = 6;
    /// Something carries the robot at 1 m/s, across its path or along it, and the
    /// localization follows it all the way.
    const LIFTED_ACROSS: u8 = 7;
    const LIFTED_ALONG: u8 = 8;
    /// The localization finds the robot at [`CARRIED_TO`] once and then fails.
    const CARRIED_ONCE: u8 = 9;
    const CARRIED_TO: Pose = Pose {
        x: 50.0,
        y: 5.0,
        theta: 0.0,
    };

    /// Reports the quality the shared code names.
    struct SwitchedLocalization {
        quality: std::sync::Arc<std::sync::atomic::AtomicU8>,
        estimate: LocalizationEstimate,
        /// Where it was last told to look.
        looks_around: Option<Pose>,
        /// Where the robot has been carried to so far.
        lifted: Option<Pose>,
        /// It has found the robot as [`CARRIED_ONCE`] says.
        said: bool,
    }

    impl LocalizationPort for SwitchedLocalization {
        #[allow(clippy::unnecessary_literal_bound)]
        fn name(&self) -> &str {
            "SwitchedLocalization"
        }
        fn interval_ms(&self) -> u64 {
            10
        }
        fn update(
            &mut self,
            input: &LocalizationInput,
        ) -> Result<(), probe_localization::LocalizationError> {
            while self.quality.load(std::sync::atomic::Ordering::Relaxed) == HANGING {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            let read = self.quality.load(std::sync::atomic::Ordering::Relaxed);
            let quality = match read {
                FAILING => {
                    return Err(probe_localization::LocalizationError::MissingInput {
                        what: "switched off",
                    });
                }
                CARRIED_ONCE if std::mem::replace(&mut self.said, true) => {
                    return Err(probe_localization::LocalizationError::MissingInput {
                        what: "said once",
                    });
                }
                DEGRADED => PoseQuality::Degraded,
                LOST => PoseQuality::Lost,
                HIDDEN
                    if self
                        .looks_around
                        .is_none_or(|p| p.distance_to(&CARRIED_TO) > 2.0) =>
                {
                    PoseQuality::Lost
                }
                _ => PoseQuality::Tracking,
            };
            let step = |by: (f64, f64)| {
                let at = self.lifted.unwrap_or(input.odometry_pose);
                Some(Pose::new(at.x + by.0, at.y + by.1, at.theta))
            };
            self.lifted = match read {
                LIFTED_ACROSS => step((0.0, 0.01)),
                LIFTED_ALONG => step((0.01, 0.0)),
                _ => None,
            };
            self.estimate = LocalizationEstimate {
                pose: match read {
                    CARRIED | HIDDEN | CARRIED_ONCE => CARRIED_TO,
                    _ => self.lifted.unwrap_or(input.odometry_pose),
                },
                timestamp_ms: input.timestamp_ms,
                ..estimate(quality)
            };
            Ok(())
        }
        fn output(&self) -> LocalizationEstimate {
            self.estimate
        }
        fn reset(&mut self, pose: Pose) {
            self.looks_around = Some(pose);
        }
    }

    /// A robot driving toward a far waypoint under the pose quality `quality` names;
    /// the test may change it while the robot drives.
    fn start_driving(
        quality: &std::sync::Arc<std::sync::atomic::AtomicU8>,
    ) -> (ControlThreadHandle, ShutdownSignal) {
        start_driving_by(quality, |_| {})
    }

    /// As [`start_driving`], with the loop configured by `tune`.
    fn start_driving_by(
        quality: &std::sync::Arc<std::sync::atomic::AtomicU8>,
        tune: impl FnOnce(&mut ControlThreadConfig),
    ) -> (ControlThreadHandle, ShutdownSignal) {
        let mut config = test_config();
        // The first estimate of all is taken at its word, so it is to be in before the robot
        // is seen to be anywhere else.
        config.initial_pose = InitialPose::Wait {
            timeout: Some(std::time::Duration::from_mins(1)),
        };
        tune(&mut config);
        let shutdown = ShutdownSignal::new();
        let (safety_inputs, safety_feeds) = crate::safety_thread::SafetyInputs::new(1.0);
        // No safety loop runs here to make the start-up check's verdict.
        safety_inputs.record_boot(crate::safety_thread::BootVerdict::Passed, 0);
        let (_publisher, health) = crate::thread::health_channel();
        let mut handle = spawn(
            config,
            std::sync::Arc::new(safety_inputs),
            safety_feeds,
            health,
            shutdown.clone(),
            Box::new(SwitchedLocalization {
                quality: quality.clone(),
                estimate: estimate(PoseQuality::Tracking),
                looks_around: None,
                lifted: None,
                said: false,
            }),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
            crate::imu_feed::imu_channel().1,
        );
        send(&mut handle, ControlCommand::Initialize);
        assert!(eventually(|| {
            latest_duty(&mut handle).run == probe_robot::RobotRunState::Idle
        }));
        send(
            &mut handle,
            ControlCommand::StartNavigation {
                task_id: uuid::Uuid::new_v4(),
                waypoints: vec![Waypoint::new(100.0, 0.0)],
                released: None,
            },
        );
        (handle, shutdown)
    }

    /// The highest commanded speed seen within `ms` of the loop's own time, counted in
    /// its ticks, stopping early once `enough` holds.
    ///
    /// A host that runs the loop late stalls it and the loop does not make the lost
    /// time up, so a wall-clock window would hold less of the robot's driving there.
    /// A loop that stops ticking is given up on after a minute.
    fn peak_speed(handle: &mut ControlThreadHandle, ms: u64, enough: impl Fn(f64) -> bool) -> f64 {
        let ticks = std::sync::Arc::clone(handle.heartbeat.ticks());
        let started = std::time::Instant::now();
        let from = ticks.summary().ticks;
        let period_ms = (ticks.summary().interval_us / 1_000).max(1);
        let budget = ms / period_ms;
        let mut peak = 0.0_f64;
        while ticks.summary().ticks.saturating_sub(from) < budget
            && started.elapsed() < std::time::Duration::from_mins(1)
            && !enough(peak)
        {
            if let Some(m) = link(handle).motion.latest() {
                peak = peak.max(m.speed.abs());
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        peak
    }

    fn degraded_alarm(handle: &mut ControlThreadHandle) -> bool {
        link(handle)
            .alarms
            .latest()
            .is_some_and(|a| a.contains(probe_robot::alarm::codes::LOCALIZATION_DEGRADED))
    }

    /// The control loop ramps by the time that really passed, so a starved runner
    /// slows both robots alike: the degraded peak is taken first, and the tracking
    /// robot only has to pass it clearly within a generous deadline.
    #[test]
    fn a_degraded_pose_slows_the_control_loop_and_raises_its_alarm() {
        let quality = |code| std::sync::Arc::new(std::sync::atomic::AtomicU8::new(code));
        let (mut degraded, shutdown) = start_driving(&quality(DEGRADED));
        let degraded_peak = peak_speed(&mut degraded, 2_000, |_| false);
        assert!(degraded_alarm(&mut degraded));
        assert!(degraded_peak > 0.0, "a degraded robot still moves");
        shutdown.trigger();
        degraded.join().unwrap();

        let (mut tracking, shutdown) = start_driving(&quality(TRACKING));
        let tracking_peak = peak_speed(&mut tracking, 5_000, |peak| peak > degraded_peak * 1.5);
        assert!(!degraded_alarm(&mut tracking));
        assert!(
            tracking_peak > degraded_peak * 1.5,
            "degraded {degraded_peak} must be held well below tracking {tracking_peak}"
        );
        shutdown.trigger();
        tracking.join().unwrap();
    }

    fn perceived(nearest_obstacle: f64, path_blocked: bool) -> PerceptionOutput {
        PerceptionOutput {
            nearest_obstacle,
            obstacle_bearing: 0.0,
            path_blocked,
            timestamp_ms: 0,
        }
    }

    #[test]
    fn a_target_is_a_blocked_path_or_any_distance_short_of_infinity() {
        assert!(!sees_target(None), "no output yet");
        assert!(!sees_target(Some(&perceived(f64::INFINITY, false))));
        assert!(sees_target(Some(&perceived(f64::INFINITY, true))));
        assert!(sees_target(Some(&perceived(3.5, false))));
        assert!(
            sees_target(Some(&perceived(f64::NAN, false))),
            "no distance"
        );
        assert!(sees_target(Some(&perceived(f64::NEG_INFINITY, false))));
    }

    /// Sees a target 2 m ahead while `seen` holds, and nothing otherwise.
    struct SwitchedPerception {
        seen: std::sync::Arc<std::sync::atomic::AtomicBool>,
        out: PerceptionOutput,
    }

    impl PerceptionPort for SwitchedPerception {
        #[allow(clippy::unnecessary_literal_bound)]
        fn name(&self) -> &str {
            "SwitchedPerception"
        }
        fn interval_ms(&self) -> u64 {
            10
        }
        fn update(
            &mut self,
            input: &PerceptionInput,
        ) -> Result<(), probe_perception::PerceptionError> {
            let seen = self.seen.load(std::sync::atomic::Ordering::Relaxed);
            self.out = PerceptionOutput {
                timestamp_ms: input.timestamp_ms,
                ..perceived(if seen { 2.0 } else { f64::INFINITY }, false)
            };
            Ok(())
        }
        fn output(&self) -> PerceptionOutput {
            self.out
        }
    }

    /// A target slows the robot to Caution and warns on its indicators while it drives
    /// on; the alarm clears once perception reports nothing in sight.
    #[test]
    fn a_perception_target_raises_caution_until_nothing_is_in_sight() {
        use probe_device::IndicatorMode;
        use probe_robot::alarm::codes::PERCEPTION_TARGET_DETECTED;

        let seen = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let shutdown = ShutdownSignal::new();
        let (safety_inputs, safety_feeds) = crate::safety_thread::SafetyInputs::new(1.0);
        // No safety loop runs here to make the start-up check's verdict.
        safety_inputs.record_boot(crate::safety_thread::BootVerdict::Passed, 0);
        let safety_inputs = std::sync::Arc::new(safety_inputs);
        let mut robot = spawn(
            test_config(),
            safety_inputs.clone(),
            safety_feeds,
            crate::thread::health_channel().1,
            shutdown.clone(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(SwitchedPerception {
                seen: seen.clone(),
                out: perceived(f64::INFINITY, false),
            }),
            crate::imu_feed::imu_channel().1,
        );
        send(&mut robot, ControlCommand::Initialize);
        send(
            &mut robot,
            ControlCommand::StartNavigation {
                task_id: uuid::Uuid::new_v4(),
                waypoints: vec![Waypoint::new(100.0, 0.0)],
                released: None,
            },
        );
        let raised = |robot: &mut ControlThreadHandle| {
            link(robot)
                .alarms
                .latest()
                .is_some_and(|a| a.contains(PERCEPTION_TARGET_DETECTED))
        };

        assert!(eventually(|| raised(&mut robot)));
        assert_eq!(safety_inputs.indicator_mode(), IndicatorMode::Warning);
        assert!(
            peak_speed(&mut robot, 2_000, |peak| peak > 0.0) > 0.0,
            "a Caution drives on"
        );

        seen.store(false, std::sync::atomic::Ordering::Relaxed);
        assert!(eventually(|| !raised(&mut robot)));
        assert!(eventually(|| {
            safety_inputs.indicator_mode() == IndicatorMode::Active
        }));
        shutdown.trigger();
        robot.join().unwrap();
    }

    /// Ticks `watch` by `ms` in 20 ms steps and returns the alarms the last one left.
    fn watch_for(watch: &mut PerceptionWatch, ms: u64) -> ActiveAlarms {
        let mut alarms = ActiveAlarms::NONE;
        for _ in 0..ms / 20 {
            watch.raise_into(&mut alarms, 20);
        }
        alarms
    }

    #[test]
    fn perception_goes_unresponsive_without_a_completed_cycle_and_back_with_one() {
        use probe_robot::alarm::codes::{PERCEPTION_TARGET_DETECTED, PERCEPTION_UNRESPONSIVE};

        let (mut tx, rx) = watch_channel::<PerceptionSample>();
        // 100 ms intervals: five of them fall under the one-second floor.
        let mut watch = PerceptionWatch::new(rx, 100);
        assert!(
            watch_for(&mut watch, 1_100).contains(PERCEPTION_UNRESPONSIVE),
            "a perception that never published"
        );

        let sample = |completed| PerceptionSample {
            output: perceived(2.0, false),
            completed,
        };
        tx.send_latest(sample(1));
        let alarms = watch_for(&mut watch, 20);
        assert!(!alarms.contains(PERCEPTION_UNRESPONSIVE));
        assert!(alarms.contains(PERCEPTION_TARGET_DETECTED));

        assert!(!watch_for(&mut watch, 960).contains(PERCEPTION_UNRESPONSIVE));
        let alarms = watch_for(&mut watch, 60);
        assert!(alarms.contains(PERCEPTION_UNRESPONSIVE), "past the floor");
        assert!(
            alarms.contains(PERCEPTION_TARGET_DETECTED),
            "the target it last saw stands"
        );

        tx.send_latest(sample(2));
        assert!(!watch_for(&mut watch, 20).contains(PERCEPTION_UNRESPONSIVE));
    }

    #[test]
    fn a_slow_perception_is_given_five_of_its_intervals() {
        use probe_robot::alarm::codes::PERCEPTION_UNRESPONSIVE;

        let (_tx, rx) = watch_channel::<PerceptionSample>();
        let mut watch = PerceptionWatch::new(rx, 400);
        assert!(!watch_for(&mut watch, 2_000).contains(PERCEPTION_UNRESPONSIVE));
        assert!(watch_for(&mut watch, 40).contains(PERCEPTION_UNRESPONSIVE));
    }

    /// Fails every cycle.
    struct FailingPerception;

    impl PerceptionPort for FailingPerception {
        #[allow(clippy::unnecessary_literal_bound)]
        fn name(&self) -> &str {
            "FailingPerception"
        }
        fn interval_ms(&self) -> u64 {
            10
        }
        fn update(&mut self, _: &PerceptionInput) -> Result<(), probe_perception::PerceptionError> {
            Err(probe_perception::PerceptionError::MissingInput { what: "scan" })
        }
        fn output(&self) -> PerceptionOutput {
            perceived(f64::INFINITY, false)
        }
    }

    #[test]
    fn a_perception_that_keeps_failing_raises_its_alarm_and_the_robot_drives_on() {
        let shutdown = ShutdownSignal::new();
        let (safety_inputs, safety_feeds) = crate::safety_thread::SafetyInputs::new(1.0);
        // No safety loop runs here to make the start-up check's verdict.
        safety_inputs.record_boot(crate::safety_thread::BootVerdict::Passed, 0);
        let mut robot = spawn(
            test_config(),
            std::sync::Arc::new(safety_inputs),
            safety_feeds,
            crate::thread::health_channel().1,
            shutdown.clone(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(FailingPerception),
            crate::imu_feed::imu_channel().1,
        );
        send(&mut robot, ControlCommand::Initialize);
        send(
            &mut robot,
            ControlCommand::StartNavigation {
                task_id: uuid::Uuid::new_v4(),
                waypoints: vec![Waypoint::new(100.0, 0.0)],
                released: None,
            },
        );
        assert!(eventually(|| {
            link(&mut robot)
                .alarms
                .latest()
                .is_some_and(|a| a.contains(probe_robot::alarm::codes::PERCEPTION_UNRESPONSIVE))
        }));
        assert!(
            peak_speed(&mut robot, 2_000, |peak| peak > 0.0) > 0.0,
            "a Warning drives on"
        );
        shutdown.trigger();
        robot.join().unwrap();
    }

    /// Start-up lasts until the first pose: past the timeout the alarm is raised and the
    /// robot keeps waiting, and finding the pose lets it out and clears the alarm.
    #[test]
    fn start_up_waits_for_the_devices_as_well_as_the_pose() {
        let shutdown = ShutdownSignal::new();
        let (safety_inputs, safety_feeds) = crate::safety_thread::SafetyInputs::new(1.0);
        let safety_inputs = std::sync::Arc::new(safety_inputs);
        let mut robot = spawn(
            test_config(),
            safety_inputs.clone(),
            safety_feeds,
            crate::thread::health_channel().1,
            shutdown.clone(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
            crate::imu_feed::imu_channel().1,
        );
        send(&mut robot, ControlCommand::Initialize);
        cycles_pass(&robot.heartbeat, 5);
        assert_eq!(
            latest_duty(&mut robot).run,
            probe_robot::RobotRunState::Initializing,
            "the devices have not all answered"
        );

        safety_inputs.record_boot(crate::safety_thread::BootVerdict::Passed, 0);
        assert!(eventually(|| {
            latest_duty(&mut robot).run == probe_robot::RobotRunState::Idle
        }));
        shutdown.trigger();
        robot.join().unwrap();
    }

    #[test]
    fn a_failed_start_up_check_ends_start_up_without_waiting_for_the_pose() {
        let quality = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(LOST));
        let shutdown = ShutdownSignal::new();
        let (safety_inputs, safety_feeds) = crate::safety_thread::SafetyInputs::new(1.0);
        safety_inputs.record_boot(crate::safety_thread::BootVerdict::Failed, 0);
        let mut robot = spawn(
            ControlThreadConfig {
                initial_pose: InitialPose::Wait {
                    timeout: Some(std::time::Duration::from_mins(1)),
                },
                ..test_config()
            },
            std::sync::Arc::new(safety_inputs),
            safety_feeds,
            crate::thread::health_channel().1,
            shutdown.clone(),
            Box::new(SwitchedLocalization {
                quality,
                estimate: estimate(PoseQuality::Lost),
                looks_around: None,
                lifted: None,
                said: false,
            }),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
            crate::imu_feed::imu_channel().1,
        );
        send(&mut robot, ControlCommand::Initialize);
        // Idle, so work is refused for the fault the safety loop latches and not for
        // still starting up.
        assert!(eventually(|| {
            latest_duty(&mut robot).run == probe_robot::RobotRunState::Idle
        }));
        assert!(!latest_duty(&mut robot).localized, "no pose was found");
        shutdown.trigger();
        robot.join().unwrap();
    }

    #[test]
    fn start_up_waits_for_the_first_pose_and_flags_an_overdue_search() {
        use std::sync::atomic::Ordering;

        let quality = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(LOST));
        let shutdown = ShutdownSignal::new();
        let (safety_inputs, safety_feeds) = crate::safety_thread::SafetyInputs::new(1.0);
        // No safety loop runs here to make the start-up check's verdict.
        safety_inputs.record_boot(crate::safety_thread::BootVerdict::Passed, 0);
        let (_publisher, health) = crate::thread::health_channel();
        let mut robot = spawn(
            ControlThreadConfig {
                initial_pose: InitialPose::Wait {
                    timeout: Some(std::time::Duration::from_millis(200)),
                },
                ..test_config()
            },
            std::sync::Arc::new(safety_inputs),
            safety_feeds,
            health,
            shutdown.clone(),
            Box::new(SwitchedLocalization {
                quality: quality.clone(),
                estimate: estimate(PoseQuality::Lost),
                looks_around: None,
                lifted: None,
                said: false,
            }),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
            crate::imu_feed::imu_channel().1,
        );
        let overdue = |robot: &mut ControlThreadHandle| {
            link(robot)
                .alarms
                .latest()
                .is_some_and(|a| a.contains(probe_robot::alarm::codes::LOCALIZATION_INIT_TIMEOUT))
        };
        send(&mut robot, ControlCommand::Initialize);

        assert!(
            eventually(|| overdue(&mut robot)),
            "flagged past the timeout"
        );
        let duty = latest_duty(&mut robot);
        assert_eq!(
            duty.run,
            probe_robot::RobotRunState::Initializing,
            "still starting up, not faulted"
        );
        assert!(!duty.localized, "no pose found yet");
        let check = latest_check(&mut robot);
        assert!(!check.finished);
        let pose = *check.step(CheckItem::FirstPose).unwrap();
        assert_eq!(pose.state, StepState::Running, "searching past its time");
        assert!(
            pose.elapsed_ms > pose.limit_ms && pose.limit_ms == Some(200),
            "{pose:?}"
        );

        quality.store(TRACKING, Ordering::Relaxed);
        assert!(eventually(|| {
            latest_duty(&mut robot).run == probe_robot::RobotRunState::Idle
        }));
        assert!(eventually(|| !overdue(&mut robot)));
        let duty = latest_duty(&mut robot);
        assert!(duty.localized);
        let check = latest_check(&mut robot);
        assert!(check.finished, "over with start-up");
        assert_eq!(
            check.step(CheckItem::FirstPose).map(|step| step.state),
            Some(StepState::Passed)
        );
        assert!(
            duty.battery.is_some_and(|b| b > 0.9 && b <= 1.0),
            "the simulated battery, barely drained: {:?}",
            duty.battery
        );
        assert_eq!(duty.mode, probe_robot::RobotModeState::Automatic);

        shutdown.trigger();
        robot.join().unwrap();
    }

    /// Found elsewhere than it was driven, the robot stands until it has its place again,
    /// whatever its model grades that alarm: it would drive on by a pose known to be wrong.
    #[test]
    fn a_robot_found_elsewhere_stands_however_its_model_grades_it() {
        let quality = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(TRACKING));
        let (mut robot, shutdown) = start_driving_by(&quality, |config| {
            config.robot_config.alarm_table = config
                .robot_config
                .alarm_table
                .with_grade(codes::LOCALIZATION_LOST, probe_robot::AlarmGrade::Warning);
        });
        assert!(peak_speed(&mut robot, 5_000, |peak| peak > 0.3) > 0.3);
        quality.store(CARRIED, std::sync::atomic::Ordering::Relaxed);
        assert!(eventually(|| latest_duty(&mut robot).awaits_route));
        let pose = link(&mut robot).motion.latest().expect("motion").pose;
        assert!(pose.distance_to(&CARRIED_TO) < 1e-6, "{pose:?}");
        assert!(latest_duty(&mut robot).localized);
        shutdown.trigger();
        robot.join().unwrap();
    }

    /// Told where to look before it was ever found, the robot has its first pose only
    /// once the estimates agree on one: a single one elsewhere starts nothing up.
    #[test]
    fn a_first_pose_far_from_the_place_given_is_taken_only_once_agreed_on() {
        use std::sync::atomic::Ordering;

        let quality = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(LOST));
        let shutdown = ShutdownSignal::new();
        let (safety_inputs, safety_feeds) = crate::safety_thread::SafetyInputs::new(1.0);
        safety_inputs.record_boot(crate::safety_thread::BootVerdict::Passed, 0);
        let (_publisher, health) = crate::thread::health_channel();
        let mut robot = spawn(
            ControlThreadConfig {
                initial_pose: InitialPose::Wait {
                    timeout: Some(std::time::Duration::from_mins(1)),
                },
                ..test_config()
            },
            std::sync::Arc::new(safety_inputs),
            safety_feeds,
            health,
            shutdown.clone(),
            Box::new(SwitchedLocalization {
                quality: quality.clone(),
                estimate: estimate(PoseQuality::Lost),
                looks_around: None,
                lifted: None,
                said: false,
            }),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
            crate::imu_feed::imu_channel().1,
        );
        send(&mut robot, ControlCommand::Initialize);
        let near = Pose::new(49.5, 5.0, 0.0);
        send(&mut robot, ControlCommand::SetPose(near));
        let pose = |robot: &mut ControlThreadHandle| {
            link(robot)
                .motion
                .latest()
                .map_or(Pose::ORIGIN, |motion| motion.pose)
        };
        assert!(eventually(|| pose(&mut robot).distance_to(&near) < 1e-6));
        quality.store(CARRIED_ONCE, Ordering::Relaxed);
        let _ = peak_speed(&mut robot, 1_000, |_| false);
        let duty = latest_duty(&mut robot);
        assert_eq!(duty.run, probe_robot::RobotRunState::Initializing);
        assert!(!duty.localized);
        let state = |robot: &mut ControlThreadHandle| {
            latest_check(robot)
                .step(CheckItem::FirstPose)
                .map(|step| step.state)
        };
        assert_eq!(state(&mut robot), Some(StepState::Running));

        quality.store(CARRIED, Ordering::Relaxed);
        assert!(eventually(|| {
            latest_duty(&mut robot).run == probe_robot::RobotRunState::Idle
        }));
        assert!(latest_duty(&mut robot).localized);
        assert!(pose(&mut robot).distance_to(&CARRIED_TO) < 1e-6);
        assert_eq!(state(&mut robot), Some(StepState::Passed));
        shutdown.trigger();
        robot.join().unwrap();
    }

    fn latest_duty(handle: &mut ControlThreadHandle) -> DutySample {
        link(handle)
            .duty
            .latest()
            .copied()
            .unwrap_or(DutySample::START)
    }

    fn latest_check(handle: &mut ControlThreadHandle) -> SelfCheck {
        link(handle)
            .self_check
            .latest()
            .copied()
            .expect("the loop publishes the start-up check every tick")
    }

    /// The first pose follows the safety loop's steps on a runtime that waits for one,
    /// and the check is over with start-up.
    #[test]
    fn the_start_up_check_adds_the_first_pose_and_is_over_with_start_up() {
        let mut checked = SelfCheck::new(CheckOccasion::Boot);
        checked.push(CheckStep::new(CheckItem::DevicesAnswer, StepState::Passed));

        let check = start_up_check(checked, (false, None), None, true);
        assert!(
            check.step(CheckItem::FirstPose).is_none(),
            "a runtime that does not wait for a pose"
        );
        assert!(check.finished);

        let check = start_up_check(checked, (false, None), Some(30_000), false);
        assert_eq!(
            *check.step(CheckItem::FirstPose).unwrap(),
            CheckStep::new(CheckItem::FirstPose, StepState::Running),
            "searching before Initialize asked: no time yet"
        );
        assert!(!check.finished);

        let check = start_up_check(checked, (false, Some(1_000)), Some(30_000), false);
        let pose = *check.step(CheckItem::FirstPose).unwrap();
        assert_eq!(
            (pose.elapsed_ms, pose.limit_ms),
            (Some(1_000), Some(30_000))
        );

        let check = start_up_check(checked, (true, None), Some(30_000), true);
        let items: Vec<_> = check
            .steps()
            .iter()
            .map(|step| (step.item, step.state))
            .collect();
        assert_eq!(
            items,
            [
                (CheckItem::DevicesAnswer, StepState::Passed),
                (CheckItem::FirstPose, StepState::Passed),
            ]
        );
    }

    /// A lost pose pauses the robot on its path with the alarm up; once the pose is
    /// back it waits out the resume hold and drives on with the same task.
    #[test]
    fn a_lost_pose_pauses_the_robot_until_the_pose_is_back() {
        use std::sync::atomic::Ordering;

        let quality = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(TRACKING));
        let (mut robot, shutdown) = start_driving(&quality);
        assert!(
            peak_speed(&mut robot, 5_000, |peak| peak > 0.3) > 0.3,
            "under way"
        );
        let task = latest_duty(&mut robot).task;
        assert!(task.is_some());

        quality.store(LOST, Ordering::Relaxed);
        assert!(eventually(|| {
            let duty = latest_duty(&mut robot);
            let stopped = link(&mut robot)
                .motion
                .latest()
                .is_some_and(|m| m.speed.abs() < 1e-6);
            duty.paused && stopped
        }));
        assert!(
            link(&mut robot)
                .alarms
                .latest()
                .is_some_and(|a| a.contains(probe_robot::alarm::codes::LOCALIZATION_LOST))
        );
        let duty = latest_duty(&mut robot);
        assert_eq!(duty.task, task, "the task is kept");
        assert_eq!(duty.run, probe_robot::RobotRunState::Navigating);
        assert!(!duty.localized, "a lost pose is no longer localized");

        quality.store(TRACKING, Ordering::Relaxed);
        // Inside the 3 s hold the robot stays put.
        assert!(peak_speed(&mut robot, 1_000, |_| false) < 1e-6);
        assert!(
            latest_duty(&mut robot).paused,
            "still within the resume hold"
        );
        assert!(
            peak_speed(&mut robot, 6_000, |peak| peak > 0.1) > 0.1,
            "moving again"
        );
        assert!(!latest_duty(&mut robot).paused);
        assert_eq!(latest_duty(&mut robot).task, task);

        shutdown.trigger();
        robot.join().unwrap();
    }

    /// Drives, has the localization stop completing the way `stopped` says, and
    /// checks the robot pauses on its path and drives on once cycles complete again.
    fn pauses_while_localization_does_not_complete(stopped: u8) {
        use std::sync::atomic::Ordering;

        let quality = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(TRACKING));
        let (mut robot, shutdown) = start_driving(&quality);
        assert!(
            peak_speed(&mut robot, 5_000, |peak| peak > 0.3) > 0.3,
            "under way"
        );
        let task = latest_duty(&mut robot).task;

        quality.store(stopped, Ordering::Relaxed);
        // Past the silence limit, in the loop's own time.
        peak_speed(&mut robot, 2_000, |_| false);
        let paused = latest_duty(&mut robot);
        let alarmed = link(&mut robot)
            .alarms
            .latest()
            .is_some_and(|a| a.contains(probe_robot::alarm::codes::LOCALIZATION_LOST));
        quality.store(TRACKING, Ordering::Relaxed);
        assert!(alarmed, "the estimate no one renews is lost");
        assert!(paused.paused, "paused on its path");
        assert!(!paused.localized);
        assert_eq!(paused.task, task, "the task is kept");

        assert!(
            peak_speed(&mut robot, 8_000, |peak| peak > 0.1) > 0.1,
            "drives on once cycles complete again"
        );
        assert_eq!(latest_duty(&mut robot).task, task);

        shutdown.trigger();
        robot.join().unwrap();
    }

    #[test]
    fn a_localization_that_keeps_failing_pauses_the_robot() {
        pauses_while_localization_does_not_complete(FAILING);
    }

    #[test]
    fn a_localization_that_hangs_pauses_the_robot() {
        pauses_while_localization_does_not_complete(HANGING);
    }

    /// Moved without its wheels turning, as on a forklift, the robot reports and drives
    /// from where its localization finds it.
    #[test]
    fn a_robot_carried_elsewhere_stands_where_its_localization_finds_it() {
        let quality = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(TRACKING));
        let (mut robot, shutdown) = start_driving(&quality);
        assert!(
            peak_speed(&mut robot, 5_000, |peak| peak > 0.3) > 0.3,
            "under way"
        );
        quality.store(CARRIED, std::sync::atomic::Ordering::Relaxed);
        let pose = |robot: &mut ControlThreadHandle| {
            link(robot)
                .motion
                .latest()
                .map_or(Pose::ORIGIN, |motion| motion.pose)
        };
        assert!(
            eventually(|| !latest_duty(&mut robot).localized),
            "it does not take the other place on one word"
        );
        let found = eventually(|| (pose(&mut robot).y - CARRIED_TO.y).abs() < 1.0);
        let reported = pose(&mut robot);
        let speed = peak_speed(&mut robot, 200, |_| false);
        assert!(
            found,
            "reported {reported:?}, driving at {speed:.2} m/s; found at {CARRIED_TO:?}"
        );
        assert!(eventually(|| latest_duty(&mut robot).awaits_route));
        let duty = latest_duty(&mut robot);
        assert!(duty.localized && duty.task.is_some());
        assert!(peak_speed(&mut robot, 4_000, |_| false) < 1e-9);
        shutdown.trigger();
        robot.join().unwrap();
    }

    fn latest_pose(handle: &mut ControlThreadHandle) -> Pose {
        link(handle)
            .motion
            .latest()
            .map_or(Pose::ORIGIN, |motion| motion.pose)
    }

    /// A robot its fleet holds on its path, standing, is lifted and carried off at a
    /// walk, its localization following it. It does not set off while it is carried,
    /// whatever it is told, and has its path judged from where it is put down.
    #[test]
    fn a_standing_robot_carried_slowly_has_its_path_judged_where_it_is_put_down() {
        use std::sync::atomic::Ordering::Relaxed;
        for (lifted, off_path) in [(LIFTED_ACROSS, true), (LIFTED_ALONG, false)] {
            let quality = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(TRACKING));
            let (mut robot, shutdown) = start_driving(&quality);
            send(
                &mut robot,
                ControlCommand::SetLegDeviation(Some(probe_robot::LegDeviation {
                    line_m: 0.5,
                    heading_rad: 0.785,
                })),
            );
            assert!(peak_speed(&mut robot, 5_000, |peak| peak > 0.3) > 0.3);
            send(&mut robot, ControlCommand::Hold(true));
            assert!(eventually(|| {
                let motion = link(&mut robot).motion.latest().copied();
                motion.is_some_and(|m| m.speed.abs() < 1e-9 && m.velocity.vx.abs() < 1e-9)
            }));

            let stood = latest_pose(&mut robot);
            quality.store(lifted, Relaxed);
            let far = |robot: &mut ControlThreadHandle| latest_pose(robot).distance_to(&stood);
            assert!(eventually(|| far(&mut robot) > 0.4));
            send(&mut robot, ControlCommand::Hold(false));
            assert!(eventually(|| far(&mut robot) > 1.2), "its pose follows it");
            let duty = latest_duty(&mut robot);
            assert_eq!(duty.fault, RobotFaultState::None, "carried, not astray");
            let peak = peak_speed(&mut robot, 200, |_| false);
            assert!(peak < 1e-9, "set off at {peak} m/s as it was carried");
            assert!(duty.task.is_some() && !duty.awaits_route && !duty.localized);

            quality.store(TRACKING, Relaxed);
            assert!(eventually(|| latest_duty(&mut robot).localized));
            if off_path {
                assert!(eventually(|| latest_duty(&mut robot).awaits_route));
                assert!(peak_speed(&mut robot, 4_000, |_| false) < 1e-9);
            } else {
                assert!(peak_speed(&mut robot, 8_000, |peak| peak > 0.3) > 0.3);
            }
            let duty = latest_duty(&mut robot);
            assert!(duty.task.is_some() && duty.fault == RobotFaultState::None);
            shutdown.trigger();
            robot.join().unwrap();
        }
    }

    /// One estimate is one word, however long it stands with none after it.
    #[test]
    fn one_estimate_of_another_place_is_not_agreement() {
        let quality = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(TRACKING));
        let (mut robot, shutdown) = start_driving(&quality);
        assert!(peak_speed(&mut robot, 5_000, |peak| peak > 0.3) > 0.3);
        quality.store(CARRIED_ONCE, std::sync::atomic::Ordering::Relaxed);
        assert!(eventually(|| !latest_duty(&mut robot).localized));
        assert!(peak_speed(&mut robot, 3_000, |_| false).is_finite());
        let at = latest_pose(&mut robot);
        assert!(at.y.abs() < 0.1, "taken on one word: {at:?}");
        assert!(!latest_duty(&mut robot).localized);
        shutdown.trigger();
        robot.join().unwrap();
    }

    /// A robot that knows its place drops the one a person gives. Lost, it looks around
    /// the place given: a wrong one leaves it lost, the right one has it found.
    #[test]
    fn a_lost_robot_is_found_by_looking_where_a_person_says_it_is() {
        let quality = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(TRACKING));
        let (mut robot, shutdown) = start_driving(&quality);
        assert!(peak_speed(&mut robot, 5_000, |peak| peak > 0.3) > 0.3);
        send(
            &mut robot,
            ControlCommand::SetPose(Pose::new(-9.0, -9.0, 0.0)),
        );
        let pose = |robot: &mut ControlThreadHandle| {
            link(robot)
                .motion
                .latest()
                .map_or(Pose::ORIGIN, |motion| motion.pose)
        };
        assert!(peak_speed(&mut robot, 500, |_| false) > 0.3);
        assert!(pose(&mut robot).y.abs() < 0.1, "it knows better");

        quality.store(HIDDEN, std::sync::atomic::Ordering::Relaxed);
        let stands = |robot: &mut ControlThreadHandle| {
            !latest_duty(robot).localized
                && link(robot)
                    .motion
                    .latest()
                    .is_some_and(|m| m.speed.abs() < 1e-9)
        };
        assert!(eventually(|| stands(&mut robot)));
        let wrong = Pose::new(20.0, -30.0, 0.0);
        send(&mut robot, ControlCommand::SetPose(wrong));
        assert!(eventually(|| pose(&mut robot).distance_to(&wrong) < 1e-6));
        assert!(peak_speed(&mut robot, 2_000, |_| false) < 1e-9);
        let duty = latest_duty(&mut robot);
        assert!(!duty.localized && !duty.awaits_route, "still lost");

        let near = Pose::new(49.0, 4.5, 0.3);
        send(&mut robot, ControlCommand::SetPose(near));
        assert!(eventually(|| latest_duty(&mut robot).localized));
        assert!(
            pose(&mut robot).distance_to(&CARRIED_TO) < 1e-6,
            "where it measured itself, not where it was told"
        );
        assert!(eventually(|| latest_duty(&mut robot).awaits_route));
        shutdown.trigger();
        robot.join().unwrap();
    }

    /// A navigation port held inside its cycle while `hold` stands, recording the
    /// goals and cancels it is handed.
    struct HeldNavigation {
        hold: std::sync::Arc<std::sync::atomic::AtomicBool>,
        inside: std::sync::Arc<std::sync::atomic::AtomicBool>,
        taken: std::sync::Arc<std::sync::Mutex<Vec<Option<Pose>>>>,
        inner: StubNavigation,
    }

    impl NavigationPort for HeldNavigation {
        #[allow(clippy::unnecessary_literal_bound)]
        fn name(&self) -> &str {
            "HeldNavigation"
        }
        fn interval_ms(&self) -> u64 {
            10
        }
        fn update(
            &mut self,
            input: &NavigationInput,
        ) -> Result<(), probe_navigation::NavigationError> {
            self.inside
                .store(true, std::sync::atomic::Ordering::Relaxed);
            while self.hold.load(std::sync::atomic::Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            self.inner.update(input)
        }
        fn output(&self) -> NavigationOutput {
            self.inner.output()
        }
        fn set_goal(&mut self, goal: Pose) -> Result<(), probe_navigation::NavigationError> {
            self.taken.lock().unwrap().push(Some(goal));
            Ok(())
        }
        fn cancel(&mut self) {
            self.taken.lock().unwrap().push(None);
        }
        fn has_goal(&self) -> bool {
            false
        }
    }

    /// Goals and a cancel sent while the navigation thread is inside a long cycle:
    /// the cancel, sent last, is what it ends up with.
    #[test]
    fn a_cancel_behind_many_goals_reaches_a_busy_navigation() {
        use std::sync::atomic::Ordering;

        let hold = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let inside = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let taken = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let shutdown = ShutdownSignal::new();
        let (safety_inputs, safety_feeds) = crate::safety_thread::SafetyInputs::new(1.0);
        let (_publisher, health) = crate::thread::health_channel();
        let mut robot = spawn(
            test_config(),
            std::sync::Arc::new(safety_inputs),
            safety_feeds,
            health,
            shutdown.clone(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(HeldNavigation {
                hold: hold.clone(),
                inside: inside.clone(),
                taken: taken.clone(),
                inner: StubNavigation::new(),
            }),
            Box::new(StubPerception::new()),
            crate::imu_feed::imu_channel().1,
        );
        assert!(eventually(|| inside.load(Ordering::Relaxed)));

        for x in 0..20 {
            let goal = Pose::new(f64::from(x), 0.0, 0.0);
            send(&mut robot, ControlCommand::SetGoal { goal });
        }
        send(&mut robot, ControlCommand::CancelGoal);
        // The control loop has taken them all once it has ticked past them.
        peak_speed(&mut robot, 200, |_| false);
        hold.store(false, Ordering::Relaxed);

        let reached = eventually(|| taken.lock().unwrap().last() == Some(&None));
        shutdown.trigger();
        robot.join().unwrap();
        assert!(reached, "taken: {:?}", taken.lock().unwrap());
    }

    #[test]
    fn envelope_flows_into_control_loop() {
        // Smoke test for the envelope plumbing: once a waypoint is
        // dispatched, flipping the shared envelope to FULL_STOP must
        // hold the runtime at zero velocity. The `RobotRuntime` tick
        // path is already unit-tested for envelope behaviour — this
        // test only verifies that the snapshot `SharedHealth` publishes is
        // what the control loop reads each tick (not a default captured
        // at spawn time).
        use probe_robot::MotionEnvelope;
        use probe_robot::types::Waypoint;

        let shutdown = ShutdownSignal::new();
        let (safety_inputs, safety_feeds) = crate::safety_thread::SafetyInputs::new(1.0);
        // No safety loop runs here to make the start-up check's verdict.
        safety_inputs.record_boot(crate::safety_thread::BootVerdict::Passed, 0);
        let safety_inputs = std::sync::Arc::new(safety_inputs);
        let (mut publisher, health) = crate::thread::health_channel();

        let mut handle = spawn(
            test_config(),
            safety_inputs,
            safety_feeds,
            health.clone(),
            shutdown.clone(),
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
            crate::imu_feed::imu_channel().1,
        );

        send(&mut handle, ControlCommand::Initialize);
        // Clamp motion before navigation starts so the very first
        // Navigating tick already observes FULL_STOP — avoids racing
        // the first ramp step.
        publisher.publish(crate::thread::RuntimeHealthSnapshot {
            envelope: MotionEnvelope::FULL_STOP,
            ..crate::thread::RuntimeHealthSnapshot::PERMISSIVE
        });
        send(
            &mut handle,
            ControlCommand::StartNavigation {
                task_id: uuid::Uuid::new_v4(),
                waypoints: vec![Waypoint::new(10.0, 0.0)],
                released: None,
            },
        );

        assert!(
            eventually(|| latest_duty(&mut handle).task.is_some()),
            "it has the path to drive"
        );
        let peak = peak_speed(&mut handle, 200, |_| false);
        assert!(link(&mut handle).motion.latest().is_some());
        assert!(
            peak < 1e-6,
            "FULL_STOP envelope must hold control-loop velocity at 0, got {peak}",
        );

        shutdown.trigger();
        handle.join().unwrap();
    }
}
