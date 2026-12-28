//! `ManagedSoftwareService`: the robot's side of the agent's lower axis (ADR-048).
//!
//! The agent asks before it stops, restarts or updates this process, and any of the
//! three takes the robot's control loop away from its motors. So the robot refuses
//! while it is stopped by an E-Stop or a fault a person has to see, while it moves,
//! while it holds a task, and while an attachment holds a load. The fleet's own check
//! counts only the moment it prepared the robot; this is the last word right before
//! the install.
//!
//! Plaintext on loopback, like the fleet's: only the agent on this host calls it, and
//! the loopback bind is the control.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use probe_proto::managedsw as pb;
use probe_proto::managedsw::managed_software_service_server::ManagedSoftwareService;
use probe_robot::alarm::codes::{ESTOP_REQUESTED, INTERLOCK_ESTOP_INPUT, STOP_LATCHED};
use probe_robot::types::AlarmGrade;
use probe_robot::{ActiveAlarms, AlarmCode, RobotFaultState, RobotRunState};
use probe_robot_server::host_memory::{HostMemory, HostReading};
use probe_runtime::control_thread::{DutySample, MotionSample};
use probe_runtime::thread::Liveness;
use probe_runtime::{Judged, RuntimeMode, SharedRuntimeMode};
use tokio::sync::watch;
use tonic::{Request, Response, Status};

/// Package name the agent asks by, unless `ROBOT_PACKAGE_NAME` names another.
pub const DEFAULT_PACKAGE_NAME: &str = "probe-robot";

/// Lower-axis address when `ROBOT_PEER_ADDR` is unset (ADR-057 range).
pub const DEFAULT_PEER_ADDR: &str = "127.0.0.1:21101";

/// Below this commanded speed (m/s) the robot counts as standing.
const STANDING_SPEED: f64 = 1e-3;

/// Suggested wait before asking again while the robot moves or works.
const BUSY_RETRY_SECS: u32 = 10;

/// Suggested wait while an attachment holds a load: unloading takes a stop and an action.
const LOADED_RETRY_SECS: u32 = 30;

/// Refusal codes and the values each carries, for the console's wording.
pub mod refusal {
    /// Stopped by an E-Stop; value `alarm`.
    pub const ESTOP: &str = "robot_estop";
    /// A fault a person has to see; value `alarm` (empty when only the fault axis says so).
    pub const FAULT: &str = "robot_fault";
    /// Moving; value `speed` in m/s.
    pub const MOVING: &str = "robot_moving";
    /// Holding a task or running an attachment action; value `task` (empty for an action).
    pub const BUSY: &str = "robot_busy";
    /// An attachment holds a load or a position; value `attachment`.
    pub const LOADED: &str = "robot_loaded";
}

/// A request to run the shutdown sequence. The first one wins; its grace is how long
/// the asker waits before it kills (`None` = an OS signal, no one waiting).
#[derive(Clone)]
pub struct ShutdownRequest {
    tx: Arc<watch::Sender<Option<Asked>>>,
}

/// One ask for the shutdown sequence.
#[derive(Clone, Copy)]
struct Asked {
    grace: Option<Duration>,
}

impl Default for ShutdownRequest {
    fn default() -> Self {
        Self {
            tx: Arc::new(watch::channel(None).0),
        }
    }
}

impl ShutdownRequest {
    /// Ask for the sequence. False when it was already asked for.
    #[must_use]
    pub fn request(&self, grace: Option<Duration>) -> bool {
        self.tx.send_if_modified(|asked| {
            if asked.is_some() {
                return false;
            }
            *asked = Some(Asked { grace });
            true
        })
    }

    /// Whether the sequence was asked for.
    #[must_use]
    pub fn is_requested(&self) -> bool {
        self.tx.borrow().is_some()
    }

