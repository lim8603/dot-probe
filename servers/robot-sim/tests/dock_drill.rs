//! The dock drill: the real `robot-sim-serve` runs robots whose work at a port ends with
//! them in the dock, a person resets each at its panel, and the fleet gives them their next
//! work there. One whose payload came aboard drives out to go on; one whose payload stayed
//! at the port comes out by itself and does its pick over. See ADR-085.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]` functions but
// not the fixture helpers they call, and a panic in setup is this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;
#[path = "common/entrance.rs"]
mod entrance;

use std::fmt::Write as _;

use probe_fleet_interface::equipment::{
    EquipmentStep, HandshakeFailure, TransferDirection, TransferPhase,
};
use probe_fleet_interface::handover::BundleNotice;
use probe_fleet_interface::types::{Interrupt, TaskSpec};
use probe_fleet_interface::{
    EMERGENCY_STOP, FleetInterfacePort, HANDSHAKE, RobotStateUpdated, RobotTaskEvent,
};
use probe_world::protocol::{PinnedProtocol, ProtocolBody};
use probe_world::{
    LAYOUT_FORMAT, LAYOUT_FRAME, LayoutBundle, LayoutLink, LayoutNode, LinkDrive, node_constraint,
};
use uuid::Uuid;

use crate::common::{Seat, Simulator, broker, handed, serve_layout};
use crate::entrance::Entrance;

const MODEL: &str = include_str!("../../../deploy/robot-sim/dev-amr.toml");
const SEED: &str = probe_world::seeded::SOLUTION_MIGRATIONS;
/// How long each stage the equipment answers may take, in s: short, so a stage it never
/// answers ends within seconds.
const STAGE_S: u32 = 5;
/// How deep each dock lies past its entry node, in m.
const DEPTH_M: f64 = 0.6;

/// The equipment of each robot's port, by the scenario its model names. Each robot has a
/// dock of its own, 5 m along y from the one before.
const PORTS: [&str; 2] = [
    // The payload is aboard as the equipment raises its error.
    "error:6", // The equipment stops answering once the robot stands docked.
    "stall:4",
];

fn lane_y(robot: usize) -> f64 {
    f64::from(u32::try_from(robot).unwrap()) * 5.0
}

fn entry(robot: usize) -> String {
    format!("E{robot}")
}

fn contact(robot: usize) -> String {
    format!("C{robot}")
}

/// Every robot's dock, driven into forward and backed out of.
fn layout() -> (BundleNotice, Vec<u8>) {
    let node = |id: String, x: f64, y: f64, constraints: Vec<String>| LayoutNode {
        id,
        x,
        y,
        theta: 0.0,
        z: None,
        constraints,
        service_point: false,
        enabled: true,
        arrival_radius: None,
    };
    let link = |from: String, to: String, orientation: f64| LayoutLink {
        trajectory: None,
        id: format!("{from}-{to}"),
        from,
        to,
        speed_limit: None,
        cost: None,
        drive: Some(LinkDrive {
            orientation,
            precise: true,
            ..LinkDrive::default()
        }),
        enabled: true,
    };
    let robots = 0..PORTS.len();
    handed(&LayoutBundle {
        format: LAYOUT_FORMAT.into(),
        map: "f1".into(),
        frame: LAYOUT_FRAME.into(),
        nodes: robots
            .clone()
            .flat_map(|r| {
                let dock = [node_constraint::DOCK, node_constraint::NO_ROTATION];
                [
                    node(entry(r), 0.0, lane_y(r), Vec::new()),
                    node(
                        contact(r),
                        DEPTH_M,
                        lane_y(r),
                        dock.map(str::to_owned).to_vec(),
                    ),
                ]
            })
            .collect(),
        links: robots
            .flat_map(|r| {
                [
                    link(entry(r), contact(r), 0.0),
                    link(contact(r), entry(r), std::f64::consts::PI),
                ]
            })
            .collect(),
        node_arrival_radius: probe_world::DEFAULT_NODE_ARRIVAL_RADIUS_M,
    })
}

/// The standard transfer as seeded, each stage but the drives held to [`STAGE_S`].
fn transfer_body() -> ProtocolBody {
    let mut body = probe_world::protocol::seeded_body(SEED, "Probe standard transfer IR")
        .expect("the seeded transfer body");
    for stage in &mut body.stages {
        if stage.timeout_s != 300 {
            stage.timeout_s = STAGE_S;
        }
    }
    body
}

/// A pick at `robot`'s port by `route`.
fn pick(seat: &Seat, robot: usize, route: &[String]) -> TaskSpec {
    TaskSpec::new(Uuid::new_v4(), "pick")
        .with_equipment(EquipmentStep {
            slot: None,
            midway: false,
            equipment_id: "stocker-1".into(),
            port: "A1".into(),
            contact_node: contact(robot),
            level: None,
            contact_offset: None,
            dock_tolerance: None,
            direction: Some(TransferDirection::Receive),
            protocol: Some(PinnedProtocol::new(
                "p-1".into(),
                2,
                "RF".into(),
                false,
                transfer_body(),
            )),
            comm_id: Some("STK02A".into()),
            retries: 0,
        })
        .with_route(route.to_vec(), seat.layout.clone())
}

struct Drill {
    simulator: Simulator,
    entrance: Entrance,
    seats: Vec<Seat>,
}

