//! `conduit-robot` — a real out-of-process conduit robot (ADR-053, TASK-067 slice B).
//!
//! Connects to the fleet's MQTT broker, subscribes to its command topic, and on
//! each dispatch acks (accept/reject) and reports the accepted task as its
//! `executing_task` — the minimal robot the conduit protocol's fidelity round
//! trip needs. Unlike the in-crate loopback robot the B2 tracer drives, this is a
//! separate OS process reaching the fleet only through the broker (robot→broker,
//! the reversed connection direction of ADR-052 §D6).
//!
//! ```bash
//! CONDUIT_ROBOT_ID=<uuid> CONDUIT_BROKER_HOST=127.0.0.1 CONDUIT_BROKER_PORT=1883 \
//!   conduit-robot
//! ```

use std::time::{Duration, Instant};

use probe_fleet_interface_conduit::MqttConduitRobot;
use uuid::Uuid;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let robot_id = if let Ok(s) = std::env::var("CONDUIT_ROBOT_ID") {
        Uuid::parse_str(s.trim()).map_err(|e| format!("CONDUIT_ROBOT_ID `{s}`: {e}"))?
    } else {
        let id = Uuid::new_v4();
        eprintln!(
            "CONDUIT_ROBOT_ID unset — using a fresh id {id} \
             (the fleet must list it in CONDUIT_MQTT_ROBOTS to reach it)"
        );
        id
    };
    let host = std::env::var("CONDUIT_BROKER_HOST").unwrap_or_else(|_| "127.0.0.1".to_owned());
    let port: u16 = std::env::var("CONDUIT_BROKER_PORT")
        .unwrap_or_else(|_| "1883".to_owned())
        .parse()
        .map_err(|e| format!("CONDUIT_BROKER_PORT: {e}"))?;

    // Pose the robot reports on connect so the fleet sees it as localized and
    // available; match a world node so its first route is plannable.
    let start_pose = |name: &str| -> Result<f64, Box<dyn std::error::Error + Send + Sync>> {
        match std::env::var(name) {
            Ok(v) => Ok(v.trim().parse().map_err(|e| format!("{name}: {e}"))?),
            Err(_) => Ok(0.0),
        }
    };
    let (start_x, start_y, start_theta) = (
        start_pose("CONDUIT_ROBOT_START_X")?,
        start_pose("CONDUIT_ROBOT_START_Y")?,
        start_pose("CONDUIT_ROBOT_START_THETA")?,
    );

    // Retry the broker until it answers — a real robot re-dials, and it lets the
    // robot be started before the fleet (whose embedded broker only appears once
    // the fleet is up) and still be subscribed before the first dispatch.
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        // A fresh instance per attempt: `serve` consumes it, so the dispatch
        // receiver is taken from whichever instance actually connects.
        let robot = MqttConduitRobot::new(robot_id).at_pose(start_x, start_y, start_theta);
        let mut dispatches = robot.dispatch_receiver();
        match robot.serve(host.clone(), port).await {
            Ok(()) => {
                // Watch the dispatches this robot receives so the round trip is
                // observable from the robot side (the full mission fidelity a
                // conduit dispatch carries, ADR-052 §4).
                tokio::spawn(async move {
                    while dispatches.changed().await.is_ok() {
                        let snapshot = dispatches.borrow_and_update().clone();
                        if let Some(req) = snapshot {
                            let mission = if req.mission_id.is_empty() {
                                "-".to_owned()
                            } else {
                                req.mission_id.clone()
                            };
                            println!(
                                "conduit-robot dispatch received: task={} type={} mission={} \
                                 external_id={} (acking accept, reporting executing_task)",
                                req.task_id, req.task_type, mission, req.external_id
                            );
                        }
                    }
                });
                break;
            }
            Err(e) => {
                if Instant::now() > deadline {
                    return Err(format!("broker {host}:{port} never came up: {e}").into());
                }
                eprintln!("broker {host}:{port} not ready ({e}); retrying in 500ms");
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        }
    }
    println!("conduit-robot {robot_id} connected to broker {host}:{port} — awaiting dispatches");

    // Keep the process alive so it stays subscribed to its command topic.
    tokio::signal::ctrl_c().await?;
    println!("conduit-robot {robot_id} shutting down");
    Ok(())
}
