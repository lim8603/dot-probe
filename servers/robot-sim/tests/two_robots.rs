//! The real `robot-sim-serve` binary runs two robots from one roster, each linked to
//! the fleet as the robot server's own robot is: each starts where the roster puts
//! it, keeps its data in its own folder, and carries out the fleet's work at
//! equipment that behaves as its own model says — one transfer goes through, the
//! other's equipment raises its error before anything moves. Each works its port
//! through a dock the layout the fleet hands over draws.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]` functions but
// not the fixture helpers they call, and a panic in setup is this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use std::process::{Command, Stdio};

use probe_fleet_interface::equipment::{
    EquipmentStep, HandshakeCause, PayloadHolder, TransferDirection, TransferPhase,
};
use probe_fleet_interface::handover::BundleNotice;
use probe_fleet_interface::types::TaskSpec;
use probe_fleet_interface::{HANDSHAKE, RobotTaskEvent};
use probe_world::protocol::{PinnedProtocol, ProtocolBody};
use probe_world::{
    LAYOUT_FORMAT, LAYOUT_FRAME, LayoutBundle, LayoutLink, LayoutNode, LinkDrive, node_constraint,
};
use uuid::Uuid;

use crate::common::{Seat, Simulator, broker, handed, serve_layout};

const MODEL: &str = include_str!("../../../deploy/robot-sim/dev-amr.toml");
const SEED: &str = probe_world::seeded::SOLUTION_MIGRATIONS;

/// The standard transfer protocol, as seeded.
fn transfer_body() -> ProtocolBody {
    probe_world::protocol::seeded_body(SEED, "Probe standard transfer IR")
        .expect("the seeded transfer body")
}

/// A pick at a port worked from the dock at `contact`.
fn pick_at(contact: &str) -> EquipmentStep {
    EquipmentStep {
        slot: None,
        midway: false,
        already_docked: false,
        equipment_id: "stocker-1".into(),
        port: "A1".into(),
        contact_node: contact.into(),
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
    }
}

/// The layout the fleet hands over: a dock 0.6 m ahead of each robot's start, `N1`
/// entered from `N0` at the origin and `M1` from `M0` 5 m along y, each driven into
/// forward and backed out of; its notice, without the address to fetch it at, and
/// bytes.
fn layout() -> (BundleNotice, Vec<u8>) {
    let node = |id: &str, x: f64, y: f64, constraints: Vec<String>| LayoutNode {
        id: id.into(),
        x,
        y,
        theta: 0.0,
        z: None,
        constraints,
        service_point: false,
        enabled: true,
        arrival_radius: None,
    };
    let dock = || {
        vec![
            node_constraint::DOCK.to_owned(),
            node_constraint::NO_ROTATION.to_owned(),
        ]
    };
    let link = |from: &str, to: &str, orientation: f64| LayoutLink {
        trajectory: None,
        id: format!("{from}-{to}"),
        from: from.into(),
        to: to.into(),
        speed_limit: None,
        cost: None,
        drive: Some(LinkDrive {
            orientation,
            precise: true,
            ..LinkDrive::default()
        }),
        enabled: true,
    };
    let back = std::f64::consts::PI;
    handed(&LayoutBundle {
        format: LAYOUT_FORMAT.into(),
        map: "f1".into(),
        frame: LAYOUT_FRAME.into(),
        nodes: vec![
            node("N0", 0.0, 0.0, Vec::new()),
            node("N1", 0.6, 0.0, dock()),
            node("M0", 0.0, 5.0, Vec::new()),
            node("M1", 0.6, 5.0, dock()),
        ],
        links: vec![
            link("N0", "N1", 0.0),
            link("N1", "N0", back),
            link("M0", "M1", 0.0),
            link("M1", "M0", back),
        ],
        node_arrival_radius: probe_world::DEFAULT_NODE_ARRIVAL_RADIUS_M,
    })
}

/// A pick at `step`, worked from where the robot stands.
fn pick(seat: &Seat, step: EquipmentStep) -> TaskSpec {
    TaskSpec::new(Uuid::new_v4(), "pick")
        .with_equipment(step)
        .with_route(Vec::new(), seat.layout.clone())
}