impl Drill {
    fn start() -> Self {
        let port = broker();
        let dir = std::env::temp_dir().join(format!("robot-sim-docks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut roster =
            format!("data_dir = \"data\"\n[fleet]\nbrokers = [\"127.0.0.1:{port}\"]\n");
        let ids: Vec<Uuid> = PORTS.iter().map(|_| Uuid::new_v4()).collect();
        for (robot, (id, scenario)) in ids.iter().zip(PORTS).enumerate() {
            let model = MODEL
                .replace(
                    "scenario = \"normal\"",
                    &format!("scenario = \"{scenario}\""),
                )
                .replace(
                    "[attachment]",
                    "[[devices]]\nid = \"panel\"\ntype = \"virtual_system_panel\"\n\n[attachment]",
                );
            std::fs::write(dir.join(format!("m{robot}.toml")), model).unwrap();
            writeln!(
                roster,
                "[[robots]]\nid = \"{id}\"\nmodel = \"m{robot}.toml\"\nstart = {{ x = 0.0, y = {:.1} }}",
                lane_y(robot)
            )
            .unwrap();
        }
        std::fs::write(dir.join("roster.toml"), roster).unwrap();
        let (mut simulator, entrance) = Entrance::serve(dir);
        let (on, bytes) = layout();
        let files = serve_layout(bytes);
        let seats = ids
            .into_iter()
            .map(|id| Seat::hand_over(port, id, &on, files, &mut simulator))
            .collect();
        entrance.await_up(&mut simulator);
        Self {
            simulator,
            entrance,
            seats,
        }
    }

    fn give(&mut self, robot: usize, task: &TaskSpec) -> Uuid {
        self.seats[robot].work_on(task)
    }

    fn await_state(
        &mut self,
        robot: usize,
        what: &str,
        wanted: impl Fn(&RobotStateUpdated) -> bool,
    ) -> RobotStateUpdated {
        self.seats[robot].await_state(&mut self.simulator, what, wanted)
    }

    /// Waits for `task` to fail; returns its error and how its handshake failed.
    fn failed(&mut self, robot: usize, task: Uuid) -> (String, Option<HandshakeFailure>) {
        match self.seats[robot].ended(&mut self.simulator, task, |_| {}) {
            Err(RobotTaskEvent::TaskFailed {
                error, handshake, ..
            }) => (error, handshake),
            other => panic!("robot {robot}: the task was to fail: {other:?}"),
        }
    }

    /// A person's reset at `robot`'s panel, once it shows `alarm`: the robot stands ready
    /// after it.
    fn reset(&mut self, robot: usize, alarm: &str) {
        let shows = |s: &RobotStateUpdated| s.alarms.iter().any(|a| a.code == alarm);
        self.await_state(robot, alarm, shows);
        let path = format!("/robots/{}/reset", self.seats[robot].id);
        let (status, body) = self.entrance.call("POST", &path, "").unwrap();
        assert!((200..300).contains(&status), "{status} {body}");
        self.await_state(robot, "clear after the reset", |s| {
            !s.alarms
                .iter()
                .any(|a| a.code == alarm || a.code == "STOP_LATCHED")
        });
    }
}

#[test]
fn a_robot_whose_work_ended_in_the_dock_goes_on_from_there_after_a_reset() {
    let mut drill = Drill::start();
    let first: Vec<Uuid> = (0..PORTS.len())
        .map(|robot| {
            let task = pick(&drill.seats[robot], robot, &[entry(robot), contact(robot)]);
            drill.give(robot, &task)
        })
        .collect();

    // The payload came aboard: with the reset the robot drives out of the dock to go on.
    let (error, failure) = drill.failed(0, first[0]);
    assert_eq!(error, HANDSHAKE);
    assert_eq!(failure.unwrap().phase, TransferPhase::During);
    drill.reset(0, "PIO_TRANSFER_FAULT");
    let onward = TaskSpec::new(Uuid::new_v4(), "navigate")
        .with_route(vec![contact(0), entry(0)], drill.seats[0].layout.clone());
    let onward = drill.give(0, &onward);
    let out = drill.seats[0]
        .ended(&mut drill.simulator, onward, |_| {})
        .expect("the robot drives out with the payload");
    assert!(out.x.abs() < 0.05, "at the entry node: {}", out.x);
    assert_eq!(out.load, Some(true));

    // Stopped by its fleet as it stands docked, the payload still at the port.
    let docked = |s: &RobotStateUpdated| s.x > DEPTH_M - 0.02;
    drill.await_state(1, "docked", docked);
    let stopped = drill.seats[1].fleet.interrupt(&Interrupt::EmergencyStop);
    stopped.unwrap();
    assert_eq!(drill.failed(1, first[1]).0, EMERGENCY_STOP);
    drill.reset(1, "PIO_HALTED_IN_DOCK");
    let again = pick(&drill.seats[1], 1, &[contact(1)]);
    let again = drill.give(1, &again);
    let mut stood = Vec::new();
    let ended = drill.seats[1].ended(&mut drill.simulator, again, |s| stood.push(s.x));
    let Err(RobotTaskEvent::TaskFailed {
        error,
        handshake: failure,
        ..
    }) = ended
    else {
        panic!("the pick given again was to fail: {ended:?}");
    };
    assert_eq!(error, HANDSHAKE);
    let away = stood.iter().position(|&x| x < DEPTH_M - 0.05);
    assert!(
        away.is_some_and(|away| stood[away..].iter().any(|&x| x > DEPTH_M - 0.02)),
        "out of the dock first, and docked again: {stood:?}"
    );
    assert_eq!(
        failure.unwrap().phase,
        TransferPhase::Before,
        "the equipment stops answering there again, and nothing moved"
    );
    drill.await_state(1, "backed out", |s| {
        s.x < 0.05 && s.executing_task.is_none()
    });
}
