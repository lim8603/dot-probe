//! Held orders over HTTP (TASK-169): the console lists the orders held because
//! their robot may carry the payload, and resumes, settles or sends them on.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call.
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

mod common;

use std::sync::Arc;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::broadcast;
use uuid::Uuid;

use probe_fleet_server::fleet_core::{IdEntered, PayloadBusy};
use probe_fleet_server::payload_hold::{
    EndReason, HoldError, HoldRefusal, PayloadFound, PayloadPlace, Settlement,
};
use probe_fleet_server::runtime::{
    HeldAct, ReleaseBreakerError, Released, SendPoseError, SettlePayloadError,
};
use probe_fleet_server::serve::{ReplaySources, ServerCommand, ws_router};
use probe_fleet_server::wire::{HeldMission, PayloadPlaceWire};
use probe_fleet_server::ws_auth::WsAuth;

use common::auth::{SECRET, token_as};

const POSE_REQUEST: Uuid = Uuid::from_u128(0x5E17);

/// The orders the stand-in tick knows: one held after a failure, one held after
/// the upstream withdrew it.
struct Known {
    failed: Uuid,
    withdrawn: Uuid,
    robot: Uuid,
}

/// Serve the router with a stand-in tick task and no ledger.
async fn serve() -> (u16, Known) {
    serve_with(probe_fleet_server::ledger::Intake::Volatile, true).await
}