    /// Wait for the first ask; returns its grace.
    pub async fn requested(&self) -> Option<Duration> {
        let mut asked = self.tx.subscribe();
        loop {
            if let Some(Asked { grace }) = *asked.borrow_and_update() {
                return grace;
            }
            // The sender lives in `self`, so the channel cannot close under us.
            let _ = asked.changed().await;
        }
    }
}

/// Everything the safety answer reads, taken at one moment.
#[derive(Debug, Clone, PartialEq)]
pub struct RobotSnapshot {
    pub duty: DutySample,
    /// Commanded speed, m/s.
    pub speed: f64,
    /// Set when an E-Stop holds: the alarm that names it.
    pub estop: Option<&'static str>,
    /// Set when the worst raised alarm is `Critical`: the alarm that names it.
    pub critical: Option<&'static str>,
    /// Each attachment's id and mode.
    pub attachments: Vec<(String, RuntimeMode)>,
    /// The runtime's threads still run. False once they stopped, on a stop asked for
    /// or on their own; the values above are then the last ones they published.
    pub running: bool,
    /// The work the fleet link holds: the task's id, empty for a handshake or a
    /// door pass still winding down after its task ended; `None` when it holds none
    /// or the robot has no link. The runtime stands idle through much of a task,
    /// waiting at the end of a release, charging, or at a door or a port for its
    /// signals, so its duty alone does not say the robot works.
    pub link_work: Option<String>,
}

/// Where the surface reads the robot from: the live process, or a fixed snapshot in tests.
pub trait SafetySource: Send + Sync + 'static {
    fn snapshot(&self) -> RobotSnapshot;
}

/// The running robot, read through the latest values the control loop and the
/// attachment runtimes publish. Nothing here touches the real-time path.
pub struct LiveRobot {
    duty: watch::Receiver<DutySample>,
    motion: watch::Receiver<MotionSample>,
    alarms: watch::Receiver<ActiveAlarms>,
    judged: Judged,
    attachments: Vec<(String, SharedRuntimeMode)>,
    liveness: Liveness,
    link_work: Option<watch::Receiver<Option<String>>>,
}

impl LiveRobot {
    /// Reads the work the robot's fleet link holds from `work`, which the link
    /// publishes as it reports. See [`RobotSnapshot::link_work`].
    #[must_use]
    pub fn with_link_work(mut self, work: watch::Receiver<Option<String>>) -> Self {
        self.link_work = Some(work);
        self
    }

    #[must_use]
    pub fn new(
        duty: watch::Receiver<DutySample>,
        motion: watch::Receiver<MotionSample>,
        alarms: watch::Receiver<ActiveAlarms>,
        judged: Judged,
        attachments: Vec<(String, SharedRuntimeMode)>,
        liveness: Liveness,
    ) -> Self {
        Self {
            duty,
            motion,
            alarms,
            judged,
            attachments,
            liveness,
            link_work: None,
        }
    }
}

impl SafetySource for LiveRobot {
    fn snapshot(&self) -> RobotSnapshot {
        let alarms = *self.alarms.borrow();
        let estop = [ESTOP_REQUESTED, INTERLOCK_ESTOP_INPUT, STOP_LATCHED]
            .into_iter()
            .find(|code| alarms.contains(*code))
            .map(AlarmCode::name);
        let table = self.judged.now().alarm_table;
        let critical = (table.worst(&alarms) == Some(AlarmGrade::Critical))
            .then(|| table.representative(&alarms).map(AlarmCode::name))
            .flatten();
        RobotSnapshot {
            duty: *self.duty.borrow(),
            speed: self.motion.borrow().speed,
            estop,
            critical,
            attachments: self
                .attachments
                .iter()
                .map(|(id, mode)| (id.clone(), mode.get()))
                .collect(),
            running: self.liveness.is_running(),
            link_work: self
                .link_work
                .as_ref()
                .and_then(|work| work.borrow().clone()),
        }
    }
}

/// Why the robot may not be taken down now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub code: &'static str,
    pub params: HashMap<String, String>,
    /// For an operator who reads it as written.
    pub reason: String,
    pub retry_after_secs: u32,
}

