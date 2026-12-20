//! The real `robot-sim-serve` binary drives a conveyor-top robot down a straight, its
//! route released to a node ahead: it slows for that node and is let on as it
//! changes down to its forward set for it. With nothing in its fields it asks for
//! its fast set again and keeps it, without flipping down and up as the scanner
//! confirms each set it asked for a cycle late.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]` functions but
// not the fixture helpers they call, and a panic in setup is this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use probe_fleet_interface::FleetInterfacePort;
use probe_fleet_interface::RobotTaskEvent;
use probe_fleet_interface::handover::BundleNotice;
use probe_fleet_interface::types::{Interrupt, TaskSpec};
use probe_world::{LAYOUT_FORMAT, LAYOUT_FRAME, LayoutBundle, LayoutLink, LayoutNode};
use uuid::Uuid;

use crate::common::{Seat, Simulator, broker, handed, serve_layout};

const MODEL: &str = include_str!("../../../deploy/robot-sim/seed-conveyor-top.toml");

/// Nodes along the straight, and the distance between them, m.
const NODES: usize = 9;
const SPACING: f64 = 3.85;

fn node_id(i: usize) -> String {
    format!("N{i}")
}

/// A straight of [`NODES`] nodes along x from the origin, every link free; its
/// notice, without the address to fetch it at, and bytes.
fn layout() -> (BundleNotice, Vec<u8>) {
    #[allow(clippy::cast_precision_loss)]
    let nodes = (0..NODES)
        .map(|i| LayoutNode {
            id: node_id(i),
            x: SPACING * i as f64,
            y: 0.0,
            theta: 0.0,
            z: None,
            constraints: Vec::new(),
            service_point: false,
            enabled: true,
            arrival_radius: None,
        })
        .collect();
    let links = (1..NODES)
        .map(|i| LayoutLink {
            trajectory: None,
            id: format!("{}-{}", node_id(i - 1), node_id(i)),
            from: node_id(i - 1),
            to: node_id(i),
            speed_limit: None,
            cost: None,
            drive: None,
            enabled: true,
        })
        .collect();
    handed(&LayoutBundle {
        format: LAYOUT_FORMAT.into(),
        map: "f1".into(),
        frame: LAYOUT_FRAME.into(),
        nodes,
        links,
        node_arrival_radius: probe_world::DEFAULT_NODE_ARRIVAL_RADIUS_M,
    })
}

/// A change of the set the scanner reports active, as the world logged it: seconds
/// into the day, and the sets from and to.
struct Change {
    at_s: f64,
    from: String,
    to: String,
}

/// The changes of the set the scanner reports active, in the order logged.
fn changes(log: &str) -> Vec<Change> {
    log.lines()
        .filter(|l| l.contains("the scanner reports another set active"))
        .filter_map(|l| {
            let field = |name: &str| {
                l.split_whitespace()
                    .find_map(|w| w.strip_prefix(name))
                    .map(str::to_owned)
            };
            let time = l.split_whitespace().next()?.split('T').nth(1)?;
            let at_s = time
                .trim_end_matches('Z')
                .split(':')
                .map(|p| p.parse::<f64>().unwrap_or(0.0))
                .fold(0.0_f64, |s, p| s.mul_add(60.0, p));
            Some(Change {
                at_s,
                from: field("from=")?,
                to: field("to=")?,
            })
        })
        .collect()
}

/// The name the fleet gives the route `task` dispatches, which every release
/// of it carries.
fn route_hash_of(task: &TaskSpec) -> String {
    probe_fleet_interface::route_hash(
        task.layout.as_ref(),
        task.starts_on_link,
        task.rejoin,
        &task.route,
    )
}

#[test]
fn a_robot_let_on_as_it_creeps_to_its_window_end_keeps_its_fast_set() {
    let port = broker();
    let dir = std::env::temp_dir().join(format!("robot-sim-creep-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let id = Uuid::new_v4();
    std::fs::write(dir.join("conveyor-top.toml"), MODEL).unwrap();
    std::fs::write(
        dir.join("roster.toml"),
        format!(
            r#"
data_dir = "data"
[fleet]
brokers = ["127.0.0.1:{port}"]
[[robots]]
id = "{id}"
model = "conveyor-top.toml"
start = {{ x = 0.0, y = 0.0 }}
body = {{ length_m = 1.45, width_m = 0.99 }}
"#
        ),
    )
    .unwrap();
    let log_path = dir.join("sim.log");
    let child = Command::new(env!("CARGO_BIN_EXE_robot-sim-serve"))
        .arg("--roster")
        .arg(dir.join("roster.toml"))
        .env("ROBOT_SIM_HTTP_ADDR", "off")
        .env("NO_COLOR", "1")
        // The set changes the test reads are debug lines.
        .env("RUST_LOG", "warn,robot_sim_serve=debug")
        .stdout(std::fs::File::create(&log_path).unwrap())
        .stderr(Stdio::null())
        .spawn()
        .expect("start robot-sim-serve");
    let mut simulator = Simulator {
        child,
        dir: dir.clone(),
    };

    let (on, bytes) = layout();
    let files = serve_layout(bytes);
    let mut seat = Seat::hand_over(port, id, &on, files, &mut simulator);
    seat.await_state(&mut simulator, "at its roster's start", |s| {
        s.x.abs() < 1e-6
    });

    let route = (0..NODES).map(node_id).collect();
    let mut spec = TaskSpec::new(Uuid::new_v4(), "navigate").with_route(route, seat.layout.clone());
    spec.released_until = Some(3);
    let task = seat.work_on(&spec);
    let release = |seat: &mut Seat, revision, released_until| {
        seat.fleet
            .interrupt(&Interrupt::Release {
                task_id: task,
                attempt: 0,
                revision,
                released_until,
                released_beyond_mm: 0,
                route_hash: route_hash_of(&spec),
            })
            .unwrap();
    };

    // Let on to the fifth node the moment it changes down for the third, as the fleet
    // may, and to the end a while on.
    let window_end = SPACING * 3.0;
    let mut let_on: Option<Instant> = None;
    let deadline = Instant::now() + Duration::from_mins(1);
    loop {
        assert!(
            Instant::now() <= deadline,
            "the robot never crept up to the third node"
        );
        while let Ok(event) = seat.events.try_recv() {
            assert!(
                !matches!(&event, RobotTaskEvent::TaskFailed { task_id, .. } if *task_id == task),
                "the drive failed: {event:?}"
            );
        }
        let state = seat.await_state(&mut simulator, "of the drive", |_| true);
        match let_on {
            None if state.x > window_end - 3.0
                && state.velocity > 0.0
                && state.velocity <= 0.29 =>
            {
                release(&mut seat, 2, 5);
                let_on = Some(Instant::now());
            }
            Some(at) if at.elapsed() >= Duration::from_secs(3) => {
                release(&mut seat, 3, 8);
                break;
            }
            _ => {}
        }
    }
    seat.ended(&mut simulator, task, |_| {})
        .expect("the robot drives to the end of its route");

    // The forward set asked for on the way may be confirmed once, read by the scanner
    // before the robot was let on; the request does not chase it.
    let log = std::fs::read_to_string(&log_path).unwrap();
    let all = changes(&log);
    let undone = all
        .windows(2)
        .filter(|w| w[0].from == w[1].to && w[0].to == w[1].from)
        .filter(|w| w[1].at_s - w[0].at_s < 0.2)
        .count();
    let changed: Vec<String> = all.iter().map(|c| format!("{}>{}", c.from, c.to)).collect();
    assert!(undone <= 1, "set changes undone within 200 ms: {changed:?}");
}
