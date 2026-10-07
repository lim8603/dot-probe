//! `conduit-robot` — a real out-of-process conduit robot (ADR-053).
//!
//! Connects to the fleet's MQTT broker, subscribes to its command topic, and on
//! each dispatch acks (accept/reject) and reports the accepted task as its
//! `executing_task` — the minimal robot the conduit protocol's fidelity round
//! trip needs. Unlike the in-crate loopback robot the tests drive, this is a
//! separate OS process reaching the fleet only through the broker (robot→broker,
//! the reversed connection direction of ADR-052 §D6).
//!
//! ```bash
//! CONDUIT_ROBOT_ID=<uuid> CONDUIT_BROKER_HOST=127.0.0.1 CONDUIT_BROKER_PORT=1883 \
//!   conduit-robot
//! ```

use std::time::{Duration, Instant};

use probe_fleet_interface_conduit::{EquipmentScenario, MqttConduitRobot, pb};
use uuid::Uuid;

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

/// Optional seeded execution frontier (ADR-051 D2) from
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

/// Optional standing alarm (ADR-054) from `CONDUIT_ROBOT_ALARM`, formatted
/// `code|grade|message|recovery` (e.g. `estop_activated|Emergency|E-stop|Manual`).
/// Missing parts default to grade `Warning` and recovery `None`; unknown values are
/// normalized when the fleet-side adapter decodes the alarm. Unset or empty = no
/// alarm.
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

/// How long a task without a handshake takes (`CONDUIT_ROBOT_DRIVE_MS`). Unset or
/// 0 = the robot never completes such a task: it stands executing until the next
/// task of its mission arrives, as the recovery drills expect.
fn drive_from_env() -> Result<Option<Duration>, BoxErr> {
    match std::env::var("CONDUIT_ROBOT_DRIVE_MS") {
        Ok(v) if !v.trim().is_empty() => {
            let ms: u64 = v
                .trim()
                .parse()
                .map_err(|e| format!("CONDUIT_ROBOT_DRIVE_MS `{v}`: {e}"))?;
            Ok((ms > 0).then(|| Duration::from_millis(ms)))
        }
        _ => Ok(None),
    }
}

/// How the simulated equipment at a port behaves (`CONDUIT_ROBOT_EQUIPMENT`):
/// `normal` (the default), `stall:N` (never gets to step N), `error:N` (raises
/// its error at step N) or `silent` (out of reach).
fn equipment_from_env() -> Result<EquipmentScenario, BoxErr> {
    let Ok(spec) = std::env::var("CONDUIT_ROBOT_EQUIPMENT") else {
        return Ok(EquipmentScenario::Normal);
    };
    let spec = spec.trim();
    let step = |n: &str| -> Result<u16, BoxErr> {
        n.parse()
            .map_err(|e| format!("CONDUIT_ROBOT_EQUIPMENT `{spec}`: {e}").into())
    };
    match spec.split_once(':') {
        None if spec.is_empty() || spec == "normal" => Ok(EquipmentScenario::Normal),
        None if spec == "silent" => Ok(EquipmentScenario::Silent),
        Some(("stall", n)) => Ok(EquipmentScenario::StallAt(step(n)?)),
        Some(("error", n)) => Ok(EquipmentScenario::ErrorAt(step(n)?)),
        _ => Err(format!(
            "CONDUIT_ROBOT_EQUIPMENT `{spec}`: expected normal, stall:N, error:N or silent"
        )
        .into()),
    }
}

