//! The link against the fleet's own conduit adapter, through a broker in the
//! test process.

use std::collections::HashMap;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use chrono::FixedOffset;
use probe_fleet_interface::state::RobotModeState as FleetMode;
use probe_fleet_interface::types::Capabilities;
use probe_fleet_interface::{FleetInterfacePort, InitRobot, RobotStateUpdated};
use probe_fleet_interface_conduit::{CONTRACT_VERSION, MqttConduitAdapter, pb};
use probe_robot::types::Pose;
use probe_robot::{ActiveAlarms, AlarmTable, RobotModeState, RobotRunState};
use probe_runtime::control_thread::{DutySample, MotionSample};
use tokio::sync::watch;
use uuid::Uuid;

use super::{Brokers, RobotFeed, changed, spawn};
use crate::boot::Boot;
use crate::fleet_link::{Identity, Link};

/// Starts a plaintext MQTT broker on a free loopback port and returns the port.
fn broker() -> u16 {
    let port = {
        let sock = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        sock.local_addr().unwrap().port()
    };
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

fn await_state(
    states: &mpsc::Receiver<RobotStateUpdated>,
    what: &str,
    wanted: impl Fn(&RobotStateUpdated) -> bool,
) -> RobotStateUpdated {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        assert!(Instant::now() <= deadline, "no state {what} arrived");
        if let Ok(state) = states.recv_timeout(Duration::from_millis(200))
            && wanted(&state)
        {
            return state;
        }
    }
}

fn handover(robot_id: Uuid, boot_id: &str) -> InitRobot {
    InitRobot {
        robot_id,
        boot_id: boot_id.into(),
        fleet_epoch: "epoch-1".into(),
        reclaim: Vec::new(),
        layout_current: None,
        layout_next: None,
        emergency_stop: false,
        paused: false,
        fleet_clock_ms: 0,
        not_ready: Vec::new(),
        layout_generation: 0,
    }
}

#[test]
fn the_link_announces_reports_and_takes_its_handover_through_the_fleets_adapter() {
    let port = broker();
    let robot_id = Uuid::new_v4();
    let boot = Boot {
        id: Uuid::new_v4(),
        utc_offset: FixedOffset::east_opt(0).unwrap(),
    };
    let boot_id = boot.id.to_string();
    let link = Link::new(
        Identity {
            robot_id,
            model: "virtual-amr".into(),
            capabilities: vec!["navigation".into()],
        },
        boot,
        AlarmTable::catalog(),
    );
    let (_motion, motion) = watch::channel(MotionSample {
        pose: Pose::new(3.0, 4.0, 0.0),
        speed: 0.0,
    });
    let (_duty, duty) = watch::channel(DutySample {
        run: RobotRunState::Idle,
        mode: RobotModeState::Manual,
        localized: true,
        battery: Some(0.5),
        ..DutySample::START
    });
    let (_alarms, alarms) = watch::channel(ActiveAlarms::default());
    let runtime = tokio::runtime::Runtime::new().unwrap();
    {
        let _inside = runtime.enter();
        spawn(
            link,
            RobotFeed {
                motion,
                duty,
                alarms,
                transfer: None,
            },
            Brokers {
                addrs: vec![("127.0.0.1".to_owned(), port)],
                tls: None,
            },
        )
        .unwrap();
    }

    let mut fleet =
        MqttConduitAdapter::connect("127.0.0.1".to_owned(), port, robot_id, Capabilities::new())
            .unwrap();
    let states = fleet.subscribe_state();
    let announced = fleet
        .subscribe_announce()
        .expect("a conduit robot announces itself")
        .recv_timeout(Duration::from_secs(10))
        .expect("the robot's announcement");
    assert_eq!(announced.boot_id, boot_id);
    assert_eq!(announced.contract_version, CONTRACT_VERSION);
    assert_eq!(announced.model, "virtual-amr");

    let state = await_state(&states, "naming this boot", |s| {
        s.handover.boot_id.as_deref() == Some(boot_id.as_str())
    });
    assert_eq!(state.mode, FleetMode::Manual, "the mode as it is");
    assert!((state.battery - 0.5).abs() < 1e-9);
    assert!(state.localized);
    assert_eq!((state.x, state.y), (3.0, 4.0));
    assert!(state.handover.wall_clock_ms.is_some());
    assert_eq!(state.handover.utc_offset_s, Some(0));

    let _ = fleet.init(&handover(robot_id, "an-earlier-boot"));
    let until = Instant::now() + Duration::from_millis(300);
    while let Some(left) = until.checked_duration_since(Instant::now()) {
        if let Ok(state) = states.recv_timeout(left) {
            assert_ne!(
                state.handover.handover_boot_id.as_deref(),
                Some("an-earlier-boot")
            );
        }
    }
    let _ = fleet.init(&handover(robot_id, &boot_id));
    await_state(&states, "with this boot handed over", |s| {
        s.handover.handover_boot_id.as_deref() == Some(boot_id.as_str())
    });
}

#[test]
fn a_frame_is_new_when_what_the_robot_does_changes_not_where_it_stands() {
    let base = pb::RobotState {
        x: 1.0,
        battery: Some(0.5),
        wall_clock_ms: Some(1),
        mode: i32::from(pb::OperatingMode::Automatic),
        ..pb::RobotState::default()
    };
    let moved = pb::RobotState {
        x: 2.0,
        theta: 1.0,
        battery: Some(0.49),
        wall_clock_ms: Some(2),
        ..base.clone()
    };
    assert!(!changed(&base, &moved), "the heartbeat carries those");
    for now in [
        pb::RobotState {
            mode: i32::from(pb::OperatingMode::Manual),
            ..base.clone()
        },
        pb::RobotState {
            localized: Some(false),
            ..base.clone()
        },
        pb::RobotState {
            handover_boot_id: "b".into(),
            ..base.clone()
        },
        pb::RobotState {
            alarms: vec![pb::Alarm::default()],
            ..base.clone()
        },
    ] {
        assert!(changed(&base, &now), "{now:?}");
    }
}