/// Serve the router with a stand-in tick task; see [`stand_in_tick`] for `confirm`.
async fn serve_with(intake: probe_fleet_server::ledger::Intake, confirm: bool) -> (u16, Known) {
    let known = Known {
        failed: Uuid::new_v4(),
        withdrawn: Uuid::new_v4(),
        robot: Uuid::new_v4(),
    };
    let (updates, _) = broadcast::channel::<Arc<str>>(16);
    let (commands, rx) = tokio::sync::mpsc::channel(8);
    tokio::spawn(stand_in_tick(
        rx,
        (known.failed, known.withdrawn, known.robot),
        confirm,
    ));
    let app = ws_router(
        updates,
        Arc::new(WsAuth::from_secret(SECRET)),
        ReplaySources::default(),
        commands,
        intake,
        probe_fleet_server::serve::RunInfo::default(),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind ephemeral port");
    let port = listener.local_addr().expect("local addr").port();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (port, known)
}

/// The tick task's stand-in: `failed` is held and resumable, `withdrawn` held
/// but not, and a payload found at equipment is refused; `robot` carries both. With `confirm`, its ledger confirms every
/// resume at once; without, it holds each and never confirms.
#[expect(clippy::too_many_lines, reason = "one arm for each command it answers")]
async fn stand_in_tick(
    mut rx: tokio::sync::mpsc::Receiver<ServerCommand>,
    (failed, withdrawn, robot): (Uuid, Uuid, Uuid),
    confirm: bool,
) {
    let order = Uuid::new_v4();
    let mut unconfirmed = Vec::new();
    while let Some(command) = rx.recv().await {
        let ids = (failed, withdrawn, robot, order);
        let Some(command) = answer_entered(command, ids) else {
            continue;
        };
        match command {
            ServerCommand::HeldMissions { reply } => {
                let _ = reply.send(vec![HeldMission {
                    waits_for: None,
                    payload_identity: None,
                    mission_id: failed.to_string(),
                    order_id: order.to_string(),
                    external_id: "MES-1".to_owned(),
                    robot_id: robot.to_string(),
                    slot: None,
                    held_with: None,
                    kept_by: None,
                    cause: "task_failed".to_owned(),
                    judgement: "present".to_owned(),
                    outcome: "mission_failed".to_owned(),
                    place: (&PayloadPlace::OnRobot { robot }).into(),
                    evidence: None,
                    known_at_ms: None,
                    since_ms: 1_000,
                    resumable: true,
                    can_resume: true,
                    can_redirect: true,
                    not_put_away: None,
                    on_mismatch: None,
                    stopped_in: Some("pick".to_owned()),
                    stopped_step_done: false,
                    can_finish_midway: false,
                    refused_reason: None,
                    blocked_by: None,
                }]);
            }
            ServerCommand::ResumeHeld {
                mission_id,
                found,
                record,
                reply,
            } => {
                // A ledger that never confirms still holds the act.
                match (confirm, record) {
                    (true, Some(record)) => {
                        let _ = record.done.send(());
                    }
                    (false, Some(record)) => unconfirmed.push(record),
                    (_, None) => {}
                }
                let answer = resume_answer(mission_id, found, (failed, withdrawn));
                let _ = reply.send(answer.map(|()| HeldAct {
                    result: robot,
                    order,
                    cause: EndReason::TaskFailed,
                }));
            }
            ServerCommand::RedirectHeld {
                mission_id,
                place,
                reply,
                ..
            } => {
                let _ = reply.send(if mission_id != failed {
                    Err(HoldError::NotHeld)
                } else if place == "NOWHERE" {
                    Err(HoldError::UnknownPlace)
                } else if place == "PICK-LEFT" {
                    Err(HoldError::NotRedirectable)
                } else {
                    Ok(HeldAct {
                        result: robot,
                        order,
                        cause: EndReason::TaskFailed,
                    })
                });
            }
            ServerCommand::SettlePayload {
                robot_id,
                slot,
                aboard,
                record,
                reply,
            } => {
                if let Some(record) = record {
                    let _ = record.done.send(());
                }
                let _ = reply.send(match slot.as_deref() {
                    Some("A1" | "A2") => Ok(aboard || slot.as_deref() == Some("A2")),
                    Some(_) => Err(SettlePayloadError::UnknownSlot),
                    None => payload_answer(robot_id, failed, robot).map(|()| aboard),
                });
            }
            ServerCommand::SettleHeld {
                mission_id,
                settlement,
                reply,
                ..
            } => {
                let _ = reply.send(if mission_id == failed {
                    Ok(HeldAct {
                        result: match settlement {
                            Settlement::Elsewhere { place } => PayloadPlace::Named { place },
                            _ => PayloadPlace::Unknown,
                        },
                        order,
                        cause: EndReason::TaskFailed,
                    })
                } else {
                    Err(HoldError::NotHeld)
                });
            }
            ServerCommand::HoldMission {
                mission_id, reply, ..
            } => {
                let held = hold_answer(mission_id, (failed, withdrawn, robot));
                let _ = reply.send(held.map(|()| HeldAct {
                    result: robot,
                    order,
                    cause: EndReason::HeldByPerson,
                }));
            }
            other => answer_robot_act(other, failed, robot),
        }
    }
}

/// The nil mission waits for its robot and is held, `failed` is held already, `withdrawn` is
/// being cancelled, the one with `robot`'s id is under way, and the one with the last id there
/// is has nothing aboard.
fn hold_answer(
    mission: Uuid,
    (failed, withdrawn, robot): (Uuid, Uuid, Uuid),
) -> Result<(), HoldRefusal> {
    match mission {
        m if m.is_nil() => Ok(()),
        m if m == failed => Err(HoldRefusal::AlreadyHeld),
        m if m == withdrawn => Err(HoldRefusal::BeingCancelled),
        m if m == robot => Err(HoldRefusal::AtWork),
        m if m.is_max() => Err(HoldRefusal::NothingAboard),
        _ => Err(HoldRefusal::Unknown),
    }
}

/// Whether the stand-in resumes a mission: `failed` goes on, unless its payload was found at
/// equipment, and `withdrawn` does not.
fn resume_answer(
    mission: Uuid,
    found: Option<PayloadFound>,
    (failed, withdrawn): (Uuid, Uuid),
) -> Result<(), HoldError> {
    if mission == withdrawn {
        Err(HoldError::NotResumable)
    } else if mission != failed {
        Err(HoldError::NotHeld)
    } else if found == Some(PayloadFound::AtEquipment) {
        Err(HoldError::PayloadNotAboard)
    } else if found == Some(PayloadFound::Between) {
        Err(HoldError::NotMidway)
    } else {
        Ok(())
    }
}

/// The stand-in's answer to an entered identifier: `failed` awaits one, `withdrawn` does
/// not. Any other command is handed back.
fn answer_entered(
    command: ServerCommand,
    (failed, withdrawn, robot, order): (Uuid, Uuid, Uuid, Uuid),
) -> Option<ServerCommand> {
    let ServerCommand::EnterPayloadId {
        mission_id,
        payload_id,
        record,
        reply,
        ..
    } = command
    else {
        return Some(command);
    };
    if let Some(record) = record {
        let _ = record.done.send(());
    }
    let _ = reply.send(if mission_id == withdrawn {
        Err(HoldError::NoIdAwaited)
    } else if mission_id != failed {
        Err(HoldError::NotHeld)
    } else {
        Ok(HeldAct {
            result: IdEntered {
                robot,
                repeated: payload_id == "AGAIN",
                went_on: true,
            },
            order,
            cause: EndReason::PayloadUnread,
        })
    });
    None
}

/// The stand-in's answer to a payload settlement: `robot` takes one, `failed`
/// stands in for a robot with work under way, and any other id is no robot of
/// this fleet.
fn payload_answer(robot_id: Uuid, failed: Uuid, robot: Uuid) -> Result<(), SettlePayloadError> {
    if robot_id == robot {
        Ok(())
    } else if robot_id == failed {
        Err(SettlePayloadError::Busy(PayloadBusy::UnderWay))
    } else {
        Err(SettlePayloadError::UnknownRobot)
    }
}

/// A robot whose session takes no command.
const UNTAKING: Uuid = Uuid::from_u128(0x0bad);

/// The stand-in's answer to a breaker release, or else to a drive-limits read:
/// `failed` stands in for a robot tripped after three failures, `robot` for one
/// whose breaker holds nothing back, [`UNTAKING`] for one whose session takes nothing, and
/// any other id is no robot of this fleet.
fn answer_robot_act(command: ServerCommand, failed: Uuid, robot: Uuid) {
    let ServerCommand::ReleaseBreaker { robot_id, reply } = command else {
        return answer_pose(command, failed, robot);
    };
    let _ = reply.send(if robot_id == failed {
        Ok(Released {
            failures: 3,
            held_for: vec!["breaker"],
        })
    } else if robot_id == robot {
        Err(ReleaseBreakerError::NotTripped)
    } else if robot_id == UNTAKING {
        Err(ReleaseBreakerError::NotTaken)
    } else {
        Err(ReleaseBreakerError::UnknownRobot)
    });
}

/// The stand-in's answer to a place sent a robot: `robot` is sent it, by an operator,
/// under the request id [`POSE_REQUEST`]; `failed` stands in for one of a fleet with no
/// layout, and any other id is no robot of this fleet. Other commands go to
/// [`answer_drive_limits`].
fn answer_pose(command: ServerCommand, failed: Uuid, robot: Uuid) {
    let ServerCommand::SendPose {
        robot_id,
        place,
        by,
        reply,
    } = command
    else {
        return answer_drive_limits(command, failed, robot);
    };
    assert_eq!(place, (1.5, -2.0, 0.25));
    assert_eq!(by.role, "Operator");
    assert!(Uuid::parse_str(&by.sub).is_ok(), "{by:?}");
    let _ = reply.send(if robot_id == robot {
        Ok(POSE_REQUEST)
    } else if robot_id == failed {
        Err(SendPoseError::NoLayout)
    } else {
        Err(SendPoseError::UnknownRobot)
    });
}

/// The stand-in's answer for a robot's drive limits: `robot` reports its speed
/// held by a tag, `failed` stands in for a robot that reports none, and any
/// other id is no robot of this fleet. Any other command goes unanswered.
fn answer_drive_limits(command: ServerCommand, failed: Uuid, robot: Uuid) {
    use probe_fleet_interface::{DriveLimitsReport, LimitSource, ReportedLimit};
    let ServerCommand::DriveLimits { robot_id, reply } = command else {
        return;
    };
    let report = DriveLimitsReport {
        axes: probe_motion::drive_limits::Axes {
            speed_mps: Some(ReportedLimit {
                value: 0.8,
                source: LimitSource::Tag {
                    payload: "glass".to_owned(),
                    tag: "fragile".to_owned(),
                },
            }),
            ..probe_motion::drive_limits::Axes::default()
        },
        load_mass: Some(probe_motion::drive_limits::LoadMass::Known(40.0)),
        without_settings: false,
    };
    let _ = reply.send(if robot_id == robot {
        Some(probe_fleet_server::runtime::DriveLimitsRead {
            reported: Some(report),
            hardware: Some(probe_fleet_interface::AnnouncedLimits {
                speed_mmps: Some(1_500),
                decel_mmps2: Some(800),
                ..probe_fleet_interface::AnnouncedLimits::default()
            }),
        })
    } else if robot_id == failed {
        Some(probe_fleet_server::runtime::DriveLimitsRead::default())
    } else {
        None
    });
}

/// One request over a raw socket; returns (status, body).
async fn call(
    port: u16,
    method: &str,
    path: &str,
    body: &str,
    bearer: Option<&str>,
) -> (u16, String) {
    let mut socket = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("connect");
    let auth = bearer
        .map(|t| format!("Authorization: Bearer {t}\r\n"))
        .unwrap_or_default();
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n{auth}\r\n{body}",
        body.len()
    );
    socket.write_all(request.as_bytes()).await.expect("write");
    let mut raw = Vec::new();
    socket.read_to_end(&mut raw).await.expect("read");
    let text = String::from_utf8_lossy(&raw).into_owned();
    let status = text
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .expect("status line");
    let body = text
        .split_once("\r\n\r\n")
        .map(|(_, b)| b.to_owned())
        .unwrap_or_default();
    (status, body)
}

