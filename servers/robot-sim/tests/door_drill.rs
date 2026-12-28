//! The door drill: the real `robot-sim-serve` runs eight robots, and the fleet's side
//! here dispatches each a route through a door on the process's door world, its
//! faults put on through the simulator's entrance over TLS before any robot meets
//! the door. Six robots meet a door each, each door misbehaving one way, and end as
//! the door protocol's run says: before the door, in it, or past it with the door
//! left open, or through a slow door. Two robots pass one door in turn, the door
//! closed behind each. See ADR-102.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]` functions but
// not the fixture helpers they call, and a panic in setup is this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;
#[path = "common/entrance.rs"]
mod entrance;

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use probe_fleet_interface::RobotTaskEvent;
use probe_fleet_interface::equipment::{DoorFailure, DoorPass, DoorPlace, HandshakeCause};
use probe_fleet_interface::types::TaskSpec;
use probe_world::protocol::{PinnedProtocol, ProtocolBody, StageAction};
use probe_world::{LAYOUT_FORMAT, LAYOUT_FRAME, LayoutBundle, LayoutLink, LayoutNode, LinkDrive};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::common::{Seat, Simulator, broker, handed, serve_layout};
use crate::entrance::Entrance;

const MODEL: &str = include_str!("../../../deploy/robot-sim/dev-amr.toml");

/// Seconds each stage of a door's protocol may take but the pass, as a port's
/// overrides write them in: short, so a door that misbehaves ends its run within
/// seconds, and longer than the simulated leaf takes to open or close.
const STAGE_S: u32 = 4;
/// Seconds the pass may take: the drive through the door and on to the node past it.
const PASS_S: u32 = 10;

/// How long the slow door's leaf takes to open and to close, in ms: slower than the
/// standard door, within [`STAGE_S`].
const SLOW_MS: u64 = 3_000;

/// The faults the drill puts on a door each, one lane to each.
const FAULTS: [&str; 6] = [
    "stuck_closed",
    "stuck_open",
    "closes_on_pass",
    "error",
    "silent",
    "slow",
];

/// The lane two robots share, after the fault lanes.
const SHARED: usize = FAULTS.len();

/// The standard radio door with [`STAGE_S`] and [`PASS_S`] written in.
fn door_body() -> ProtocolBody {
    let mut body = probe_world::seeded::standard_body("Probe standard door RF");
    for stage in &mut body.stages {
        stage.timeout_s = if stage.action == Some(StageAction::Pass) {
            PASS_S
        } else {
            STAGE_S
        };
    }
    body
}

/// Node `n` of lane `lane`: `a` one metre behind the lane's start, `0` its start, the
/// door standing between `1` and `2`, and `3` the lane's end.
fn node_id(lane: usize, n: &str) -> String {
    format!("L{lane}-{n}")
}

/// Lane `lane`'s y, in m.
#[allow(clippy::cast_precision_loss, reason = "a lane index, below ten")]
fn lane_y(lane: usize) -> f64 {
    4.0 * lane as f64
}

/// One straight lane a robot drives through a door for every lane of the drill.
fn layout() -> LayoutBundle {
    let mut nodes = Vec::new();
    let mut links = Vec::new();
    for lane in 0..=SHARED {
        let stops = [("a", -1.0), ("0", 0.0), ("1", 1.0), ("2", 2.0), ("3", 3.0)];
        for (n, x) in stops {
            nodes.push(LayoutNode {
                id: node_id(lane, n),
                x,
                y: lane_y(lane),
                theta: 0.0,
                z: None,
                constraints: Vec::new(),
                service_point: false,
                enabled: true,
                arrival_radius: None,
            });
        }
        for pair in stops.windows(2) {
            let (from, to) = (node_id(lane, pair[0].0), node_id(lane, pair[1].0));
            links.push(LayoutLink {
                id: format!("{from}-{to}"),
                from,
                to,
                speed_limit: None,
                cost: None,
                drive: Some(LinkDrive {
                    orientation: 0.0,
                    ..LinkDrive::default()
                }),
                enabled: true,
                trajectory: None,
            });
        }
    }
    LayoutBundle {
        format: LAYOUT_FORMAT.into(),
        map: "f1".into(),
        frame: LAYOUT_FRAME.into(),
        nodes,
        links,
        node_arrival_radius: probe_world::DEFAULT_NODE_ARRIVAL_RADIUS_M,
    }
}