#[test]
fn one_simulator_runs_each_robot_of_its_roster_as_the_roster_says() {
    let port = broker();
    let dir = std::env::temp_dir().join(format!("robot-sim-two-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());

    std::fs::write(dir.join("normal.toml"), MODEL).unwrap();
    let failing = MODEL.replace("scenario = \"normal\"", "scenario = \"error:4\"");
    assert_ne!(failing, MODEL, "the model's equipment scenario");
    std::fs::write(dir.join("error4.toml"), failing).unwrap();
    // A dock marker and kept work from an earlier run, which the simulator does not
    // believe: the work, a task this run's fleet never gave as finished, is the state
    // frame's `completed_tasks` (field 7) holding one id.
    std::fs::create_dir_all(dir.join("data").join(a.to_string())).unwrap();
    std::fs::write(dir.join("data").join(a.to_string()).join("docked"), b"").unwrap();
    let stale = Uuid::new_v4().to_string();
    let mut kept = vec![0x3a, 0x24];
    kept.extend_from_slice(stale.as_bytes());
    std::fs::write(
        dir.join("data").join(a.to_string()).join("frontier.pb"),
        kept,
    )
    .unwrap();
    std::fs::write(
        dir.join("roster.toml"),
        format!(
            r#"
data_dir = "data"
[fleet]
brokers = ["127.0.0.1:{port}"]
[[robots]]
id = "{a}"
model = "normal.toml"
start = {{ x = 0.0, y = 0.0 }}
[[robots]]
id = "{b}"
model = "error4.toml"
start = {{ x = 0.0, y = 5.0 }}
"#
        ),
    )
    .unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_robot-sim-serve"))
        .arg("--roster")
        .arg(dir.join("roster.toml"))
        // No entrance for causes: this test has none to put.
        .env("ROBOT_SIM_HTTP_ADDR", "off")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("start robot-sim-serve");
    let mut simulator = Simulator {
        child,
        dir: dir.clone(),
    };

    let (on, bytes) = layout();
    let files = serve_layout(bytes);
    let mut seat_a = Seat::hand_over(port, a, &on, files, &mut simulator);
    let mut seat_b = Seat::hand_over(port, b, &on, files, &mut simulator);
    seat_b.await_state(&mut simulator, "at its roster's start", |s| {
        s.x.abs() < 1e-6 && (s.y - 5.0).abs() < 1e-6
    });
    for id in [a, b] {
        assert!(
            dir.join("data").join(id.to_string()).is_dir(),
            "robot {id} keeps its data in its own folder"
        );
    }
    assert!(
        !dir.join("data").join(a.to_string()).join("docked").exists(),
        "the last run's dock marker is forgotten"
    );
    let kept =
        std::fs::read(dir.join("data").join(a.to_string()).join("frontier.pb")).unwrap_or_default();
    assert!(
        !kept.windows(stale.len()).any(|w| w == stale.as_bytes()),
        "the last run's kept work is forgotten"
    );

    // Both robots work at once, each at its own equipment.
    let pick_a = seat_a.work_on(&pick(&seat_a, pick_at("N1")));
    let pick_b = seat_b.work_on(&pick(&seat_b, pick_at("M1")));

    let picked = seat_a
        .ended(&mut simulator, pick_a, |_| {})
        .expect("robot a's pick is done");
    assert_eq!(picked.load, Some(true), "the payload is on robot a");

    let Err(RobotTaskEvent::TaskFailed {
        error, handshake, ..
    }) = seat_b.ended(&mut simulator, pick_b, |_| {})
    else {
        panic!("robot b's equipment raises its error, so the pick fails");
    };
    assert_eq!(error, HANDSHAKE);
    let failure = handshake.expect("the handshake's failure rides with the ending");
    assert_eq!(
        (failure.phase, failure.cause, failure.payload),
        (
            TransferPhase::Before,
            Some(HandshakeCause::Interlock),
            PayloadHolder::Equipment
        ),
        "nothing moved"
    );
}
