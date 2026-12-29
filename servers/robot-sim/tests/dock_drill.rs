//! The dock drill: the real `robot-sim-serve` runs robots whose work at a port ends with
//! them in the dock, a person resets each at its panel, and the fleet gives them their next
//! work there. One whose payload came aboard drives out to go on; one whose payload stayed
//! at the port comes out by itself and does its pick over; one whose payload stopped part
//! way finishes the transfer from there. See ADR-085. Robots with a reader read what they
//! pick up on the way out, whatever goes wrong with the reader. See ADR-115.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]` functions but
// not the fixture helpers they call, and a panic in setup is this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;
#[path = "common/entrance.rs"]
mod entrance;

use std::fmt::Write as _;

use probe_fleet_interface::equipment::{
    ContactOffset, EquipmentStep, HandshakeCause, HandshakeFailure, TransferDirection,
    TransferPhase,
};
use probe_fleet_interface::handover::{BundleNotice, features};
use probe_fleet_interface::types::{AdapterAck, Interrupt, LoadAboard, TaskSpec};
use probe_fleet_interface::{
    EMERGENCY_STOP, FleetInterfacePort, HANDSHAKE, RobotModeState, RobotRunState,
    RobotStateUpdated, RobotTaskEvent, ScanMoment, ScanReport, ScanRequest, ScanSource,
};
use probe_world::protocol::{PinnedProtocol, ProtocolBody, StageAction};
use probe_world::{
    LAYOUT_FORMAT, LAYOUT_FRAME, LayoutBundle, LayoutLink, LayoutNode, LinkDrive, node_constraint,
};
use uuid::Uuid;

use crate::common::{Seat, Simulator, broker, handed, serve_layout};
use crate::entrance::Entrance;

const MODEL: &str = include_str!("../../../deploy/robot-sim/dev-amr.toml");
const FORK: &str = include_str!("../../../deploy/robot-sim/dev-fork.toml");
const SEED: &str = probe_world::seeded::SOLUTION_MIGRATIONS;
/// How long each stage the equipment answers may take, in s: short, so a stage it never
/// answers ends within seconds.
const STAGE_S: u32 = 5;
/// The ports' load surface above the floor at the contact node, in mm, for a fork.
const SURFACE_MM: i32 = 600;
/// How deep each dock lies past its entry node, in m.
const DEPTH_M: f64 = 0.6;

fn lane_y(robot: usize) -> f64 {
    f64::from(u32::try_from(robot).unwrap()) * 5.0
}

fn entry(robot: usize) -> String {
    format!("E{robot}")
}

fn contact(robot: usize) -> String {
    format!("C{robot}")
}