impl Refusal {
    fn new(code: &'static str, param: (&str, String), reason: String, retry: u32) -> Self {
        Self {
            code,
            params: HashMap::from([(param.0.to_owned(), param.1)]),
            reason,
            retry_after_secs: retry,
        }
    }
}

/// The first reason the robot may not be taken down, in the order a person has to act
/// on them: an E-Stop or a fault first, then motion, work and load. `None` = safe.
///
/// A stop, a restart and an update are judged alike: each ends the control loop.
/// Stopped states retry at 0 because only a person clears them.
#[must_use]
pub fn judge(robot: &RobotSnapshot) -> Option<Refusal> {
    if robot.estop.is_some() || robot.duty.fault == RobotFaultState::EmergencyStop {
        let alarm = robot.estop.unwrap_or_default();
        return Some(Refusal::new(
            refusal::ESTOP,
            ("alarm", alarm.to_owned()),
            format!("the robot is emergency-stopped ({alarm}) — clear it on site first"),
            0,
        ));
    }
    if robot.critical.is_some() || robot.duty.fault == RobotFaultState::Fault {
        let alarm = robot.critical.unwrap_or_default();
        return Some(Refusal::new(
            refusal::FAULT,
            ("alarm", alarm.to_owned()),
            format!("the robot has a fault to inspect ({alarm})"),
            0,
        ));
    }
    let driving = matches!(
        robot.duty.run,
        RobotRunState::Navigating | RobotRunState::Avoiding
    );
    if driving || robot.speed.abs() > STANDING_SPEED {
        return Some(Refusal::new(
            refusal::MOVING,
            ("speed", format!("{:.2}", robot.speed.abs())),
            format!("the robot is moving at {:.2} m/s", robot.speed.abs()),
            BUSY_RETRY_SECS,
        ));
    }
    if let Some(task) = robot.duty.task {
        return Some(Refusal::new(
            refusal::BUSY,
            ("task", task.to_string()),
            format!("the robot is working on task {task}"),
            BUSY_RETRY_SECS,
        ));
    }
    if robot.duty.run == RobotRunState::Working {
        return Some(Refusal::new(
            refusal::BUSY,
            ("task", String::new()),
            "the robot is carrying out a work step".to_owned(),
            BUSY_RETRY_SECS,
        ));
    }
    if let Some(task) = &robot.link_work {
        let reason = if task.is_empty() {
            "the robot is winding down a handshake or a door pass".to_owned()
        } else {
            format!("the robot's fleet link holds task {task}")
        };
        return Some(Refusal::new(
            refusal::BUSY,
            ("task", task.clone()),
            reason,
            BUSY_RETRY_SECS,
        ));
    }
    if let Some((id, _)) = robot
        .attachments
        .iter()
        .find(|(_, mode)| *mode == RuntimeMode::Active)
    {
        return Some(Refusal::new(
            refusal::BUSY,
            ("task", String::new()),
            format!("attachment {id} is running an action"),
            BUSY_RETRY_SECS,
        ));
    }
    if let Some((id, _)) = robot
        .attachments
        .iter()
        .find(|(_, mode)| *mode == RuntimeMode::Holding)
    {
        return Some(Refusal::new(
            refusal::LOADED,
            ("attachment", id.clone()),
            format!("attachment {id} holds a load — release it first"),
            LOADED_RETRY_SECS,
        ));
    }
    None
}

/// What the agent read of the host's memory, in percent. Memory in use is not known
/// from a host that reported no total.
fn host_reading(health: &pb::HostHealth) -> HostReading {
    #[allow(
        clippy::cast_precision_loss,
        reason = "byte counts below 2^53 convert exactly"
    )]
    let memory_used = (health.memory_total_bytes > 0)
        .then(|| health.memory_used_bytes as f64 / health.memory_total_bytes as f64 * 100.0);
    HostReading {
        memory_used,
        swap_used: health.swap_in_use_percent,
        memory_pressure: health.memory_pressure_percent,
    }
}

