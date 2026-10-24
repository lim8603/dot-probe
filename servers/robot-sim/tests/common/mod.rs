//! What the simulator's integration tests share: a broker and a layout server in the
//! test process, the simulator's process, and the fleet's seat at each robot.

use std::collections::HashMap;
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

/// Starts a plaintext MQTT broker on a free loopback port and returns the port.
pub fn broker() -> u16 {
    let port = probe_fleet_interface_conduit::test_port::loopback_test_port();
    let server = rumqttd::ServerSettings {
        name: "v4".to_owned(),
        listen: format!("127.0.0.1:{port}").parse().unwrap(),
        tls: None,
        next_connection_delay_ms: 0,
        connections: rumqttd::ConnectionSettings {
            connection_timeout_ms: 10_000,
            max_payload_size: 1024 * 1024,
            max_inflight_count: 100,
            auth: None,
            external_auth: None,
            dynamic_filters: false,
        },
    };
    let config = rumqttd::Config {
        id: 0,
        router: rumqttd::RouterConfig {
            max_connections: 100,
            max_outgoing_packet_count: 200,
            max_segment_size: 104_857_600,
            max_segment_count: 10,
            ..Default::default()
        },
        v4: Some(HashMap::from([("v4".to_owned(), server)])),
        ..Default::default()
    };
    let mut broker = rumqttd::Broker::new(config);
    std::thread::spawn(move || {
        let _ = broker.start();
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(Instant::now() <= deadline, "the broker did not come up");
        std::thread::sleep(Duration::from_millis(20));
    }
    port
}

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

    pub fn await_state(
        &mut self,
        simulator: &mut Simulator,
        what: &str,
        wanted: impl Fn(&RobotStateUpdated) -> bool,
    ) -> RobotStateUpdated {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            assert!(
                simulator.child.try_wait().expect("child").is_none(),
                "robot-sim-serve exited"
            );
            assert!(
                Instant::now() <= deadline,
                "robot {}: no state {what} arrived",
                self.id
            );
            if let Ok(state) = self.states.recv_timeout(Duration::from_millis(200))
                && wanted(&state)
            {
                return state;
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
    /// reports done, or the failure event. Every state frame on the way is handed
    /// to `seen`.
    pub fn ended(
        &mut self,
        simulator: &mut Simulator,
        task: Uuid,
        mut seen: impl FnMut(&RobotStateUpdated),
    ) -> Result<RobotStateUpdated, RobotTaskEvent> {
        let deadline = Instant::now() + Duration::from_mins(1);
        loop {
            assert!(Instant::now() <= deadline, "task {task} did not end");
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
