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

use probe_fleet_interface_conduit::{MqttConduitRobot, pb};
use uuid::Uuid;

/// Optional standing alarm (B20 · ADR-054) from `CONDUIT_ROBOT_ALARM`, formatted
/// `code|grade|message|recovery` (e.g. `estop_activated|Emergency|E-stop|Manual`).
/// Unknown grade/recovery are normalized by the fleet's `alarm_from_pb`. Unset or
/// empty = no alarm.
type BoxErr = Box<dyn std::error::Error + Send + Sync>;

/// Pose the robot reports on connect (`CONDUIT_ROBOT_START_X/Y/THETA`, default 0)
/// so the fleet sees it as localized and available; match a world node so its
/// first route is plannable.
fn start_pose_from_env() -> Result<(f64, f64, f64), BoxErr> {
    let axis = |name: &str| -> Result<f64, BoxErr> {
        match std::env::var(name) {
            Ok(v) => Ok(v.trim().parse().map_err(|e| format!("{name}: {e}"))?),
            Err(_) => Ok(0.0),
        }
    };
    Ok((
        axis("CONDUIT_ROBOT_START_X")?,
        axis("CONDUIT_ROBOT_START_Y")?,
        axis("CONDUIT_ROBOT_START_THETA")?,
    ))
}

/// Optional seeded execution frontier (ADR-051 D2, TASK-170) from
/// `CONDUIT_ROBOT_EXECUTING_TASK` / `CONDUIT_ROBOT_EXECUTING_MISSION` /
/// `CONDUIT_ROBOT_COMPLETED_TASKS` (comma-separated uuids). Presents the robot as
/// already mid-flight the moment it connects, so a restart drill re-announces a
/// real binding deterministically — the fleet reconciles it instead of
/// re-dispatching. Unset = a fresh idle robot that builds its frontier from the
/// dispatches it accepts. Task and mission must be set together.
fn executing_from_env() -> Result<Option<(Uuid, Uuid, Vec<Uuid>)>, BoxErr> {
    let non_empty = |name: &str| std::env::var(name).ok().filter(|s| !s.trim().is_empty());
    match (
        non_empty("CONDUIT_ROBOT_EXECUTING_TASK"),
        non_empty("CONDUIT_ROBOT_EXECUTING_MISSION"),
    ) {
        (Some(t), Some(m)) => {
            let task = Uuid::parse_str(t.trim())
                .map_err(|e| format!("CONDUIT_ROBOT_EXECUTING_TASK `{t}`: {e}"))?;
            let mission = Uuid::parse_str(m.trim())
                .map_err(|e| format!("CONDUIT_ROBOT_EXECUTING_MISSION `{m}`: {e}"))?;
            let mut completed = Vec::new();
            if let Some(list) = non_empty("CONDUIT_ROBOT_COMPLETED_TASKS") {
                for s in list.split(',') {
                    completed.push(
                        Uuid::parse_str(s.trim())
                            .map_err(|e| format!("CONDUIT_ROBOT_COMPLETED_TASKS `{s}`: {e}"))?,
                    );
                }
            }
            Ok(Some((task, mission, completed)))
        }
        (None, None) => Ok(None),
        _ => Err(
            "CONDUIT_ROBOT_EXECUTING_TASK and CONDUIT_ROBOT_EXECUTING_MISSION \
                  must be set together"
                .into(),
        ),
    }
}

fn alarm_from_env() -> Vec<pb::Alarm> {
    match std::env::var("CONDUIT_ROBOT_ALARM") {
        Ok(spec) if !spec.trim().is_empty() => {
            let mut parts = spec.splitn(4, '|');
            let alarm = pb::Alarm {
                code: parts.next().unwrap_or("").trim().to_owned(),
                grade: parts.next().unwrap_or("Warning").trim().to_owned(),
                message: parts.next().unwrap_or("").trim().to_owned(),
                recovery: parts.next().unwrap_or("None").trim().to_owned(),
            };
            eprintln!(
                "raising standing alarm: code={} grade={} recovery={}",
                alarm.code, alarm.grade, alarm.recovery
            );
            vec![alarm]
        }
        _ => Vec::new(),
    }
}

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

    let (start_x, start_y, start_theta) = start_pose_from_env()?;
    let alarms = alarm_from_env();
    let executing = executing_from_env()?;
    if let Some((t, m, c)) = &executing {
        println!(
            "conduit-robot {robot_id}: seeded mid-flight (task={t} mission={m} completed={})",
            c.len()
        );
    }

    // mTLS to the broker when PROBE_TLS_* certs are present (ADR-041), plaintext
    // otherwise. The fleet's embedded broker requires client certificates when it
    // runs mTLS (ADR-053), so a cert-configured stack must present a client
    // identity here — `client_material` reads PROBE_TLS_CA + PROBE_TLS_CLIENT_CERT
    // / PROBE_TLS_CLIENT_KEY. This bin is the crate's only probe-tls caller.
    let tls =
        match probe_tls::client_material().map_err(|e| format!("conduit TLS material: {e}"))? {
            Some(material) => Some(
                probe_tls::rustls_client_config(&material)
                    .map_err(|e| format!("conduit TLS client config: {e}"))?,
            ),
            None => None,
        };
    if tls.is_some() {
        println!("conduit-robot {robot_id}: mTLS to broker (PROBE_TLS_* present)");
    }

    // Retry the broker until it answers — a real robot re-dials, and it lets the
    // robot be started before the fleet (whose embedded broker only appears once
    // the fleet is up) and still be subscribed before the first dispatch.
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        // A fresh instance per attempt: `serve` consumes it, so the dispatch
        // receiver is taken from whichever instance actually connects.
        let mut robot = MqttConduitRobot::new(robot_id)
            .at_pose(start_x, start_y, start_theta)
            .with_alarms(alarms.clone());
        if let Some((t, m, c)) = executing.clone() {
            robot = robot.executing(t, m, c);
        }
        let mut dispatches = robot.dispatch_receiver();
        let served = match &tls {
            Some(cfg) => robot.serve_mtls(host.clone(), port, cfg.clone()).await,
            None => robot.serve(host.clone(), port).await,
        };
        match served {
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
