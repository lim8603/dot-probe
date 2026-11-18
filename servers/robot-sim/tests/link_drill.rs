//! The real `robot-sim-serve` binary, given a wireless field, fades a robot's link
//! out where the field is weak: a robot driving its lane through a stretch of racks
//! loses its fleet's broker without the connection closing, finds that only by its
//! own keep-alive, raises its link alarm, drives on, and is back on the link past
//! the racks, the fleet hearing the alarm then and the alarm lowered after. See
//! ADR-110.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]` functions but
// not the fixture helpers they call, and a panic in setup is this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use std::process::{Command, Stdio};

use probe_fleet_interface::RobotStateUpdated;
use probe_fleet_interface::handover::BundleNotice;
use probe_fleet_interface::types::TaskSpec;
use probe_world::{LAYOUT_FORMAT, LAYOUT_FRAME, LayoutBundle, LayoutLink, LayoutNode};
use uuid::Uuid;

use crate::common::{Seat, Simulator, broker, handed, serve_layout};

const MODEL: &str = include_str!("../../../deploy/robot-sim/dev-amr.toml");
const SIGNAL: &str = include_str!("../../../deploy/robot-sim/signal-drill.toml");

/// The lane the signal file is laid for: along y = 0 from x = 0 to x = 26, the
/// racks over x = 11 to 19 crossed on a link held to 0.5 m/s, so the robot spends
/// longer in them than its keep-alive takes to find the link gone.
fn layout() -> (BundleNotice, Vec<u8>) {
    let node = |id: &str, x: f64| LayoutNode {
        id: id.into(),
        x,
        y: 0.0,
        theta: 0.0,
        z: None,
        constraints: Vec::new(),
        service_point: false,
        enabled: true,
        arrival_radius: None,
    };
    let link = |from: &str, to: &str, speed_limit: Option<f64>| LayoutLink {
        trajectory: None,
        id: format!("{from}-{to}"),
        from: from.into(),
        to: to.into(),
        speed_limit,
        cost: None,
        drive: None,
        enabled: true,
    };
    handed(&LayoutBundle {
        format: LAYOUT_FORMAT.into(),
        map: "f1".into(),
        frame: LAYOUT_FRAME.into(),
        nodes: vec![
            node("N0", 0.0),
            node("N1", 10.0),
            node("N2", 20.0),
            node("N3", 26.0),
        ],
        links: vec![
            link("N0", "N1", None),
            link("N1", "N2", Some(0.5)),
            link("N2", "N3", None),
        ],
        node_arrival_radius: probe_world::DEFAULT_NODE_ARRIVAL_RADIUS_M,
    })
}

fn link_lost(state: &RobotStateUpdated) -> bool {
    state.alarms.iter().any(|a| a.code == "FLEET_LINK_LOST")
}

#[test]
fn a_robot_driving_through_a_weak_spot_loses_its_link_quietly_and_is_back_past_it() {
    let port = broker();
    let dir = std::env::temp_dir().join(format!("robot-sim-link-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let id = Uuid::new_v4();
    std::fs::write(dir.join("amr.toml"), MODEL).unwrap();
    std::fs::write(dir.join("signal.toml"), SIGNAL).unwrap();
    std::fs::write(
        dir.join("roster.toml"),
        format!(
            "data_dir = \"data\"\n[fleet]\nbrokers = [\"127.0.0.1:{port}\"]\n\
             [[robots]]\nid = \"{id}\"\nmodel = \"amr.toml\"\nstart = {{ x = 0.0, y = 0.0 }}\n"
        ),
    )
    .unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_robot-sim-serve"))
        .arg("--roster")
        .arg(dir.join("roster.toml"))
        .arg("--signal")
        .arg(dir.join("signal.toml"))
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
    let mut seat = Seat::hand_over(port, id, &on, files, &mut simulator);
    seat.await_state(&mut simulator, "linked, with no link alarm", |s| {
        s.x.abs() < 1e-6 && !link_lost(s)
    });

    let route = ["N0", "N1", "N2", "N3"].map(String::from).to_vec();
    let task = seat
        .work_on(&TaskSpec::new(Uuid::new_v4(), "navigate").with_route(route, seat.layout.clone()));
    let mut heard_lost_at = None;
    let mut quiet_from = None;
    let mut last_x = 0.0;
    let done = seat
        .ended(&mut simulator, task, |state| {
            if link_lost(state) && heard_lost_at.is_none() {
                heard_lost_at = Some(state.x);
                quiet_from = Some(last_x);
            }
            last_x = state.x;
        })
        .expect("the robot drives its lane to the end");

    let heard_at = heard_lost_at.expect("the fleet heard the link alarm once the robot was back");
    let quiet = quiet_from.unwrap();
    assert!(
        (10.0..=19.0).contains(&quiet),
        "the last frame before the silence came from by the racks: x = {quiet}"
    );
    assert!(
        heard_at >= 19.0,
        "the alarm was heard only once past the racks: x = {heard_at}"
    );
    assert!((done.x - 26.0).abs() < 0.5, "the lane driven to its end");
    seat.await_state(&mut simulator, "with the link alarm lowered", |s| {
        !link_lost(s)
    });
}