/// The brokers to dial: `CONDUIT_BROKER_ADDRS` (`host:port`, a redundant fleet
/// pair's two separated by commas), else `CONDUIT_BROKER_HOST` and
/// `CONDUIT_BROKER_PORT` (default `127.0.0.1:1883`).
fn brokers_from_env() -> Result<Vec<(String, u16)>, String> {
    if let Ok(list) = std::env::var("CONDUIT_BROKER_ADDRS") {
        let brokers = list
            .split(',')
            .map(str::trim)
            .filter(|a| !a.is_empty())
            .map(|a| {
                let (host, port) = a
                    .rsplit_once(':')
                    .ok_or_else(|| format!("CONDUIT_BROKER_ADDRS `{a}`: expected host:port"))?;
                let port = port
                    .parse()
                    .map_err(|e| format!("CONDUIT_BROKER_ADDRS `{a}`: {e}"))?;
                Ok((host.to_owned(), port))
            })
            .collect::<Result<Vec<_>, String>>()?;
        if brokers.is_empty() {
            return Err("CONDUIT_BROKER_ADDRS names no broker".to_owned());
        }
        return Ok(brokers);
    }
    let host = std::env::var("CONDUIT_BROKER_HOST").unwrap_or_else(|_| "127.0.0.1".to_owned());
    let port: u16 = std::env::var("CONDUIT_BROKER_PORT")
        .unwrap_or_else(|_| "1883".to_owned())
        .parse()
        .map_err(|e| format!("CONDUIT_BROKER_PORT: {e}"))?;
    Ok(vec![(host, port)])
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
    let mut brokers = brokers_from_env()?;

    let (start_x, start_y, start_theta) = start_pose_from_env()?;
    let alarms = alarm_from_env();
    let executing = executing_from_env()?;
    let drive = drive_from_env()?;
    let equipment = equipment_from_env()?;
    if drive.is_some() || equipment != EquipmentScenario::Normal {
        println!("conduit-robot {robot_id}: drive={drive:?} equipment={equipment:?}");
    }
    if let Some((t, m, c)) = &executing {
        println!(
            "conduit-robot {robot_id}: seeded mid-flight (task={t} mission={m} completed={})",
            c.len()
        );
    }

    // mTLS to the broker when PROBE_TLS_* certs are present (ADR-041), plaintext
    // otherwise. The fleet's embedded broker takes a robot only with the
    // certificate issued for that robot (ADR-053): its Organization names the robot,
    // and the broker opens no topic outside `/tenants/{robot}/`. `client_material`
    // reads PROBE_TLS_CA + PROBE_TLS_CLIENT_CERT / PROBE_TLS_CLIENT_KEY.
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
    let connected_to = loop {
        // A fresh instance per attempt: `serve` consumes it, so the dispatch
        // receiver is taken from whichever instance actually connects.
        let mut robot = MqttConduitRobot::new(robot_id)
            .at_pose(start_x, start_y, start_theta)
            .with_alarms(alarms.clone())
            .with_equipment(equipment);
        if let Some(each) = drive {
            robot = robot.driving(each);
        }
        if let Some((t, m, c)) = executing.clone() {
            robot = robot.executing(t, m, c);
        }
        let mut dispatches = robot.dispatch_receiver();
        let (host, port) = brokers[0].clone();
        match robot.serve_any(brokers.clone(), tls.clone()).await {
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
                break format!("{host}:{port}");
            }
            Err(e) => {
                if Instant::now() > deadline {
                    // The broker answers a certificate it does not take by closing
                    // the connection, which looks the same from here as no broker.
                    let hint = if tls.is_some() {
                        format!(
                            " — a broker that is up also closes on a certificate that is \
                            not this robot's own (probe-cert-issue --robot {robot_id})"
                        )
                    } else {
                        String::new()
                    };
                    return Err(format!("broker {host}:{port} never came up: {e}{hint}").into());
                }
                eprintln!("broker {host}:{port} not ready ({e}); retrying in 500ms");
                // Of a pair only the active fleet's broker answers: the next
                // attempt starts from the other.
                brokers.rotate_left(1);
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        }
    };
    println!("conduit-robot {robot_id} connected to broker {connected_to} — awaiting dispatches");

    // Keep the process alive so it stays subscribed to its command topic.
    tokio::signal::ctrl_c().await?;
    println!("conduit-robot {robot_id} shutting down");
    Ok(())
}