/// Lane `lane`'s door.
fn door_id(lane: usize) -> String {
    FAULTS
        .get(lane)
        .map_or_else(|| "door-shared".to_owned(), |fault| format!("door-{fault}"))
}

/// The pass through lane `lane`'s door, its own radio address on each lane.
fn door(lane: usize) -> DoorPass {
    DoorPass {
        equipment_id: door_id(lane),
        port: format!("{}-west", door_id(lane)),
        before: node_id(lane, "1"),
        after: node_id(lane, "2"),
        protocol: PinnedProtocol::new("p-door".into(), 2, "RF".into(), false, door_body()),
        comm_id: Some(format!("DOOR0{lane}")),
        retries: 0,
    }
}

/// A drive along lane `lane` from node `from` to its end, through its door.
fn through(seat: &Seat, lane: usize, from: &[&str]) -> TaskSpec {
    let route = from
        .iter()
        .chain(&["1", "2", "3"])
        .map(|n| node_id(lane, n))
        .collect();
    TaskSpec::new(Uuid::new_v4(), "navigate")
        .with_route(route, seat.layout.clone())
        .with_doors(vec![door(lane)])
}

impl Entrance {
    /// The doors as the simulator lists them.
    fn doors(&self) -> Value {
        let (status, body) = self.call("GET", "/world/doors", "").unwrap();
        assert_eq!(status, 200, "{body}");
        serde_json::from_str(&body).unwrap()
    }
}

/// How a run ended at a door, as the drill expects it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ends {
    /// Through, and the door closed behind the robot.
    Through,
    /// Through, the door left open behind the robot at its closing stage.
    LeftOpen,
    /// The task failed at the door, there and so.
    Failed(DoorPlace, HandshakeCause),
}

/// How lane `lane`'s run ends, its door misbehaving as [`FAULTS`] says.
fn expected(lane: usize) -> Ends {
    match FAULTS[lane] {
        "stuck_closed" => Ends::Failed(DoorPlace::Before, HandshakeCause::EquipmentDelay),
        "stuck_open" => Ends::LeftOpen,
        "closes_on_pass" => Ends::Failed(DoorPlace::Inside, HandshakeCause::EquipmentDelay),
        "error" => Ends::Failed(DoorPlace::Before, HandshakeCause::Interlock),
        "silent" => Ends::Failed(DoorPlace::Before, HandshakeCause::NoSignal),
        _ => Ends::Through,
    }
}

/// What a lane's robot showed on the way: the alarms it raised and the doors it
/// named left open.
#[derive(Debug, Default)]
struct Seen {
    alarms: BTreeSet<String>,
    left_open: Vec<(String, u32)>,
}

impl Seen {
    fn note(&mut self, state: &probe_fleet_interface::RobotStateUpdated) {
        self.alarms
            .extend(state.alarms.iter().map(|a| a.code.clone()));
        self.left_open.extend(
            state
                .doors_left_open
                .iter()
                .map(|d| (d.equipment_id.clone(), d.stage)),
        );
    }
}

/// Waits for `task` of `seat` to end and returns how, with what the robot showed on
/// the way.
fn run_out(
    seat: &mut Seat,
    simulator: &mut Simulator,
    task: Uuid,
    mut on_frame: impl FnMut(&probe_fleet_interface::RobotStateUpdated),
) -> (Result<(), Box<DoorFailure>>, Seen) {
    let mut seen = Seen::default();
    let ended = seat.ended(simulator, task, |state| {
        seen.note(state);
        on_frame(state);
    });
    // A failure ends the wait as soon as its event is read, before the frames that
    // came in meanwhile and the one that follows it.
    if ended.is_err() {
        std::thread::sleep(Duration::from_millis(500));
        while let Ok(state) = seat.states.try_recv() {
            seen.note(&state);
        }
    }
    let ended = match ended {
        Ok(_) => Ok(()),
        Err(RobotTaskEvent::TaskFailed { door, error, .. }) => {
            Err(door.unwrap_or_else(|| panic!("robot {}: failed off any door: {error}", seat.id)))
        }
        Err(other) => panic!("robot {}: {other:?}", seat.id),
    };
    (ended, seen)
}