/// This process's lower-axis surface.
pub struct ManagedSurface<S> {
    package_name: String,
    source: S,
    shutdown: ShutdownRequest,
    host: HostMemory,
    version: String,
}

impl<S: SafetySource> ManagedSurface<S> {
    #[must_use]
    pub fn new(
        package_name: String,
        source: S,
        shutdown: ShutdownRequest,
        host: HostMemory,
    ) -> Self {
        Self {
            package_name,
            source,
            shutdown,
            host,
            version: env!("CARGO_PKG_VERSION").to_owned(),
        }
    }

    fn other_package(&self, asked: &str) -> Option<String> {
        (!asked.is_empty() && asked != self.package_name).then(|| {
            format!(
                "this endpoint serves `{}`, not `{asked}`",
                self.package_name
            )
        })
    }
}

#[tonic::async_trait]
impl<S: SafetySource> ManagedSoftwareService for ManagedSurface<S> {
    async fn query_safety(
        &self,
        request: Request<pb::SafetyQuery>,
    ) -> Result<Response<pb::SafetyVerdict>, Status> {
        let query = request.into_inner();
        if let Some(reason) = self.other_package(&query.package_name) {
            return Ok(Response::new(pb::SafetyVerdict {
                request_id: query.request_id,
                safe: false,
                reason,
                ..Default::default()
            }));
        }
        let verdict = judge(&self.source.snapshot());
        tracing::info!(
            intent = query.intent,
            refused = verdict.as_ref().map(|r| r.code),
            "robot: safety asked"
        );
        Ok(Response::new(match verdict {
            None => pb::SafetyVerdict {
                request_id: query.request_id,
                safe: true,
                ..Default::default()
            },
            Some(refusal) => pb::SafetyVerdict {
                request_id: query.request_id,
                safe: false,
                reason: refusal.reason,
                retry_after_secs: refusal.retry_after_secs,
                reason_code: refusal.code.to_owned(),
                reason_params: refusal.params,
            },
        }))
    }

    async fn push_host_health(
        &self,
        request: Request<pb::HostHealth>,
    ) -> Result<Response<pb::HostHealthAck>, Status> {
        let health = request.into_inner();
        self.host
            .report(host_reading(&health), std::time::Instant::now());
        Ok(Response::new(pb::HostHealthAck {
            request_id: health.request_id,
            accepted: true,
            preferred_interval_secs: 0,
        }))
    }

    /// Ready once the runtime has left start-up, until a stop is asked for or the
    /// runtime stops on its own. `detail` names the run state, or why it is not ready:
    /// a runtime that stopped on its own still answers here until the process exits,
    /// and must not look like a running robot meanwhile.
    async fn alive(
        &self,
        request: Request<pb::AliveQuery>,
    ) -> Result<Response<pb::AliveReply>, Status> {
        let robot = self.source.snapshot();
        let stopping = self.shutdown.is_requested();
        Ok(Response::new(pb::AliveReply {
            request_id: request.into_inner().request_id,
            ready: robot.duty.run != RobotRunState::Initializing && !stopping && robot.running,
            version: self.version.clone(),
            detail: if stopping {
                "stopping".to_owned()
            } else if !robot.running {
                "runtime stopped".to_owned()
            } else {
                robot.duty.run.to_string()
            },
        }))
    }