#[tokio::test]
async fn every_path_needs_an_access_token() {
    let (port, known) = serve().await;
    let failed = known.failed;
    for (method, path) in [
        ("GET", "/missions/held".to_owned()),
        ("POST", format!("/missions/{failed}/hold")),
        ("POST", format!("/missions/{failed}/resume")),
        ("POST", format!("/missions/{failed}/settle")),
        ("POST", format!("/missions/{failed}/redirect")),
        ("POST", format!("/robots/{}/payload", known.robot)),
        ("POST", format!("/robots/{}/breaker/release", known.robot)),
        ("POST", format!("/robots/{}/pose", known.robot)),
        ("GET", format!("/robots/{}/drive-limits", known.robot)),
    ] {
        let (status, _) = call(port, method, &path, "{}", None).await;
        assert_eq!(status, 401, "{method} {path}");
    }
}

#[tokio::test]
async fn the_console_lists_held_missions() {
    let (port, known) = serve().await;
    let (status, body) = call(
        port,
        "GET",
        "/missions/held",
        "",
        Some(&token_as("Operator")),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let json: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(json[0]["mission_id"], known.failed.to_string());
    assert_eq!(json[0]["cause"], "task_failed");
    assert_eq!(json[0]["place"]["kind"], "on_robot");
    assert_eq!(json[0]["place"]["robot_id"], known.robot.to_string());
    assert_eq!(json[0]["stopped_in"], "pick");
}

/// Where the person found the payload reaches the fleet, and a body saying nothing of it, or
/// none at all, resumes as the fleet knows it.
#[tokio::test]
async fn resuming_may_say_where_the_payload_is() {
    let (port, known) = serve().await;
    let token = token_as("Operator");
    let path = format!("/missions/{}/resume", known.failed);
    for (body, expected) in [
        ("", 200),
        ("null", 200),
        ("{}", 200),
        (r#"{"payload":null}"#, 200),
        (r#"{"payload":"on_robot"}"#, 200),
        (r#"{"payload":"at_equipment"}"#, 409),
        (r#"{"payload":"between"}"#, 409),
        (r#"{"payload":"somewhere"}"#, 400),
        ("{", 400),
    ] {
        let (status, answer) = call(port, "POST", &path, body, Some(&token)).await;
        assert_eq!(status, expected, "{body}: {answer}");
    }
    let withdrawn = format!("/missions/{}/resume", known.withdrawn);
    for (path, body, code) in [
        (&withdrawn, "", "fleet.mission_not_resumable"),
        (
            &path,
            r#"{"payload":"at_equipment"}"#,
            "fleet.payload_not_aboard",
        ),
        (
            &path,
            r#"{"payload":"between"}"#,
            "fleet.transfer_not_midway",
        ),
    ] {
        let (_, answer) = call(port, "POST", path, body, Some(&token)).await;
        assert!(answer.contains(code), "{body}: {answer}");
    }
}

#[tokio::test]
async fn holding_answers_the_robot_or_why_not() {
    let (port, known) = serve().await;
    let token = token_as("Operator");
    let hold = |mission: Uuid| format!("/missions/{mission}/hold");
    let (status, body) = call(port, "POST", &hold(Uuid::nil()), "", Some(&token)).await;
    assert_eq!(status, 200, "{body}");
    let json: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(json["robot_id"], known.robot.to_string());

    for (mission, expected, code) in [
        (known.failed, 409, "fleet.mission_already_held"),
        (known.withdrawn, 409, "fleet.mission_being_cancelled"),
        (known.robot, 409, "fleet.mission_under_way"),
        (Uuid::max(), 409, "fleet.mission_without_payload"),
        (Uuid::new_v4(), 404, "fleet.unknown_mission"),
    ] {
        let (status, answer) = call(port, "POST", &hold(mission), "", Some(&token)).await;
        assert_eq!(status, expected, "{answer}");
        assert!(answer.contains(code), "{answer}");
    }
}

#[tokio::test]
async fn resuming_answers_the_robot_or_why_not() {
    let (port, known) = serve().await;
    let token = token_as("Operator");
    let (status, body) = call(
        port,
        "POST",
        &format!("/missions/{}/resume", known.failed),
        "",
        Some(&token),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let json: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(json["robot_id"], known.robot.to_string());

    let (status, _) = call(
        port,
        "POST",
        &format!("/missions/{}/resume", known.withdrawn),
        "",
        Some(&token),
    )
    .await;
    assert_eq!(status, 409, "withdrawn: settle it instead");
    let (status, _) = call(
        port,
        "POST",
        &format!("/missions/{}/resume", Uuid::new_v4()),
        "",
        Some(&token),
    )
    .await;
    assert_eq!(status, 404);
}

#[tokio::test]
async fn with_a_ledger_an_act_is_answered_once_the_ledger_holds_it() {
    let ledger =
        || probe_fleet_server::ledger::Intake::Connecting(tokio::sync::watch::channel(None).1);
    let (port, known) = serve_with(ledger(), true).await;
    let path = format!("/missions/{}/resume", known.failed);
    let (status, body) = call(port, "POST", &path, "", Some(&token_as("Operator"))).await;
    assert_eq!(status, 200, "{body}");

    let (port, known) = serve_with(ledger(), false).await;
    let path = format!("/missions/{}/resume", known.failed);
    let asked = std::time::Instant::now();
    let (status, body) = call(port, "POST", &path, "", Some(&token_as("Operator"))).await;
    assert_eq!(status, 202, "carried out, not yet written: {body}");
    assert!(
        asked.elapsed() >= std::time::Duration::from_secs(4),
        "answered after {:?}, without waiting for the ledger",
        asked.elapsed()
    );
}

#[tokio::test]
async fn settling_names_where_the_payload_went() {
    let (port, known) = serve().await;
    let token = token_as("Operator");
    let path = format!("/missions/{}/settle", known.failed);
    let (status, body) = call(
        port,
        "POST",
        &path,
        r#"{"outcome":"elsewhere","place":"P-7"}"#,
        Some(&token),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let json: serde_json::Value = serde_json::from_str(&body).expect("json");
    let expected = PayloadPlaceWire {
        kind: "named".to_owned(),
        target: None,
        robot_id: None,
        place: Some("P-7".to_owned()),
        node_id: None,
    };
    assert_eq!(json["place"]["kind"], expected.kind);
    assert_eq!(json["place"]["place"], "P-7");

    for bad in [
        r#"{"outcome":"elsewhere"}"#,
        r#"{"outcome":"elsewhere","place":"RACK\u0000-1"}"#,
        r#"{"outcome":"lost"}"#,
        "{}",
    ] {
        let (status, _) = call(port, "POST", &path, bad, Some(&token)).await;
        assert_eq!(status, 400, "{bad}");
    }
}

/// A person says whether a payload is aboard a robot: the fleet answers what
/// it now remembers, a robot with work under way is refused, and an id that
/// names no robot is not found.
#[tokio::test]
async fn a_person_settles_the_payload_aboard_a_robot() {
    let (port, known) = serve().await;
    let token = token_as("Operator");
    let path = format!("/robots/{}/payload", known.robot);
    let (status, body) = call(port, "POST", &path, r#"{"aboard":false}"#, Some(&token)).await;
    assert_eq!(status, 200, "{body}");
    let json: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(json, serde_json::json!({ "aboard": false }));

    // Of one slot: the answer is what is aboard the robot, laden in the other slot here.
    let one = r#"{"aboard":false,"slot":"A2"}"#;
    let (status, body) = call(port, "POST", &path, one, Some(&token)).await;
    assert_eq!(status, 200, "{body}");
    let json: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(json, serde_json::json!({ "aboard": true, "slot": "A2" }));
    let none_such = r#"{"aboard":false,"slot":"B7"}"#;
    let (status, body) = call(port, "POST", &path, none_such, Some(&token)).await;
    assert_eq!(status, 400, "{body}");
    assert!(body.contains("fleet.unknown_slot"), "{body}");

    let busy = format!("/robots/{}/payload", known.failed);
    let (status, body) = call(port, "POST", &busy, r#"{"aboard":true}"#, Some(&token)).await;
    assert_eq!(status, 409);
    let json: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(json["reason_code"], "under_way", "{body}");
    let stranger = format!("/robots/{}/payload", Uuid::new_v4());
    let (status, _) = call(port, "POST", &stranger, r#"{"aboard":true}"#, Some(&token)).await;
    assert_eq!(status, 404);
    for bad in ["{}", r#"{"aboard":"yes"}"#] {
        let (status, _) = call(port, "POST", &path, bad, Some(&token)).await;
        assert_eq!(status, 400, "{bad}");
    }
}

/// A person releases a tripped robot's circuit breaker: the fleet answers the
/// failures in a row it had, without a ledger as not yet recorded. A robot whose
/// breaker holds nothing back is refused, and an id that names no robot is not
/// found.
#[tokio::test]
async fn a_person_releases_a_tripped_robots_breaker() {
    let (port, known) = serve().await;
    let token = token_as("Operator");
    let tripped = format!("/robots/{}/breaker/release", known.failed);
    let (status, body) = call(port, "POST", &tripped, "", Some(&token)).await;
    assert_eq!(status, 202, "{body}");
    let json: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(json["robot_id"], known.failed.to_string());
    assert_eq!(json["failures"], 3);

    let clear = format!("/robots/{}/breaker/release", known.robot);
    let (status, _) = call(port, "POST", &clear, "", Some(&token)).await;
    assert_eq!(status, 409);
    let untaking = format!("/robots/{UNTAKING}/breaker/release");
    let (status, body) = call(port, "POST", &untaking, "", Some(&token)).await;
    assert_eq!(status, 503, "nothing changed: {body}");
    assert!(body.contains("fleet.release_not_taken"), "{body}");
    let stranger = format!("/robots/{}/breaker/release", Uuid::new_v4());
    let (status, _) = call(port, "POST", &stranger, "", Some(&token)).await;
    assert_eq!(status, 404);
}

/// A person says where a robot stands: the fleet answers the request's id at once. All
/// three values are needed, as numbers. A token that is not an access token sends nothing.
#[tokio::test]
async fn a_person_sends_a_robot_where_it_stands() {
    let (port, known) = serve().await;
    let token = token_as("Operator");
    let place = r#"{"x":1.5,"y":-2.0,"theta":0.25}"#;
    let path = format!("/robots/{}/pose", known.robot);
    let (status, body) = call(port, "POST", &path, place, Some(&token)).await;
    assert_eq!(status, 202, "{body}");
    let json: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(
        json,
        serde_json::json!({"request_id": POSE_REQUEST.to_string()})
    );

    for bad in [
        "",
        "{}",
        r#"{"x":1.5,"y":-2.0}"#,
        r#"{"x":"1.5","y":-2.0,"theta":0.25}"#,
        r#"{"x":null,"y":-2.0,"theta":0.25}"#,
        r#"{"x":NaN,"y":-2.0,"theta":0.25}"#,
        r#"{"x":1e999,"y":-2.0,"theta":0.25}"#,
    ] {
        let (status, _) = call(port, "POST", &path, bad, Some(&token)).await;
        assert_eq!(status, 400, "{bad}");
    }

    let no_layout = format!("/robots/{}/pose", known.failed);
    let (status, _) = call(port, "POST", &no_layout, place, Some(&token)).await;
    assert_eq!(status, 409);
    let stranger = format!("/robots/{}/pose", Uuid::new_v4());
    let (status, _) = call(port, "POST", &stranger, place, Some(&token)).await;
    assert_eq!(status, 404);
    let (status, _) = call(port, "POST", &path, place, Some("not a token")).await;
    assert_eq!(status, 401);
}

/// The console reads the limits a robot reports it drives by, each axis with
/// what set it; a robot that reports none answers with nothing reported, and an
/// id that names no robot is not found.
#[tokio::test]
async fn the_console_reads_a_robots_drive_limits() {
    let (port, known) = serve().await;
    let token = token_as("Operator");
    let path = format!("/robots/{}/drive-limits", known.robot);
    let (status, body) = call(port, "GET", &path, "", Some(&token)).await;
    assert_eq!(status, 200, "{body}");
    let json: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(json["robot_id"], known.robot.to_string());
    let speed = &json["reported"]["axes"][0];
    assert_eq!(speed["axis"], "speed_mps");
    assert_eq!(speed["value"], 0.8);
    assert_eq!(speed["source"], "tag");
    assert_eq!(speed["payload"], "glass");
    assert_eq!(speed["tag"], "fragile");
    assert_eq!(json["reported"]["load_mass"]["kind"], "known");
    assert_eq!(json["reported"]["without_settings"], false);
    assert_eq!(
        json["hardware"],
        serde_json::json!([
            { "axis": "speed_mps", "value": 1.5 },
            { "axis": "decel_mps2", "value": 0.8 },
        ]),
        "the announced ceiling, in the axes' own units"
    );

    let silent = format!("/robots/{}/drive-limits", known.failed);
    let (status, body) = call(port, "GET", &silent, "", Some(&token)).await;
    assert_eq!(status, 200, "{body}");
    let json: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert!(json["reported"].is_null(), "{body}");
    assert!(json["hardware"].is_null(), "{body}");

    let stranger = format!("/robots/{}/drive-limits", Uuid::new_v4());
    let (status, _) = call(port, "GET", &stranger, "", Some(&token)).await;
    assert_eq!(status, 404);
}

#[tokio::test]
async fn a_held_mission_is_sent_on_to_another_place() {
    let (port, known) = serve().await;
    let failed = known.failed;
    let path = format!("/missions/{failed}/redirect");
    let (status, body) = call(
        port,
        "POST",
        &path,
        r#"{"place":"B"}"#,
        Some(&token_as("Operator")),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let json: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(json["robot_id"], known.robot.to_string());

    for (body, expected) in [
        (r#"{"place":"  "}"#, 400),
        ("{}", 400),
        (r#"{"place":"NOWHERE"}"#, 400),
        (r#"{"place":"PICK-LEFT"}"#, 409),
    ] {
        let (status, text) = call(port, "POST", &path, body, Some(&token_as("Operator"))).await;
        assert_eq!(status, expected, "{body}: {text}");
    }
    let unknown = format!("/missions/{}/redirect", Uuid::new_v4());
    let (status, _) = call(
        port,
        "POST",
        &unknown,
        r#"{"place":"B"}"#,
        Some(&token_as("Operator")),
    )
    .await;
    assert_eq!(status, 404);
}

#[tokio::test]
async fn the_endings_tally_needs_a_token_and_the_ledger() {
    let (port, _known) = serve().await;
    let (status, _) = call(port, "GET", "/orders/endings", "", None).await;
    assert_eq!(status, 401);
    // This fleet runs without a ledger, and the tally is read from it.
    let (status, body) = call(
        port,
        "GET",
        "/orders/endings?days=3",
        "",
        Some(&token_as("Operator")),
    )
    .await;
    assert_eq!(status, 503, "{body}");
}

#[tokio::test]
async fn an_entered_identifier_is_checked_and_answered() {
    let (port, known) = serve().await;
    let token = token_as("Operator");
    let path = |mission: Uuid| format!("/missions/{mission}/payload-id");
    let held = path(known.failed);
    let (status, _) = call(port, "POST", &held, r#"{"payload_id":"C-1"}"#, None).await;
    assert_eq!(status, 401);
    for (to, body, expected, says) in [
        (&held, r#"{"payload_id":"C-1"}"#, 200, "robot_id"),
        (&held, r#"{"payload_id":"AGAIN"}"#, 200, "robot_id"),
        (&held, r#"{"payload_id":""}"#, 400, "identifier"),
        (&held, r#"{"payload_id":"   "}"#, 400, "identifier"),
        (&held, r#"{"payload_id":"C\n1"}"#, 400, "payload_id"),
        (&held, "{}", 400, "payload_id"),
        (
            &path(known.withdrawn),
            r#"{"payload_id":"C-1"}"#,
            409,
            "fleet.no_payload_id_awaited",
        ),
        (
            &path(Uuid::new_v4()),
            r#"{"payload_id":"C-1"}"#,
            404,
            "fleet.mission_not_held",
        ),
    ] {
        let (status, answer) = call(port, "POST", to, body, Some(&token)).await;
        assert_eq!(status, expected, "{body}: {answer}");
        assert!(answer.contains(says), "{body}: {answer}");
    }
}