/// The simulator running the drill's robots, its entrance, and the fleet's seat at
/// each robot: one to each fault lane, then the shared lane's two.
struct Drill {
    simulator: Simulator,
    entrance: Entrance,
    seats: Vec<Seat>,
}

impl Drill {
    /// Starts the simulator on a roster putting a robot at the start of each fault
    /// lane and two on the shared lane, the first at its start and the second a
    /// metre behind, its entrance served over TLS by a site issued here, and hands
    /// every robot over.
    fn start() -> Self {
        use std::fmt::Write as _;

        let port = broker();
        let dir = std::env::temp_dir().join(format!("robot-sim-doors-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("model.toml"), MODEL).unwrap();

        let lanes: Vec<(Uuid, usize, f64)> = (0..SHARED)
            .map(|lane| (Uuid::new_v4(), lane, 0.0))
            .chain([
                (Uuid::new_v4(), SHARED, 0.0),
                (Uuid::new_v4(), SHARED, -1.0),
            ])
            .collect();
        let mut roster =
            format!("data_dir = \"data\"\n[fleet]\nbrokers = [\"127.0.0.1:{port}\"]\n");
        for (id, lane, x) in &lanes {
            writeln!(
                roster,
                "[[robots]]\nid = \"{id}\"\nmodel = \"model.toml\"\nstart = {{ x = {x:.1}, y = {:.1} }}",
                lane_y(*lane)
            )
            .unwrap();
        }
        std::fs::write(dir.join("roster.toml"), roster).unwrap();

        let (simulator, entrance) = Entrance::serve(dir);
        let mut simulator = simulator;

        let (on, bytes) = handed(&layout());
        let files = serve_layout(bytes);
        let seats = lanes
            .iter()
            .map(|(id, _, _)| Seat::hand_over(port, *id, &on, files, &mut simulator))
            .collect();
        entrance.await_up(&mut simulator);
        Self {
            simulator,
            entrance,
            seats,
        }
    }

    /// Puts each fault on its lane's door, before any robot meets it.
    fn put_faults(&self) {
        for (lane, fault) in FAULTS.iter().enumerate() {
            let body = if *fault == "slow" {
                json!({ "open_ms": SLOW_MS, "close_ms": SLOW_MS }).to_string()
            } else {
                String::new()
            };
            let path = format!("/world/doors/{}/causes/{fault}", door_id(lane));
            let (status, answer) = self.entrance.call("PUT", &path, &body).unwrap();
            assert_eq!(status, 204, "{path}: {answer}");
        }
        let doors = self.entrance.doors();
        let listed = doors["doors"].as_array().unwrap();
        assert_eq!(listed.len(), FAULTS.len());
        assert!(
            listed.iter().all(|d| d["open"].is_null()),
            "no robot has met a door yet: {doors}"
        );
    }

    /// Runs every fault lane at once and checks how each ends.
    ///
    /// The slow lane is read first, while its frames come in as it drives, so how
    /// long it stood at rest in front of the door shows the slow leaf; the other
    /// lanes are judged on the frames they sent meanwhile.
    fn run_fault_lanes(&mut self) {
        let tasks: Vec<Uuid> = (0..SHARED)
            .map(|lane| {
                let task = through(&self.seats[lane], lane, &["0"]);
                self.seats[lane].work_on(&task)
            })
            .collect();

        let slow = FAULTS.iter().position(|f| *f == "slow").unwrap();
        let mut at_rest: Option<(Instant, Instant)> = None;
        let seat = &mut self.seats[slow];
        let (ended, seen) = run_out(seat, &mut self.simulator, tasks[slow], |state| {
            let before = (state.x - 1.0).abs() <= probe_world::DEFAULT_NODE_ARRIVAL_RADIUS_M + 0.01;
            if state.executing_task.is_some() && before && state.velocity.abs() < 1e-3 {
                let now = Instant::now();
                at_rest = Some((at_rest.map_or(now, |(first, _)| first), now));
            }
        });
        assert_eq!(ended, Ok(()), "the slow door lets the robot through");
        assert!(seen.left_open.is_empty(), "{seen:?}");
        let (first, last) = at_rest.expect("the robot stood in front of the slow door");
        // Reports at rest come about once a second, so the wait shows that much shorter.
        assert!(
            last - first >= Duration::from_millis(SLOW_MS - 1_000),
            "it waited {:?} for the slow leaf",
            last - first
        );

        for lane in (0..SHARED).filter(|lane| *lane != slow) {
            let seat = &mut self.seats[lane];
            let (ended, seen) = run_out(seat, &mut self.simulator, tasks[lane], |_| {});
            judge(lane, ended, &seen);
        }
    }

    /// Two robots pass the shared door in turn, each closing it behind.
    fn run_shared_lane(&mut self) {
        for (turn, seat) in self.seats[SHARED..].iter_mut().enumerate() {
            let from: &[&str] = if turn == 0 { &["0"] } else { &["a", "0"] };
            let task = through(seat, SHARED, from);
            let task = seat.work_on(&task);
            let (ended, seen) = run_out(seat, &mut self.simulator, task, |_| {});
            assert_eq!(ended, Ok(()), "robot {} through the shared door", seat.id);
            assert!(seen.left_open.is_empty(), "{seen:?}");
            assert!(!seen.alarms.iter().any(|a| a.contains("DOOR")), "{seen:?}");
        }
    }

    /// The doors as the world lists them after the drill: one to each lane, the
    /// shared one closed and the one stuck open still open, each with its fault.
    fn check_world(&self) {
        let doors = self.entrance.doors();
        let listed = doors["doors"].as_array().unwrap();
        assert_eq!(
            listed.len(),
            FAULTS.len() + 1,
            "one door to each lane: {doors}"
        );
        let door = |id: &str| {
            listed
                .iter()
                .find(|d| d["equipment_id"] == id)
                .unwrap_or_else(|| panic!("door {id}: {doors}"))
        };
        let shared = door("door-shared");
        assert_eq!(shared["open"], false, "closed behind the second robot");
        assert_eq!(shared["causes"], json!([]));
        let stuck_open = door("door-stuck_open");
        assert_eq!(stuck_open["open"], true, "{stuck_open}");
        assert_eq!(stuck_open["causes"][0]["cause"], "stuck_open");
    }
}

/// Checks how fault lane `lane` ended against [`expected`], with what its robot
/// showed on the way.
fn judge(lane: usize, ended: Result<(), Box<DoorFailure>>, seen: &Seen) {
    let fault = FAULTS[lane];
    match expected(lane) {
        Ends::Through => assert_eq!(ended, Ok(()), "{fault}"),
        Ends::LeftOpen => {
            assert_eq!(ended, Ok(()), "{fault}: a door left open fails no task");
            let [(door, _)] = seen.left_open.as_slice() else {
                panic!("{fault}: named left open once: {seen:?}");
            };
            assert_eq!(*door, door_id(lane));
        }
        Ends::Failed(place, cause) => {
            let failure = ended.expect_err(fault);
            assert_eq!(
                (failure.equipment_id.as_str(), failure.place, failure.cause),
                (door_id(lane).as_str(), place, Some(cause)),
                "{fault}: {failure:?}"
            );
            // The door's error line fails the run with the door's failure alone, as
            // at a port: the fleet reads it from the task's failure.
            if cause != HandshakeCause::Interlock {
                let alarm = if place == DoorPlace::Inside {
                    "PIO_HALTED_IN_DOOR".to_owned()
                } else {
                    format!("PIO_TIMEOUT_DOOR_{:02}", failure.stage)
                };
                assert!(
                    seen.alarms.contains(&alarm),
                    "{fault}: raised {alarm}: {seen:?}"
                );
            }
            assert!(seen.left_open.is_empty(), "{fault}: {seen:?}");
        }
    }
}

#[test]
fn robots_meet_misbehaving_doors_and_share_one_door_in_turn() {
    let mut drill = Drill::start();
    drill.put_faults();
    drill.run_fault_lanes();
    drill.run_shared_lane();
    drill.check_world();
}