    /// Implemented so the stop runs the robot's own sequence: attachments to a safe
    /// rest, then the threads. A kill would skip both.
    async fn request_stop(
        &self,
        request: Request<pb::StopRequest>,
    ) -> Result<Response<pb::StopAck>, Status> {
        let request = request.into_inner();
        if let Some(detail) = self.other_package(&request.package_name) {
            return Ok(Response::new(pb::StopAck {
                request_id: request.request_id,
                accepted: false,
                detail,
            }));
        }
        let grace =
            (request.grace_secs > 0).then(|| Duration::from_secs(request.grace_secs.into()));
        let first = self.shutdown.request(grace);
        tracing::info!(
            grace_secs = request.grace_secs,
            first,
            "robot: asked to stop"
        );
        Ok(Response::new(pb::StopAck {
            request_id: request.request_id,
            accepted: true,
            detail: String::new(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    /// The release manifest names the package and lower-axis port the drive server
    /// answers on when the agent sets neither.
    #[test]
    fn the_release_manifest_matches_the_default_package_and_port() {
        let manifest: serde_json::Value =
            serde_json::from_str(include_str!("../probe-manifest.json")).unwrap();
        assert_eq!(manifest["package_name"], DEFAULT_PACKAGE_NAME);
        let port = DEFAULT_PEER_ADDR.rsplit(':').next().unwrap();
        assert_eq!(manifest["peer_port"].to_string(), port);
    }

    struct Fixed(RobotSnapshot);

    impl SafetySource for Fixed {
        fn snapshot(&self) -> RobotSnapshot {
            self.0.clone()
        }
    }

    fn idle() -> RobotSnapshot {
        RobotSnapshot {
            duty: DutySample {
                run: RobotRunState::Idle,
                fault: RobotFaultState::None,
                task: None,
                ..DutySample::START
            },
            speed: 0.0,
            estop: None,
            critical: None,
            attachments: vec![("lift".to_owned(), RuntimeMode::Idle)],
            running: true,
            link_work: None,
        }
    }

    fn surface(robot: RobotSnapshot) -> (ManagedSurface<Fixed>, ShutdownRequest) {
        let shutdown = ShutdownRequest::default();
        (
            ManagedSurface::new(
                "probe-robot".to_owned(),
                Fixed(robot),
                shutdown.clone(),
                HostMemory::default(),
            ),
            shutdown,
        )
    }

    fn query(package: &str) -> Request<pb::SafetyQuery> {
        Request::new(pb::SafetyQuery {
            request_id: "r".to_owned(),
            package_name: package.to_owned(),
            intent: pb::Intent::Update as i32,
            expected_downtime_secs: 0,
        })
    }

    #[test]
    fn an_idle_empty_robot_may_be_taken_down() {
        assert_eq!(judge(&idle()), None);
    }

    /// A robot whose fleet link holds a task, or still winds down a handshake or
    /// a door pass of one it left, is at work though its runtime stands idle:
    /// waiting at the end of its release, charging, or at a door or a port for
    /// its signals.
    #[test]
    fn work_the_fleet_link_holds_refuses_though_the_runtime_stands_idle() {
        let task = Uuid::new_v4().to_string();
        for held in [task.as_str(), ""] {
            let refusal = judge(&RobotSnapshot {
                link_work: Some(held.to_owned()),
                ..idle()
            })
            .expect("at work");
            assert_eq!(refusal.code, refusal::BUSY);
            assert_eq!(refusal.params.get("task").map(String::as_str), Some(held));
        }

        let (work, read) = watch::channel(Some(task.clone()));
        let robot = LiveRobot::new(
            watch::channel(idle().duty).1,
            watch::channel(MotionSample::REST).1,
            watch::channel(ActiveAlarms::NONE).1,
            Judged::fixed(probe_runtime::JudgedBy::default()),
            Vec::new(),
            Liveness::new(probe_runtime::thread::ShutdownSignal::new()),
        )
        .with_link_work(read);
        assert_eq!(robot.snapshot().link_work, Some(task));
        work.send_replace(None);
        assert_eq!(robot.snapshot().link_work, None);
    }

    #[test]
    fn each_busy_state_refuses_with_its_code() {
        let task = Uuid::new_v4();
        let cases: Vec<(&str, RobotSnapshot)> = vec![
            (
                refusal::ESTOP,
                RobotSnapshot {
                    estop: Some("STOP_LATCHED"),
                    ..idle()
                },
            ),
            (
                refusal::ESTOP,
                RobotSnapshot {
                    duty: DutySample {
                        fault: RobotFaultState::EmergencyStop,
                        ..idle().duty
                    },
                    ..idle()
                },
            ),
            (
                refusal::FAULT,
                RobotSnapshot {
                    critical: Some("CRITICAL_FAULT"),
                    ..idle()
                },
            ),
            (
                refusal::MOVING,
                RobotSnapshot {
                    duty: DutySample {
                        run: RobotRunState::Navigating,
                        ..idle().duty
                    },
                    ..idle()
                },
            ),
            (
                refusal::MOVING,
                RobotSnapshot {
                    speed: -0.2,
                    ..idle()
                },
            ),
            (
                refusal::BUSY,
                RobotSnapshot {
                    duty: DutySample {
                        task: Some(task),
                        ..idle().duty
                    },
                    ..idle()
                },
            ),
            (
                refusal::BUSY,
                RobotSnapshot {
                    attachments: vec![("lift".to_owned(), RuntimeMode::Active)],
                    ..idle()
                },
            ),
            (
                refusal::LOADED,
                RobotSnapshot {
                    attachments: vec![("lift".to_owned(), RuntimeMode::Holding)],
                    ..idle()
                },
            ),
        ];
        for (code, robot) in cases {
            let refusal = judge(&robot).unwrap_or_else(|| panic!("{robot:?} was let down"));
            assert_eq!(refusal.code, code, "{robot:?}");
            assert!(!refusal.reason.is_empty());
        }
    }

    #[test]
    fn a_person_must_act_first_so_an_estop_outranks_motion_and_load() {
        let robot = RobotSnapshot {
            estop: Some("ESTOP_REQUESTED"),
            speed: 0.5,
            attachments: vec![("lift".to_owned(), RuntimeMode::Holding)],
            ..idle()
        };
        let refusal = judge(&robot).unwrap();
        assert_eq!(refusal.code, refusal::ESTOP);
        assert_eq!(refusal.retry_after_secs, 0);
        assert_eq!(
            refusal.params.get("alarm").map(String::as_str),
            Some("ESTOP_REQUESTED")
        );
    }

    #[test]
    fn the_live_robot_names_the_estop_and_the_critical_alarm() {
        let mut alarms = ActiveAlarms::NONE;
        alarms.set(INTERLOCK_ESTOP_INPUT, true);
        alarms.set(probe_robot::alarm::codes::CRITICAL_FAULT, true);
        let mode = SharedRuntimeMode::new();
        let robot = LiveRobot::new(
            watch::channel(idle().duty).1,
            watch::channel(MotionSample::REST).1,
            watch::channel(alarms).1,
            Judged::fixed(probe_runtime::JudgedBy::default()),
            vec![("lift".to_owned(), mode)],
            Liveness::new(probe_runtime::thread::ShutdownSignal::new()),
        );
        let snapshot = robot.snapshot();
        assert_eq!(snapshot.estop, Some("INTERLOCK_ESTOP_INPUT"));
        assert_eq!(snapshot.critical, Some("CRITICAL_FAULT"));
        assert_eq!(
            snapshot.attachments,
            vec![("lift".to_owned(), RuntimeMode::Idle)]
        );

        let threads = probe_runtime::thread::ShutdownSignal::new();
        let quiet = LiveRobot::new(
            watch::channel(idle().duty).1,
            watch::channel(MotionSample::REST).1,
            watch::channel(ActiveAlarms::NONE).1,
            Judged::fixed(probe_runtime::JudgedBy::default()),
            Vec::new(),
            Liveness::new(threads.clone()),
        );
        assert_eq!(quiet.snapshot().estop, None);
        assert_eq!(quiet.snapshot().critical, None);
        assert!(quiet.snapshot().running);
        threads.trigger();
        assert!(!quiet.snapshot().running, "the threads stopped");
    }

    #[tokio::test]
    async fn the_verdict_carries_the_code_and_values() {
        let (surface, _) = surface(RobotSnapshot {
            attachments: vec![("lift".to_owned(), RuntimeMode::Holding)],
            ..idle()
        });
        let verdict = surface
            .query_safety(query("probe-robot"))
            .await
            .unwrap()
            .into_inner();
        assert!(!verdict.safe);
        assert_eq!(verdict.reason_code, refusal::LOADED);
        assert_eq!(
            verdict.reason_params.get("attachment").map(String::as_str),
            Some("lift")
        );
        assert_eq!(verdict.retry_after_secs, LOADED_RETRY_SECS);
    }

    #[tokio::test]
    async fn the_host_health_the_agent_pushes_grades_the_host_memory() {
        let host = HostMemory::default();
        let surface = ManagedSurface::new(
            "probe-robot".to_owned(),
            Fixed(idle()),
            ShutdownRequest::default(),
            host.clone(),
        );
        let push = |total, used, pressure| {
            Request::new(pb::HostHealth {
                request_id: "h".to_owned(),
                memory_total_bytes: total,
                memory_used_bytes: used,
                memory_pressure_percent: pressure,
                ..pb::HostHealth::default()
            })
        };
        let ack = surface
            .push_host_health(push(10, 9, None))
            .await
            .unwrap()
            .into_inner();
        assert!(ack.accepted);
        let grade = || host.status(std::time::Instant::now()).grade;
        assert_eq!(grade(), Some(AlarmGrade::Danger), "90 % in use");
        surface
            .push_host_health(push(0, 0, Some(12.0)))
            .await
            .unwrap();
        assert_eq!(
            grade(),
            Some(AlarmGrade::Danger),
            "no total: in use not known, so its grade stands"
        );
        surface
            .push_host_health(push(10, 5, Some(12.0)))
            .await
            .unwrap();
        assert_eq!(grade(), Some(AlarmGrade::Caution), "the pressure's");
    }

    #[tokio::test]
    async fn another_package_name_is_refused() {
        let (surface, _) = surface(idle());
        let verdict = surface
            .query_safety(query("fleet"))
            .await
            .unwrap()
            .into_inner();
        assert!(!verdict.safe);
        assert!(verdict.reason.contains("probe-robot"), "{}", verdict.reason);
    }

    #[tokio::test]
    async fn alive_is_ready_after_start_up_and_not_once_a_stop_is_asked() {
        let ask = || {
            Request::new(pb::AliveQuery {
                request_id: "r".to_owned(),
            })
        };
        let (starting, _) = surface(RobotSnapshot {
            duty: DutySample::START,
            ..idle()
        });
        assert!(!starting.alive(ask()).await.unwrap().into_inner().ready);

        let (surface, shutdown) = surface(idle());
        let reply = surface.alive(ask()).await.unwrap().into_inner();
        assert!(reply.ready);
        assert_eq!(reply.version, env!("CARGO_PKG_VERSION"));

        assert!(shutdown.request(None));
        let reply = surface.alive(ask()).await.unwrap().into_inner();
        assert!(!reply.ready);
        assert_eq!(reply.detail, "stopping");

        // The runtime stopped on its own, with nobody asking: not ready either.
        let (stopped, _) = self::surface(RobotSnapshot {
            running: false,
            ..idle()
        });
        let reply = stopped.alive(ask()).await.unwrap().into_inner();
        assert!(!reply.ready);
        assert_eq!(reply.detail, "runtime stopped");
    }

    #[tokio::test]
    async fn a_stop_request_starts_the_sequence_once_with_its_grace() {
        let (surface, shutdown) = surface(idle());
        let ack = surface
            .request_stop(Request::new(pb::StopRequest {
                request_id: "r".to_owned(),
                package_name: "probe-robot".to_owned(),
                intent: pb::Intent::Update as i32,
                grace_secs: 30,
            }))
            .await
            .unwrap()
            .into_inner();
        assert!(ack.accepted);
        assert_eq!(shutdown.requested().await, Some(Duration::from_secs(30)));
        assert!(!shutdown.request(None), "the first ask wins");
    }
}
