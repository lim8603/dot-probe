//! What the simulator's integration tests share: a broker and a layout server in the
//! test process, the simulator's process, and the fleet's seat at each robot.

use std::path::PathBuf;
use std::process::Child;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use probe_fleet_interface::handover::{BundleNotice, LayoutRef, LayoutSlot};
use probe_fleet_interface::types::{AdapterAck, Capabilities, TaskSpec};
use probe_fleet_interface::{
    FleetInterfacePort, INITIALIZING, InitRobot, RobotStateUpdated, RobotTaskEvent,
};
use probe_fleet_interface_conduit::MqttConduitAdapter;
use probe_world::{BUNDLE_KIND_LAYOUT, LayoutBundle};
use uuid::Uuid;

/// `bundle`'s notice, without the address to fetch it at, and its bytes.
pub fn handed(bundle: &LayoutBundle) -> (BundleNotice, Vec<u8>) {
    let bytes = bundle.to_bytes();
    let id = bundle.identity();
    (
        BundleNotice {
            kind: BUNDLE_KIND_LAYOUT.into(),
            map: id.map,
            hash: id.hash,
            size: bytes.len() as u64,
            url: String::new(),
        },
        bytes,
    )
}

/// Answers every fetch with `bytes` over plaintext HTTP, as a fleet's listener does
/// in a test build; the address it listens on.
pub fn serve_layout(bytes: Vec<u8>) -> std::net::SocketAddr {
    use std::io::{Read, Write};

    let files = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = files.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in files.incoming() {
            let Ok(mut stream) = stream else {
                return;
            };
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") {
                if stream.read(&mut byte).unwrap_or(0) == 0 {
                    break;
                }
                head.push(byte[0]);
            }
            let mut reply = format!(
                "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                bytes.len()
            )
            .into_bytes();
            reply.extend_from_slice(&bytes);
            let _ = stream.write_all(&reply);
        }
    });
    addr
}

#[path = "../../../robot/tests/support/broker.rs"]
mod test_broker;

pub use test_broker::broker;

/// The simulator's process and its files; killed and removed if a failed assertion
/// leaves them.
pub struct Simulator {
    pub child: Child,
    pub dir: PathBuf,
}