/// The docks of `robots` robots, driven into forward and backed out of.
fn layout(robots: usize) -> (BundleNotice, Vec<u8>) {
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
    let robots = 0..robots;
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

/// The standard protocol of a pick or a drop as seeded, each stage but the drives held to
/// [`STAGE_S`]; its equipment takes up a transfer that stopped part way.
fn transfer_body(direction: TransferDirection) -> ProtocolBody {
    let name = match direction {
        TransferDirection::Receive => "Probe standard transfer IR",
        TransferDirection::Deliver => "Probe standard load IR",
    };
    let mut body = probe_world::protocol::seeded_body(SEED, name).expect("the seeded body");
    for stage in &mut body.stages {
        if !matches!(stage.action, Some(StageAction::Dock | StageAction::Undock)) {
            stage.timeout_s = STAGE_S;
        }
    }
    body.finish_midway = true;
    body
}

/// A pick at `robot`'s port by `route`.
fn pick(seat: &Seat, robot: usize, route: &[String]) -> TaskSpec {
    transfer(seat, robot, route, TransferDirection::Receive, false)
}

/// A pick or drop at `robot`'s port by `route`, to finish from `midway` or not.
fn transfer(
    seat: &Seat,
    robot: usize,
    route: &[String],
    direction: TransferDirection,
    midway: bool,
) -> TaskSpec {
    let kind = match direction {
        TransferDirection::Receive => "pick",
        TransferDirection::Deliver => "drop",
    };
    TaskSpec::new(Uuid::new_v4(), kind)
        .with_equipment(EquipmentStep {
            slot: None,
            midway,
            already_docked: false,
            equipment_id: "stocker-1".into(),
            port: "A1".into(),
            contact_node: contact(robot),
            level: None,
            contact_offset: None,
            dock_tolerance: None,
            direction: Some(direction),
            protocol: Some(PinnedProtocol::new(
                "p-1".into(),
                2,
                "RF".into(),
                false,
                transfer_body(direction),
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
    /// A robot for each of `ports`, the scenario its port's equipment behaves by. Each robot
    /// has a dock of its own, 5 m along y from the one before.
    fn start(ports: &[&str]) -> Self {
        Self::start_as(MODEL, ports)
    }

    /// [`Drill::start`] with robots of `model`.
    fn start_as(model: &str, ports: &[&str]) -> Self {
        let port = broker();
        let dir = std::env::temp_dir().join(format!("robot-sim-docks-{}", Uuid::new_v4()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut roster =
            format!("data_dir = \"data\"\n[fleet]\nbrokers = [\"127.0.0.1:{port}\"]\n");
        let ids: Vec<Uuid> = ports.iter().map(|_| Uuid::new_v4()).collect();
        for (robot, (id, scenario)) in ids.iter().zip(ports).enumerate() {
            let model = model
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
        let (on, bytes) = layout(ports.len());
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

    /// `robot` drives out of its dock with the payload aboard.
    fn drives_out_laden(&mut self, robot: usize) {
        let out = TaskSpec::new(Uuid::new_v4(), "navigate").with_route(
            vec![contact(robot), entry(robot)],
            self.seats[robot].layout.clone(),
        );
        let out = self.give(robot, &out);
        let done = self.seats[robot]
            .ended(&mut self.simulator, out, |_| {})
            .expect("the robot drives out with the payload");
        assert!(done.x.abs() < 0.05, "at the entry node: {}", done.x);
        assert_eq!(done.load, Some(true));
    }

    /// `robot`, both sensors seeing its payload, refuses to drive out of its dock and says
    /// why until a person resets it.
    fn stays_in_the_dock(&mut self, robot: usize) {
        let out = TaskSpec::new(Uuid::new_v4(), "navigate").with_route(
            vec![contact(robot), entry(robot)],
            self.seats[robot].layout.clone(),
        );
        let answer = self.seats[robot].fleet.dispatch(&out).unwrap();
        assert!(matches!(answer, AdapterAck::Rejected { .. }), "{answer:?}");
        self.reset(robot, "TRANSFER_LOAD_MISMATCH");
    }

    /// `task` at `robot`'s port stops with the payload part way: with a person's reset the
    /// robot finishes it from where it stands, and ends at the entry node `laden` or not.
    fn finishes_from_midway(&mut self, robot: usize, task: Uuid, direction: TransferDirection) {
        let (error, failure) = self.failed(robot, task);
        assert_eq!(error, HANDSHAKE, "{direction:?}");
        assert_eq!(failure.unwrap().phase, TransferPhase::During);
        self.reset(robot, "PIO_TRANSFER_FAULT");
        let laden = direction == TransferDirection::Receive;
        if laden {
            self.stays_in_the_dock(robot);
        }
        let seat = &self.seats[robot];
        let finish = transfer(seat, robot, &[contact(robot)], direction, true);
        let finish = self.give(robot, &finish);
        let mut stood = Vec::new();
        let done = self.seats[robot]
            .ended(&mut self.simulator, finish, |s| stood.push(s.x))
            .unwrap_or_else(|event| panic!("{direction:?} finished from midway: {event:?}"));
        assert!(done.x.abs() < 0.05, "at the entry node: {}", done.x);
        assert_eq!(done.load, Some(laden), "{direction:?}");
        let went_back = |pair: &[f64]| pair[1] > pair[0] + 0.01;
        assert!(
            !stood.windows(2).any(went_back),
            "it only drives out: {stood:?}"
        );
    }
}

#[test]
fn a_robot_whose_work_ended_in_the_dock_goes_on_from_there_after_a_reset() {
    // The payload is aboard as the first one's equipment raises its error; the second one's
    // stops answering once the robot stands docked; the third one's raises its error once
    // the payload has arrived.
    let mut drill = Drill::start(&["error:6", "stall:4", "error:7"]);
    let first: Vec<Uuid> = (0..3)
        .map(|robot| {
            let task = pick(&drill.seats[robot], robot, &[entry(robot), contact(robot)]);
            drill.give(robot, &task)
        })
        .collect();

    // Stopped by its fleet as it stands docked: first of all, as it backs out by itself
    // once the stage it waits in times out, while the others stand until a person comes.
    let docked = |s: &RobotStateUpdated| s.x > DEPTH_M - 0.02;
    drill.await_state(1, "docked", docked);
    let stopped = drill.seats[1].fleet.interrupt(&Interrupt::EmergencyStop);
    stopped.unwrap();
    assert_eq!(drill.failed(1, first[1]).0, EMERGENCY_STOP);

    // The payload came aboard: with the reset the robot drives out of the dock to go on.
    let (error, failure) = drill.failed(0, first[0]);
    assert_eq!(error, HANDSHAKE);
    assert_eq!(failure.unwrap().phase, TransferPhase::During);
    drill.reset(0, "PIO_TRANSFER_FAULT");
    drill.drives_out_laden(0);

    // It says it stands there after the transfer too, and drives out with the reset.
    let (error, failure) = drill.failed(2, first[2]);
    assert_eq!(error, HANDSHAKE);
    assert_eq!(failure.unwrap().phase, TransferPhase::After);
    drill.reset(2, "PIO_HALTED_IN_DOCK");
    drill.drives_out_laden(2);

    // The one its fleet stopped, the payload still at the port.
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

/// The payload stops part way on the pick, and again on the drop of what it took.
#[test]
fn a_robot_finishes_a_transfer_from_midway_after_a_reset() {
    let mut drill = Drill::start(&["midway"]);
    let announced = &drill.seats[0].features;
    assert!(announced.iter().any(|f| f == features::TRANSFER_MIDWAY));
    for direction in [TransferDirection::Receive, TransferDirection::Deliver] {
        let route = [entry(0), contact(0)];
        let work = transfer(&drill.seats[0], 0, &route, direction, false);
        let work = drill.give(0, &work);
        drill.finishes_from_midway(0, work, direction);
    }
}

/// A fork whose payload stopped part way still knows so after work there that could not
/// begin: it drives nowhere, and finishes the transfer once it is told the port's height.
#[test]
fn work_that_cannot_begin_leaves_the_robot_knowing_of_the_payload_between() {
    let mut drill = Drill::start_as(FORK, &["midway"]);
    let at = |route: &[String], seat: &Seat, midway: bool, height: Option<i32>| {
        let mut work = transfer(seat, 0, route, TransferDirection::Receive, midway);
        let step = work.equipment.as_mut().unwrap();
        step.contact_offset = height.map(|z_mm| ContactOffset {
            x_mm: 0,
            y_mm: 0,
            z_mm,
        });
        work
    };
    let pick = at(
        &[entry(0), contact(0)],
        &drill.seats[0],
        false,
        Some(SURFACE_MM),
    );
    let pick = drill.give(0, &pick);
    assert_eq!(drill.failed(0, pick).0, HANDSHAKE);
    drill.reset(0, "PIO_TRANSFER_FAULT");

    let heightless = at(&[contact(0)], &drill.seats[0], true, None);
    let heightless = drill.give(0, &heightless);
    let (error, failure) = drill.failed(0, heightless);
    assert!(failure.is_none(), "it never began: {error}");
    drill.stays_in_the_dock(0);

    let finish = at(&[contact(0)], &drill.seats[0], true, Some(SURFACE_MM));
    let finish = drill.give(0, &finish);
    let done = drill.seats[0]
        .ended(&mut drill.simulator, finish, |_| {})
        .expect("finished from midway");
    assert_eq!(done.load, Some(true));
}

/// A fork that senses no load, stopped as it lifted at a rack that trades no signals: given
/// its pick again it comes out of the dock only once the fleet says where the payload is.
#[test]
fn a_robot_that_senses_no_load_does_its_pick_over_on_the_fleets_word() {
    // Slow enough a lift, 80 mm in 16 s, to be stopped on its way however busy the host.
    let model = FORK
        .replace("load_sensor = true", "load_sensor = false")
        .replace("rate_m_s = 0.5", "rate_m_s = 0.005");
    let mut drill = Drill::start_as(&model, &["normal"]);
    let body = probe_world::protocol::seeded_body(SEED, "Probe standard signal-less transfer");
    let rack = PinnedProtocol::new("p-2".into(), 1, "NONE".into(), false, body.unwrap());
    let pick = |seat: &Seat, route: &[String], load: LoadAboard| {
        let mut work = pick(seat, 0, route);
        let step = work.equipment.as_mut().unwrap();
        step.protocol = Some(rack.clone());
        step.comm_id = None;
        step.contact_offset = Some(ContactOffset {
            x_mm: 0,
            y_mm: 0,
            z_mm: 120,
        });
        work.load = load;
        work
    };

    let first = pick(&drill.seats[0], &[entry(0), contact(0)], LoadAboard::Empty);
    let first = drill.give(0, &first);
    drill.await_state(0, "standing docked", |s| {
        s.x > DEPTH_M - 0.02 && s.velocity.abs() < 0.001
    });
    std::thread::sleep(std::time::Duration::from_millis(3_500));
    let stopped = drill.seats[0].fleet.interrupt(&Interrupt::EmergencyStop);
    stopped.unwrap();
    assert_eq!(drill.failed(0, first).0, EMERGENCY_STOP);
    drill.reset(0, "TRANSFER_LOAD_MISMATCH");

    let unsaid = pick(&drill.seats[0], &[contact(0)], LoadAboard::Unknown);
    let unsaid = drill.give(0, &unsaid);
    let (error, failure) = drill.failed(0, unsaid);
    assert_eq!(error, HANDSHAKE);
    let failure = failure.unwrap();
    assert_eq!(failure.phase, TransferPhase::During);
    assert_eq!(failure.cause, Some(HandshakeCause::LoadMismatch));
    let stands = drill.await_state(0, "off its task", |s| s.executing_task.is_none());
    assert!(stands.x > DEPTH_M - 0.02, "in the dock: {}", stands.x);
    drill.reset(0, "TRANSFER_LOAD_MISMATCH");

    let said = pick(&drill.seats[0], &[contact(0)], LoadAboard::Empty);
    let said = drill.give(0, &said);
    let done = drill.seats[0]
        .ended(&mut drill.simulator, said, |_| {})
        .expect("done over");
    assert!(done.x.abs() < 0.05, "at the entry node: {}", done.x);
}

/// A pick at `robot`'s port, its second try, that asks for the payload's bar code to be
/// read in three reads.
fn read_pick(seat: &Seat, robot: usize) -> TaskSpec {
    let mut pick = pick(seat, robot, &[entry(robot), contact(robot)]);
    pick.attempt = 2;
    pick.scan = Some(ScanRequest {
        sources: vec![ScanSource::Barcode],
        tries: 3,
    });
    pick
}

/// Robots with a reader for each of `causes`, what stands on it once they have started: a
/// cause's name and parameters. A device that has yet to answer for the first time is
/// waited for, not silent.
fn reading(causes: &[Option<(&str, &str)>]) -> Drill {
    reading_at(&vec!["normal"; causes.len()], causes)
}

/// [`reading`], each robot's port behaving by the scenario of `ports`.
fn reading_at(ports: &[&str], causes: &[Option<(&str, &str)>]) -> Drill {
    let model = MODEL.replace(
        "[attachment]",
        "[[devices]]\nid = \"reader\"\ntype = \"virtual_identifier_reader\"\n\n[attachment]",
    );
    let mut drill = Drill::start_as(&model, ports);
    for (robot, cause) in causes.iter().enumerate() {
        drill.await_state(robot, "started up", |s| s.run_state == RobotRunState::Idle);
        let announced = &drill.seats[robot].features;
        assert!(announced.iter().any(|f| f == features::PAYLOAD_SCAN));
        if let Some((name, params)) = cause {
            let path = format!("/robots/{}/causes/{name}", drill.seats[robot].id);
            let (status, body) = drill.entrance.call("PUT", &path, params).unwrap();
            assert!((200..300).contains(&status), "{status} {body}");
        }
    }
    drill
}

/// A pick ends done with what the reader made of the payload, read or not, which every
/// frame carries until the next dispatch. One read at once is told before the robot is
/// out of its dock.
#[test]
fn a_pick_is_done_with_what_was_read_of_its_payload() {
    let causes = [
        None,
        Some(("scan_unreadable", r#"{"times":2}"#)),
        Some(("scan_other_id", r#"{"id":"C-9"}"#)),
        Some(("scan_unreadable", "{}")),
    ];
    let read = [
        (Some("stocker-1/A1"), 1),
        (Some("stocker-1/A1"), 3),
        (Some("C-9"), 1),
        (None, 3),
    ];
    let mut drill = reading(&causes);
    let picks: Vec<Uuid> = (0..causes.len())
        .map(|robot| {
            let task = read_pick(&drill.seats[robot], robot);
            drill.give(robot, &task)
        })
        .collect();
    for (robot, (id, tries)) in read.into_iter().enumerate() {
        let mut told_at = None;
        let done = drill.seats[robot]
            .ended(&mut drill.simulator, picks[robot], |s| {
                told_at = told_at.or(s.last_scan.as_ref().map(|_| s.x));
            })
            .unwrap_or_else(|event| {
                panic!("robot {robot}: a pick is done all the same: {event:?}")
            });
        assert_eq!(done.load, Some(true));
        if robot == 0 {
            assert!(told_at.is_some_and(|x| x > DEPTH_M / 2.0), "{told_at:?}");
        }
        let report = ScanReport {
            task_id: picks[robot],
            attempt: 2,
            slot: None,
            id: id.map(str::to_owned),
            source: id.map(|_| ScanSource::Barcode),
            tries,
            moment: ScanMoment::Seated,
        };
        assert_eq!(done.last_scan, Some(report.clone()), "robot {robot}");
        drill.await_state(robot, "that carries it on", |s| {
            s.last_scan.as_ref() == Some(&report)
        });
    }

    let route = [entry(0), contact(0)];
    let drop = transfer(
        &drill.seats[0],
        0,
        &route,
        TransferDirection::Deliver,
        false,
    );
    let drop = drill.give(0, &drop);
    let dropped = drill.seats[0]
        .ended(&mut drill.simulator, drop, |_| {})
        .expect("the drop");
    assert_eq!(dropped.last_scan, None, "a drop reads nothing");
}

/// The equipment is held until the robot is out of its dock: a robot whose reader does
/// not answer drives out all the same, and its pick ends in its time.
#[test]
fn a_reader_that_does_not_answer_holds_neither_the_dock_nor_the_pick() {
    let mut drill = reading(&[Some(("device_silent", r#"{"device":"reader"}"#))]);
    let silent = |s: &RobotStateUpdated| {
        s.alarms
            .iter()
            .any(|a| a.code == "IDENTIFIER_READER_COMM_LOSS")
    };
    drill.await_state(0, "with its reader silent", silent);
    let mut task = read_pick(&drill.seats[0], 0);
    // Long enough for the handshake to end well before the reading does.
    task.scan.as_mut().unwrap().tries = 8;
    let pick = drill.give(0, &task);
    let (mut docked, mut out_reading) = (false, false);
    let done = drill.seats[0]
        .ended(&mut drill.simulator, pick, |s| {
            docked |= s.x > DEPTH_M - 0.05;
            out_reading |=
                docked && s.x < 0.05 && s.executing_task == Some(pick) && s.last_scan.is_none();
        })
        .expect("the pick is done");
    assert!(out_reading, "out of the dock while it reads");
    let report = done.last_scan.expect("what became of the reading");
    assert_eq!((report.id, report.tries), (None, 8));
}

/// A pick that ends otherwise than done as its payload is being read says so at once, with
/// no reading: its equipment's error once the payload has arrived, and the fleet's
/// emergency stop once the robot is out of the dock.
#[test]
fn a_pick_that_fails_while_it_reads_says_nothing_of_the_payload() {
    let silent = Some(("device_silent", r#"{"device":"reader"}"#));
    let mut drill = reading_at(&["error:7", "normal"], &[silent, silent]);
    let picks: Vec<Uuid> = (0..2)
        .map(|robot| {
            let shows = |s: &RobotStateUpdated| {
                s.alarms
                    .iter()
                    .any(|a| a.code == "IDENTIFIER_READER_COMM_LOSS")
            };
            drill.await_state(robot, "with its reader silent", shows);
            let mut task = read_pick(&drill.seats[robot], robot);
            // Long enough for either end to come well before the reading's.
            task.scan.as_mut().unwrap().tries = 20;
            drill.give(robot, &task)
        })
        .collect();

    let (error, failure) = drill.failed(0, picks[0]);
    assert_eq!(error, HANDSHAKE);
    assert_eq!(failure.unwrap().phase, TransferPhase::After);

    drill.await_state(1, "out of the dock and reading", |s| {
        s.x < 0.02 && s.executing_task == Some(picks[1]) && s.load == Some(true)
    });
    let stopped = drill.seats[1].fleet.interrupt(&Interrupt::EmergencyStop);
    stopped.unwrap();
    assert_eq!(drill.failed(1, picks[1]).0, EMERGENCY_STOP);

    for robot in [0, 1] {
        let ended = drill.await_state(robot, "off its task", |s| s.executing_task.is_none());
        assert_eq!((ended.last_scan, ended.load), (None, Some(true)), "{robot}");
    }
}

/// A pick that asks for no reading ends without one, and a robot without a reader does
/// not announce that it reads.
#[test]
fn nothing_is_read_unasked() {
    let mut drill = reading(&[None]);
    let route = [entry(0), contact(0)];
    let pick = pick(&drill.seats[0], 0, &route);
    let pick = drill.give(0, &pick);
    let done = drill.seats[0]
        .ended(&mut drill.simulator, pick, |_| {})
        .expect("the pick");
    assert_eq!(done.last_scan, None);
    drop(drill);

    let drill = Drill::start(&["normal"]);
    let announced = &drill.seats[0].features;
    assert!(!announced.iter().any(|f| f == features::PAYLOAD_SCAN));
}

/// A person drives a robot whose payload may hang between it and the port out of the dock:
/// what hung there is theirs to have seen to, and the robot drives on from wherever they
/// leave it, be it as near the port as the next dock of a row.
#[test]
fn a_robot_a_person_drove_out_of_the_dock_drives_on_from_where_they_leave_it() {
    let model = MODEL.replace(
        "[attachment]",
        "[[devices]]\nid = \"key\"\ntype = \"virtual_operating_switch\"\n\n[attachment]",
    );
    let mut drill = Drill::start_as(&model, &["midway"]);
    let work = pick(&drill.seats[0], 0, &[entry(0), contact(0)]);
    let work = drill.give(0, &work);
    assert_eq!(drill.failed(0, work).0, HANDSHAKE);
    drill.reset(0, "PIO_TRANSFER_FAULT");
    drill.stays_in_the_dock(0);

    let robot = format!("/robots/{}", drill.seats[0].id);
    let call = |drill: &Drill, method: &str, path: &str, body: &str| {
        let path = format!("{robot}/{path}");
        let (status, body) = drill.entrance.call(method, &path, body).unwrap();
        assert!((200..300).contains(&status), "{path}: {status} {body}");
    };
    let key = "causes/switch_position";
    call(&drill, "PUT", key, r#"{"position":"manual"}"#);
    let manual = |s: &RobotStateUpdated| s.mode == RobotModeState::Manual;
    drill.await_state(0, "on manual", manual);
    call(
        &drill,
        "POST",
        "drive_by_hand",
        r#"{"x":0.0,"y":0.0,"theta":0.0}"#,
    );
    let back = format!(r#"{{"x":{DEPTH_M},"y":0.0,"theta":0.0}}"#);
    call(&drill, "POST", "drive_by_hand", &back);
    call(&drill, "DELETE", key, "");
    drill.await_state(0, "on automatic", |s| !manual(s));

    drill.drives_out_laden(0);
}

/// A person moves a fork's lift by hand with its key turned to manual, and is told where it
/// stood; on automatic it is not theirs.
#[test]
fn a_person_moves_a_lift_with_the_key_on_manual_only() {
    let model = FORK.replace(
        "[attachment]",
        "[[devices]]\nid = \"key\"\ntype = \"virtual_operating_switch\"\n\n[attachment]",
    );
    let mut drill = Drill::start_as(&model, &["normal"]);
    let robot = format!("/robots/{}", drill.seats[0].id);
    let call = |drill: &Drill, method: &str, what: &str, body: &str| {
        let path = format!("{robot}/{what}");
        drill.entrance.call(method, &path, body).expect("an answer")
    };
    let lift = r#"{"height_mm":300}"#;
    assert_eq!(call(&drill, "POST", "move_lift", lift).0, 409, "automatic");
    let key = r#"{"position":"manual"}"#;
    let turned = call(&drill, "PUT", "causes/switch_position", key);
    assert_eq!(turned.0, 204, "{turned:?}");
    drill.await_state(0, "on manual", |s| s.mode == RobotModeState::Manual);
    let first = call(&drill, "POST", "move_lift", lift);
    assert_eq!(first, (200, r#"{"stood_mm":0}"#.to_owned()));
    let (status, back) = call(&drill, "POST", "move_lift", r#"{"height_mm":0}"#);
    let stood: serde_json::Value = serde_json::from_str(&back).unwrap();
    let stood = stood["stood_mm"].as_i64().unwrap();
    assert!(status == 200 && (stood - 300).abs() <= 5, "{back}");
}