impl Drop for Simulator {
    fn drop(&mut self) {
        let _ = self.child.kill();
        // Windows keeps the files of a killed process open until it has exited.
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// One robot as the fleet sees it: its adapter, handed over for this boot.
pub struct Seat {
    pub id: Uuid,
    pub fleet: MqttConduitAdapter,
    pub states: mpsc::Receiver<RobotStateUpdated>,
    pub events: mpsc::Receiver<RobotTaskEvent>,
    /// The layout handed over, which every task names.
    pub layout: LayoutRef,
    /// The software features the robot announced.
    #[allow(dead_code, reason = "not every drill asks what the robot announced")]
    pub features: Vec<String>,
    /// How the robot's own time runs against the wall clock on this host.
    pace: Pace,
}

/// How many wall seconds a second of the robot's driving takes on this host, from
/// the frames it sends: the distance between two frames over the speed they
/// report is the robot's time between them. A host that runs the simulator late
/// stalls its control loop, which does not make up the lost time, so a lane takes
/// longer than its length at speed; the seat's waits are measured in the robot's
/// time instead and stretch by this factor, never below the wall clock.
#[derive(Default)]
struct Pace {
    /// When the last frame arrived, where it stood and the speed it reported.
    last: Option<(Instant, f64, f64, f64)>,
    wall_s: f64,
    robot_s: f64,
}

impl Pace {
    /// Below this speed in m/s a frame pair's driving time is too uncertain to count.
    const MOVING_MPS: f64 = 0.05;
    /// The robot's seconds of driving the factor needs before it departs from one.
    const SETTLED_S: f64 = 1.0;

    fn note(&mut self, at: Instant, state: &RobotStateUpdated) {
        if let Some((then, x, y, v)) = self.last {
            let speed = f64::midpoint(v.abs(), state.velocity.abs());
            if speed >= Self::MOVING_MPS {
                self.wall_s += at.duration_since(then).as_secs_f64();
                self.robot_s += (state.x - x).hypot(state.y - y) / speed;
            }
        }
        self.last = Some((at, state.x, state.y, state.velocity));
    }

    /// `robot_time` as the wall time it takes here.
    fn stretch(&self, robot_time: Duration) -> Duration {
        if self.robot_s < Self::SETTLED_S {
            return robot_time;
        }
        robot_time.mul_f64((self.wall_s / self.robot_s).max(1.0))
    }
}

impl Seat {
    /// Connects the fleet's adapter to robot `id` and hands the robot over, with
    /// the layout `on` to fetch from `files`.
    pub fn hand_over(
        port: u16,
        id: Uuid,
        on: &BundleNotice,
        files: std::net::SocketAddr,
        simulator: &mut Simulator,
    ) -> Self {
        let mut fleet =
            MqttConduitAdapter::connect("127.0.0.1".to_owned(), port, id, Capabilities::new())
                .unwrap();
        let states = fleet.subscribe_state();
        let events = fleet.subscribe_events();
        let announced = fleet
            .subscribe_announce()
            .expect("a conduit robot announces itself")
            .recv_timeout(Duration::from_secs(30))
            .expect("the robot's announcement");
        let boot = announced.boot_id;
        let _ = fleet.init(&InitRobot {
            robot_id: id,
            boot_id: boot.clone(),
            fleet_epoch: "epoch-1".into(),
            reclaim: Vec::new(),
            layout_current: Some(BundleNotice {
                url: format!("http://{files}/files/v1/layout/{}", on.hash),
                ..on.clone()
            }),
            layout_next: None,
            emergency_stop: false,
            paused: false,
            fleet_clock_ms: 0,
            not_ready: Vec::new(),
            layout_generation: 0,
            robot_settings: None,
            robot_settings_generation: 0,
            robot_settings_hash: String::new(),
        });
        let mut seat = Self {
            id,
            fleet,
            states,
            events,
            layout: LayoutRef {
                map: on.map.clone(),
                hash: on.hash.clone(),
            },
            features: announced.software_features,
            pace: Pace::default(),
        };
        seat.await_state(simulator, "with this boot handed over", |s| {
            s.handover.handover_boot_id.as_deref() == Some(boot.as_str())
        });
        let planned = seat.layout.clone();
        seat.await_state(simulator, "on the layout handed over", |s| {
            s.handover.layout_active
                == Some(LayoutSlot {
                    layout: Some(planned.clone()),
                })
        });
        seat
    }

    /// Waits up to 30 s of the robot's time ([`Pace`]) for a frame that is `wanted`.
    pub fn await_state(
        &mut self,
        simulator: &mut Simulator,
        what: &str,
        wanted: impl Fn(&RobotStateUpdated) -> bool,
    ) -> RobotStateUpdated {
        let started = Instant::now();
        let mut last = String::from("no state at all");
        loop {
            assert!(
                simulator.child.try_wait().expect("child").is_none(),
                "robot-sim-serve exited"
            );
            assert!(
                started.elapsed() <= self.pace.stretch(Duration::from_secs(30)),
                "robot {}: no state {what} arrived, but {last}",
                self.id
            );
            if let Ok(state) = self.states.recv_timeout(Duration::from_millis(200)) {
                self.pace.note(Instant::now(), &state);
                if wanted(&state) {
                    return state;
                }
                let alarms: Vec<&str> = state.alarms.iter().map(|a| a.code.as_str()).collect();
                last = format!("one at {:.2}, {:.2} with {alarms:?}", state.x, state.y);
            }
        }
    }

    /// Dispatches `task` until the robot takes it: a robot still starting up
    /// refuses work as `initializing`.
    pub fn work_on(&mut self, task: &TaskSpec) -> Uuid {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            match self.fleet.dispatch(task).unwrap() {
                AdapterAck::Accepted => return task.task_id,
                AdapterAck::Rejected { reason } if reason == INITIALIZING => {
                    assert!(Instant::now() <= deadline, "the robot never started up");
                    std::thread::sleep(Duration::from_millis(100));
                }
                other => panic!("robot {} refused the work: {other:?}", self.id),
            }
        }
    }

    /// Waits for task `task` to end and returns how: `Ok` with the state the robot
    /// reports done, or the failure event, within a minute of the robot's time.
    /// Every state frame on the way is handed to `seen`.
    pub fn ended(
        &mut self,
        simulator: &mut Simulator,
        task: Uuid,
        mut seen: impl FnMut(&RobotStateUpdated),
    ) -> Result<RobotStateUpdated, RobotTaskEvent> {
        let started = Instant::now();
        loop {
            assert!(
                started.elapsed() <= self.pace.stretch(Duration::from_mins(1)),
                "task {task} did not end"
            );
            while let Ok(event) = self.events.try_recv() {
                if matches!(&event, RobotTaskEvent::TaskFailed { task_id, .. } if *task_id == task)
                {
                    return Err(event);
                }
            }
            let state = self.await_state(simulator, "of the task", |_| true);
            seen(&state);
            if state.completed_tasks.contains(&task) && state.executing_task.is_none() {
                return Ok(state);
            }
        }
    }
}
