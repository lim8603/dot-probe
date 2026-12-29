//! The simulator's entrance for causes inside a virtual robot's body: put one on,
//! fix it, and press the robot's reset, robot by robot. See ADR-101.
//!
//! Causes in the world the robots share go in by the world's own path: a door's
//! faults by the door's placement id, on the process's door world
//! ([`probe_robot_server::sim_doors`]), which every robot here passes (ADR-102), and how
//! the equipment of a port behaves by the port's id ([`PortScenarios`]).
//!
//! It lives in this process, never in `robot-serve`: a robot on site carries no way
//! to fake a fault. Each cause goes in as a virtual device's input
//! ([`probe_robot_server::causes`]), so what it leads to is the real runtime's.
//!
//! Authentication is the fleet's access token, verified by the same rule as
//! order-sim's, and every route checks the caller's role: there is no path without
//! both. A loopback bind is no protection, as any page the operator visits can reach
//! 127.0.0.1. See ADR-029.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header::AUTHORIZATION};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use probe_auth::TokenType;
use probe_robot_server::causes::{CAUSE_NAMES, Cause, CauseBoard, CauseError};
use probe_robot_server::sim_doors::{DOOR_FAULT_NAMES, DoorFault, DoorFaultError, DoorWorld};
use probe_robot_server::sim_equipment::{MovedTo, PortScenarios};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::hand::{Hand, LiftByHand, NotThere, Place};
use crate::world::Collisions;

/// Roles allowed to put causes on robots: Administrator and above, the same rung
/// as order-sim's, spelled as the issuer spells them.
const SIMULATION_ROLES: [&str; 2] = ["Developer", "Administrator"];

/// One robot the simulator runs, as the entrance sees it.
pub struct SimRobot {
    pub id: uuid::Uuid,
    /// The name its model gives it.
    pub model: String,
    pub board: Arc<CauseBoard>,
    /// The way to have a person drive it by hand; `None` where its wheels are not
    /// simulated.
    pub hand: Option<Hand>,
    /// The way to have a person move its lift; `None` without a transfer device.
    pub lift: Option<LiftByHand>,
}

/// Why a request was turned away: who are you, or may you.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Denial {
    Unauthenticated,
    Forbidden,
}

impl Denial {
    fn response(self) -> Response {
        match self {
            Self::Unauthenticated => {
                (StatusCode::UNAUTHORIZED, "invalid or missing token").into_response()
            }
            Self::Forbidden => (
                StatusCode::FORBIDDEN,
                "the simulator requires the Developer or Administrator role",
            )
                .into_response(),
        }
    }
}

/// Verifier built once from the shared secret.
pub struct TokenVerifier {
    tokens: probe_auth::TokenVerifier,
}

impl std::fmt::Debug for TokenVerifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print key material.
        f.debug_struct("TokenVerifier").finish_non_exhaustive()
    }
}

impl TokenVerifier {
    /// A verifier for tokens signed with `secret`. The claims and the checks are
    /// `probe-auth`'s, the Fleet's and the issuer's too.
    #[must_use]
    pub fn from_secret(secret: &[u8]) -> Self {
        Self {
            tokens: probe_auth::TokenVerifier::from_secret(secret),
        }
    }

    /// Whether the `Authorization: Bearer` header carries a valid fleet access token
    /// from a role allowed here. One gate for every route.
    fn authorize(&self, headers: &HeaderMap) -> Result<(), Denial> {
        let Some(token) = headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
        else {
            return Err(Denial::Unauthenticated);
        };
        let claims = self
            .tokens
            .decode(token.trim())
            .map_err(|_| Denial::Unauthenticated)?;
        if claims.token_type != TokenType::FleetAccess {
            return Err(Denial::Unauthenticated);
        }
        if !SIMULATION_ROLES.contains(&claims.role.as_str()) {
            return Err(Denial::Forbidden);
        }
        Ok(())
    }
}

#[derive(Clone)]
struct AppState {
    robots: Arc<Vec<SimRobot>>,
    doors: Arc<DoorWorld>,
    ports: Arc<PortScenarios>,
    collisions: Collisions,
    verifier: Arc<TokenVerifier>,
}

impl AppState {
    fn robot(&self, id: &str) -> Option<&SimRobot> {
        let id = uuid::Uuid::parse_str(id).ok()?;
        self.robots.iter().find(|r| r.id == id)
    }
}

/// The router: `GET /robots`, `GET /robots/{robot_id}/causes`,
/// `PUT` and `DELETE /robots/{robot_id}/causes/{cause}`, `POST /robots/{robot_id}/reset` (`?held_s=`),
/// `POST /robots/{robot_id}/drive_by_hand`, `POST /robots/{robot_id}/move_payload`,
/// `POST /robots/{robot_id}/move_lift`,
/// for the doors of `doors`, `GET /world/doors` and `PUT` and
/// `DELETE /world/doors/{equipment_id}/causes/{cause}`, for the ports of `ports`,
/// `GET /world/ports` and `PUT` and `DELETE /world/ports/{port}/scenario`, and
/// `GET /world/collisions`.
///
/// `verifier` is required, not optional, so no path serves this unauthenticated.
pub fn router(
    robots: Arc<Vec<SimRobot>>,
    doors: Arc<DoorWorld>,
    ports: Arc<PortScenarios>,
    collisions: Collisions,
    verifier: Arc<TokenVerifier>,
) -> Router {
    Router::new()
        .route("/robots", get(list).options(preflight))
        .route(
            "/robots/{robot_id}/causes",
            get(standing).options(preflight),
        )
        .route(
            "/robots/{robot_id}/causes/{cause}",
            put(put_cause).delete(fix_cause).options(preflight),
        )
        .route("/robots/{robot_id}/reset", post(reset).options(preflight))
        .route(
            "/robots/{robot_id}/drive_by_hand",
            post(drive_by_hand).options(preflight),
        )
        .route(
            "/robots/{robot_id}/move_payload",
            post(move_payload).options(preflight),
        )
        .route(
            "/robots/{robot_id}/move_lift",
            post(move_lift).options(preflight),
        )
        .route("/world/doors", get(list_doors).options(preflight))
        .route(
            "/world/doors/{equipment_id}/causes/{cause}",
            put(put_door_fault)
                .delete(fix_door_fault)
                .options(preflight),
        )
        .route("/world/ports", get(list_ports).options(preflight))
        .route(
            "/world/ports/{port}/scenario",
            put(put_scenario).delete(clear_scenario).options(preflight),
        )
        .route("/world/collisions", get(list_collisions).options(preflight))
        .with_state(AppState {
            robots,
            doors,
            ports,
            collisions,
            verifier,
        })
}

/// `*` is safe here: the credential is an explicit bearer header, never a cookie.
fn with_cors(mut response: Response) -> Response {
    response.headers_mut().insert(
        axum::http::header::ACCESS_CONTROL_ALLOW_ORIGIN,
        axum::http::HeaderValue::from_static("*"),
    );
    response
}

/// The `Authorization` header and the methods make the browser preflight.
async fn preflight() -> Response {
    let mut response = StatusCode::NO_CONTENT.into_response();
    let headers = response.headers_mut();
    headers.insert(
        axum::http::header::ACCESS_CONTROL_ALLOW_METHODS,
        axum::http::HeaderValue::from_static("GET, PUT, DELETE, POST, OPTIONS"),
    );
    headers.insert(
        axum::http::header::ACCESS_CONTROL_ALLOW_HEADERS,
        axum::http::HeaderValue::from_static("authorization, content-type"),
    );
    with_cors(response)
}

/// The simulator's wall clock, in milliseconds.
fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn standing_json(board: &CauseBoard) -> Value {
    board
        .standing()
        .into_iter()
        .map(|s| {
            json!({
                "cause": s.cause.name(),
                "params": s.cause.params(),
                "since_ms": s.since_ms,
            })
        })
        .collect()
}

fn no_robot() -> Response {
    (StatusCode::NOT_FOUND, "no such robot").into_response()
}

/// Every robot: its id, its model, the causes standing on it, the causes it takes
/// and the devices a link cause may name.
async fn list(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(denial) = state.verifier.authorize(&headers) {
        return with_cors(denial.response());
    }
    let robots: Vec<Value> = state
        .robots
        .iter()
        .map(|r| {
            json!({
                "robot_id": r.id.to_string(),
                "model": r.model,
                "causes": standing_json(&r.board),
                "accepts": r.board.causes().accepts(),
                "devices": r.board.causes().devices().collect::<Vec<_>>(),
            })
        })
        .collect();
    with_cors(axum::Json(robots).into_response())
}

async fn standing(
    State(state): State<AppState>,
    Path(robot_id): Path<String>,
    headers: HeaderMap,
) -> Response {
    if let Err(denial) = state.verifier.authorize(&headers) {
        return with_cors(denial.response());
    }
    let Some(robot) = state.robot(&robot_id) else {
        return with_cors(no_robot());
    };
    with_cors(axum::Json(standing_json(&robot.board)).into_response())
}

/// Puts the cause on, its parameters in the body; putting it again replaces them.
async fn put_cause(
    State(state): State<AppState>,
    Path((robot_id, name)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(denial) = state.verifier.authorize(&headers) {
        return with_cors(denial.response());
    }
    let Some(robot) = state.robot(&robot_id) else {
        return with_cors(no_robot());
    };
    let params = match params(&body) {
        Ok(params) => params,
        Err(why) => return with_cors((StatusCode::UNPROCESSABLE_ENTITY, why).into_response()),
    };
    let outcome = Cause::parse(&name, &params).and_then(|cause| robot.board.put(cause, now_ms()));
    with_cors(match outcome {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => refused(&e),
    })
}

/// A cause's parameters from a request's body: `null` for an empty one, or why
/// the body is none.
fn params(body: &Bytes) -> Result<Value, String> {
    if body.iter().all(u8::is_ascii_whitespace) {
        return Ok(Value::Null);
    }
    serde_json::from_slice(body).map_err(|e| format!("the body is no JSON: {e}"))
}

/// Fixes the cause; one that does not stand is fixed already.
async fn fix_cause(
    State(state): State<AppState>,
    Path((robot_id, name)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    if let Err(denial) = state.verifier.authorize(&headers) {
        return with_cors(denial.response());
    }
    let Some(robot) = state.robot(&robot_id) else {
        return with_cors(no_robot());
    };
    if !CAUSE_NAMES.contains(&name.as_str()) {
        return with_cors(refused(&CauseError::Unknown(name)));
    }
    robot.board.fix(&name);
    with_cors(StatusCode::NO_CONTENT.into_response())
}

/// How long a reset holds the panel's button, when it says.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ResetHold {
    /// Seconds, more than 0 and at most [`MOST_HELD_S`]; left out, the short press of
    /// an alarm reset.
    held_s: Option<f64>,
}

/// The longest a reset holds the panel's button, s: past any long press a model
/// sets (60 s at most).
const MOST_HELD_S: f64 = 60.0;

/// A person's reset at the robot's panel: a short press, or with `held_s` the button
/// held that long, which past the panel's long press asks for a system reset.
async fn reset(
    State(state): State<AppState>,
    Path(robot_id): Path<String>,
    asked: Result<Query<ResetHold>, QueryRejection>,
    headers: HeaderMap,
) -> Response {
    if let Err(denial) = state.verifier.authorize(&headers) {
        return with_cors(denial.response());
    }
    let held = match asked {
        Ok(Query(ResetHold { held_s: None })) => None,
        Ok(Query(ResetHold { held_s: Some(s) })) if s > 0.0 && s <= MOST_HELD_S => {
            Some(Duration::from_secs_f64(s))
        }
        Ok(_) => {
            return with_cors(
                (
                    StatusCode::BAD_REQUEST,
                    format!("held_s is seconds, more than 0 and at most {MOST_HELD_S}"),
                )
                    .into_response(),
            );
        }
        Err(rejection) => return with_cors(rejection.into_response()),
    };
    let Some(robot) = state.robot(&robot_id) else {
        return with_cors(no_robot());
    };
    let pressed = match held {
        Some(held) => robot.board.reset_held(held).await,
        None => robot.board.reset().await,
    };
    with_cors(match pressed {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => refused(&e),
    })
}

/// A person driving the robot by hand to the place in the body (`x`, `y` and, to leave it
/// so, `theta`), its key turned to manual by the cause `switch_position` before. Answers
/// once the robot stands there; a caller who hangs up leaves it where it got to.
async fn drive_by_hand(
    State(state): State<AppState>,
    Path(robot_id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(denial) = state.verifier.authorize(&headers) {
        return with_cors(denial.response());
    }
    let Some(robot) = state.robot(&robot_id) else {
        return with_cors(no_robot());
    };
    let place: Place = match serde_json::from_slice(&body) {
        Ok(place) if Place::is_finite(place) => place,
        Ok(_) => {
            let why = "x, y and theta are finite numbers";
            return with_cors((StatusCode::UNPROCESSABLE_ENTITY, why).into_response());
        }
        Err(e) => {
            return with_cors((StatusCode::UNPROCESSABLE_ENTITY, e.to_string()).into_response());
        }
    };
    let Some(hand) = &robot.hand else {
        let why = "the robot's wheels are not simulated";
        return with_cors((StatusCode::CONFLICT, why).into_response());
    };
    with_cors(match hand.drive_to(place).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e @ NotThere::Late) => (StatusCode::GATEWAY_TIMEOUT, e.why()).into_response(),
        Err(e) => (StatusCode::CONFLICT, e.why()).into_response(),
    })
}

/// Where a person puts the payload.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MovePayload {
    to: PutOn,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum PutOn {
    Robot,
    Port,
    Away,
}

/// A person moving the payload by hand, off the robot, the port it faces or from between
/// the two: onto the robot, onto that port (409 without one), or away from both.
async fn move_payload(
    State(state): State<AppState>,
    Path(robot_id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(denial) = state.verifier.authorize(&headers) {
        return with_cors(denial.response());
    }
    let Some(robot) = state.robot(&robot_id) else {
        return with_cors(no_robot());
    };
    let to = match serde_json::from_slice(&body) {
        Ok(MovePayload { to: PutOn::Robot }) => MovedTo::Robot,
        Ok(MovePayload { to: PutOn::Port }) => MovedTo::Port,
        Ok(MovePayload { to: PutOn::Away }) => MovedTo::Away,
        Err(e) => {
            return with_cors((StatusCode::UNPROCESSABLE_ENTITY, e.to_string()).into_response());
        }
    };
    with_cors(match robot.board.move_payload(to) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => refused(&e),
    })
}

/// Where a person moves the lift.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MoveLift {
    /// Above its down end-stop, in mm.
    height_mm: i32,
}

/// A person moving the robot's lift, its key turned to manual by the cause
/// `switch_position` before. Answers once it stands there, with where it stood.
async fn move_lift(
    State(state): State<AppState>,
    Path(robot_id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(denial) = state.verifier.authorize(&headers) {
        return with_cors(denial.response());
    }
    let Some(robot) = state.robot(&robot_id) else {
        return with_cors(no_robot());
    };
    let MoveLift { height_mm } = match serde_json::from_slice(&body) {
        Ok(asked) => asked,
        Err(e) => {
            return with_cors((StatusCode::UNPROCESSABLE_ENTITY, e.to_string()).into_response());
        }
    };
    let lift = robot.lift.as_ref();
    let Some((lift, stood_mm)) = lift.and_then(|lift| Some((lift, lift.stands_at()?))) else {
        return with_cors((StatusCode::CONFLICT, "the robot has no lift").into_response());
    };
    with_cors(match lift.move_to(height_mm).await {
        Ok(()) => axum::Json(json!({ "stood_mm": stood_mm })).into_response(),
        Err(NotThere::Late) => {
            let why = "the lift did not come to the height in time";
            (StatusCode::GATEWAY_TIMEOUT, why).into_response()
        }
        Err(e) => (StatusCode::CONFLICT, e.why()).into_response(),
    })
}

/// How the equipment of a port behaves.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Behaves {
    scenario: String,
}

/// The ports told to behave another way than the robots' own models say.
async fn list_ports(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(denial) = state.verifier.authorize(&headers) {
        return with_cors(denial.response());
    }
    let ports = state.ports.standing().into_iter();
    let ports: Vec<Value> = ports
        .map(|(port, scenario)| json!({ "port": port, "scenario": scenario }))
        .collect();
    with_cors(axum::Json(json!({ "ports": ports })).into_response())
}

/// Has the equipment of the port behave as `scenario` says (`normal`, `stall:N`, `error:N`,
/// `silent`, `misplaced`, `midway`), from the next work there on. No port is refused for
/// its id: the simulator learns of one only as a robot comes to work at it.
async fn put_scenario(
    State(state): State<AppState>,
    Path(port): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(denial) = state.verifier.authorize(&headers) {
        return with_cors(denial.response());
    }
    let put = serde_json::from_slice(&body)
        .map_err(|e| e.to_string())
        .and_then(|Behaves { scenario }| state.ports.put(&port, &scenario));
    with_cors(match put {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(why) => (StatusCode::UNPROCESSABLE_ENTITY, why).into_response(),
    })
}

/// Has the port behave as the robots' own models say again.
async fn clear_scenario(
    State(state): State<AppState>,
    Path(port): Path<String>,
    headers: HeaderMap,
) -> Response {
    if let Err(denial) = state.verifier.authorize(&headers) {
        return with_cors(denial.response());
    }
    state.ports.clear(&port);
    with_cors(StatusCode::NO_CONTENT.into_response())
}

/// Every door a robot here has met or a fault stands on: whether it stands open,
/// `null` until a robot meets it, and its faults; with the faults a door takes.
async fn list_doors(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(denial) = state.verifier.authorize(&headers) {
        return with_cors(denial.response());
    }
    let doors: Vec<Value> = state
        .doors
        .doors()
        .into_iter()
        .map(|door| {
            let faults: Vec<Value> = door
                .faults
                .iter()
                .map(|s| {
                    json!({
                        "cause": s.fault.name(),
                        "params": s.fault.params(),
                        "since_ms": s.since_ms,
                    })
                })
                .collect();
            json!({
                "equipment_id": door.equipment_id,
                "open": door.open,
                "causes": faults,
            })
        })
        .collect();
    with_cors(axum::Json(json!({ "doors": doors, "accepts": DOOR_FAULT_NAMES })).into_response())
}

/// Every collision of the run, oldest first: the two robots, when their bodies
/// first touched and came apart, and where each stood. A drill's "no bodies
/// overlap" is judged by this record. See ADR-101.
async fn list_collisions(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(denial) = state.verifier.authorize(&headers) {
        return with_cors(denial.response());
    }
    let collisions = state
        .collisions
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    with_cors(axum::Json(json!({ "collisions": collisions })).into_response())
}

/// Puts the fault on the door, its parameters in the body; putting it again
/// replaces them. A door no robot has met yet takes it once one does.
async fn put_door_fault(
    State(state): State<AppState>,
    Path((equipment_id, name)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(denial) = state.verifier.authorize(&headers) {
        return with_cors(denial.response());
    }
    let params = match params(&body) {
        Ok(params) => params,
        Err(why) => return with_cors((StatusCode::UNPROCESSABLE_ENTITY, why).into_response()),
    };
    let outcome = DoorFault::parse(&name, &params)
        .and_then(|fault| state.doors.put(&equipment_id, fault, now_ms()));
    with_cors(match outcome {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => door_refused(&e),
    })
}

/// Fixes the fault on the door; one that does not stand is fixed already.
async fn fix_door_fault(
    State(state): State<AppState>,
    Path((equipment_id, name)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    if let Err(denial) = state.verifier.authorize(&headers) {
        return with_cors(denial.response());
    }
    if !DOOR_FAULT_NAMES.contains(&name.as_str()) {
        return with_cors(door_refused(&DoorFaultError::Unknown(name)));
    }
    state.doors.fix(&equipment_id, &name);
    with_cors(StatusCode::NO_CONTENT.into_response())
}

/// As [`refused`]: an unknown fault is 404 and parameters it cannot take 422; a
/// door standing another misbehaviour is 409 until that one is fixed.
fn door_refused(error: &DoorFaultError) -> Response {
    let status = match error {
        DoorFaultError::Unknown(_) => StatusCode::NOT_FOUND,
        DoorFaultError::Params(_) => StatusCode::UNPROCESSABLE_ENTITY,
        DoorFaultError::Standing { .. } => StatusCode::CONFLICT,
    };
    (status, error.to_string()).into_response()
}

/// An unknown cause names nothing here (404), parameters it cannot take are the
/// caller's to fix (422), and a cause whose device the model lacks cannot be put
/// on this robot at all (409).
fn refused(error: &CauseError) -> Response {
    let status = match error {
        CauseError::Unknown(_) => StatusCode::NOT_FOUND,
        CauseError::Params(_) => StatusCode::UNPROCESSABLE_ENTITY,
        CauseError::NoDevice(_) | CauseError::Busy(_) => StatusCode::CONFLICT,
    };
    (status, error.to_string()).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    const SECRET: &[u8] = b"robot-sim-test-secret-at-least-32-bytes";

    #[derive(serde::Serialize)]
    struct TestClaims<'a> {
        sub: uuid::Uuid,
        role: &'a str,
        token_type: &'a str,
        exp: i64,
    }

    fn token(role: &str, token_type: &str) -> String {
        let exp = i64::try_from(now_ms() / 1000).unwrap() + 300;
        jsonwebtoken::encode(
            &jsonwebtoken::Header::new(jsonwebtoken::Algorithm::HS256),
            &TestClaims {
                sub: uuid::Uuid::new_v4(),
                role,
                token_type,
                exp,
            },
            &jsonwebtoken::EncodingKey::from_secret(SECRET),
        )
        .unwrap()
    }

    /// A robot with a protective-stop device and a BMS, and no brake or system panel.
    const MODEL: &str = "[robot]\nname = \"sim\"\n\
        [self_test]\nbrake = \"none\"\nbrake_release_test = false\n\
        main_contactor = \"none\"\nlocalization_motion = \"none\"\n\
        [[devices]]\nid = \"scan\"\ntype = \"virtual_safety_scanner\"\n\
        [[devices]]\nid = \"bms\"\ntype = \"virtual_battery\"\n";

    /// The entrance over one such robot, and the robot's process, which must outlive
    /// the test's calls.
    fn app() -> (Router, uuid::Uuid, probe_runtime::RobotProcess) {
        let config = probe_runtime::config::ModelConfig::from_toml_str(MODEL).unwrap();
        let id = uuid::Uuid::new_v4();
        let (mut process, _) =
            probe_robot_server::assembly::spawn_robot(&config, id, false).unwrap();
        let fitted = probe_robot_server::assembly::attach_devices(&mut process, &config).unwrap();
        let robots = vec![SimRobot {
            id,
            model: config.robot.name.clone(),
            board: Arc::new(CauseBoard::new(fitted.causes)),
            hand: Some(Hand {
                wheels: probe_robot::HandOnWheels::default(),
                motion: process.async_handle.motion_rx.clone(),
                duty: process.async_handle.duty_rx.clone(),
            }),
            lift: None,
        }];
        let verifier = Arc::new(TokenVerifier::from_secret(SECRET));
        let doors = Arc::new(DoorWorld::default());
        (
            router(
                Arc::new(robots),
                doors,
                Arc::default(),
                Collisions::default(),
                verifier,
            ),
            id,
            process,
        )
    }

    async fn call(
        app: &Router,
        method: &str,
        uri: &str,
        token: Option<&str>,
        body: &str,
    ) -> (StatusCode, String) {
        let mut request = Request::builder().method(method).uri(uri);
        if let Some(token) = token {
            request = request.header(AUTHORIZATION, format!("Bearer {token}"));
        }
        let response = app
            .clone()
            .oneshot(request.body(Body::from(body.to_owned())).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, String::from_utf8_lossy(&bytes).into_owned())
    }

    /// A port behaves another way from the word of a scenario on until it is taken back, and
    /// a payload is moved by hand on a robot that senses one only.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_port_is_told_how_to_behave_and_a_payload_moved_by_hand() {
        let (app, id, _process) = app();
        let admin = token("Administrator", "fleet_access");
        let call = |method, uri: &'static str, body| call(&app, method, uri, Some(&admin), body);
        let scenario = "/world/ports/pl-1-A1/scenario";

        let (status, _) = call("PUT", scenario, r#"{"scenario":"error:6"}"#).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (_, ports) = call("GET", "/world/ports", "").await;
        assert_eq!(
            ports,
            r#"{"ports":[{"port":"pl-1-A1","scenario":"error:6"}]}"#
        );
        let (status, _) = call("PUT", scenario, r#"{"scenario":"sideways"}"#).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        let (status, _) = call("DELETE", scenario, "").await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (_, ports) = call("GET", "/world/ports", "").await;
        assert_eq!(ports, r#"{"ports":[]}"#);

        let by_hand = format!("/robots/{id}/move_payload");
        for (body, expected) in [
            (r#"{"to":"robot"}"#, StatusCode::CONFLICT),
            (r#"{"to":"roof"}"#, StatusCode::UNPROCESSABLE_ENTITY),
        ] {
            let (status, why) =
                super::tests::call(&app, "POST", &by_hand, Some(&admin), body).await;
            assert_eq!(status, expected, "{body}: {why}");
        }
    }

    #[tokio::test]
    async fn every_route_wants_a_fleet_token_from_a_simulation_role() {
        let (app, id, _robot) = app();
        let routes = [
            ("GET", "/robots".to_owned()),
            ("GET", format!("/robots/{id}/causes")),
            ("PUT", format!("/robots/{id}/causes/estop_pressed")),
            ("DELETE", format!("/robots/{id}/causes/estop_pressed")),
            ("POST", format!("/robots/{id}/reset")),
            ("POST", format!("/robots/{id}/move_payload")),
            ("POST", format!("/robots/{id}/move_lift")),
            ("GET", "/world/ports".to_owned()),
            ("PUT", "/world/ports/A1/scenario".to_owned()),
            ("DELETE", "/world/ports/A1/scenario".to_owned()),
            ("GET", "/world/doors".to_owned()),
            ("PUT", "/world/doors/door-1/causes/stuck_closed".to_owned()),
            (
                "DELETE",
                "/world/doors/door-1/causes/stuck_closed".to_owned(),
            ),
        ];
        let operator = token("Operator", "fleet_access");
        let solution = token("Developer", "access");
        for (method, uri) in &routes {
            let (status, _) = call(&app, method, uri, None, "").await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {uri}");
            let (status, _) = call(&app, method, uri, Some(&solution), "").await;
            assert_eq!(
                status,
                StatusCode::UNAUTHORIZED,
                "{method} {uri}: Solution's token"
            );
            let (status, _) = call(&app, method, uri, Some(&operator), "").await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
        }
    }

    /// `iat`, when present, is a whole number of seconds: the Fleet reads it so, and a token
    /// it refuses must not work here.
    #[tokio::test]
    async fn a_token_whose_iat_is_not_an_integer_is_refused() {
        let (app, _id, _robot) = app();
        let exp = i64::try_from(now_ms() / 1000).unwrap() + 300;
        for iat in [json!("1700000000"), json!(1.5)] {
            let token = jsonwebtoken::encode(
                &jsonwebtoken::Header::new(jsonwebtoken::Algorithm::HS256),
                &json!({
                    "sub": uuid::Uuid::new_v4(),
                    "role": "Developer",
                    "token_type": "fleet_access",
                    "exp": exp,
                    "iat": iat,
                }),
                &jsonwebtoken::EncodingKey::from_secret(SECRET),
            )
            .unwrap();
            let (status, _) = call(&app, "GET", "/robots", Some(&token), "").await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "iat {iat}");
        }
    }

    #[tokio::test]
    async fn a_cause_goes_on_shows_and_comes_off() {
        let (app, id, _robot) = app();
        let developer = token("Developer", "fleet_access");
        let auth = Some(developer.as_str());
        let cause = format!("/robots/{id}/causes/field_breach");
        let (status, _) = call(&app, "PUT", &cause, auth, r#"{"field":"warning"}"#).await;
        assert_eq!(status, StatusCode::NO_CONTENT);

        let (status, body) = call(&app, "GET", &format!("/robots/{id}/causes"), auth, "").await;
        assert_eq!(status, StatusCode::OK);
        let standing: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(standing[0]["cause"], "field_breach");
        assert_eq!(standing[0]["params"]["field"], "warning");

        let (status, body) = call(&app, "GET", "/robots", auth, "").await;
        assert_eq!(status, StatusCode::OK);
        let robots: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(robots[0]["robot_id"], id.to_string());
        assert_eq!(robots[0]["causes"][0]["cause"], "field_breach");
        assert!(
            robots[0]["accepts"]
                .as_array()
                .unwrap()
                .contains(&json!("estop_pressed"))
        );

        let (status, _) = call(&app, "DELETE", &cause, auth, "").await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, _) = call(&app, "DELETE", &cause, auth, "").await;
        assert_eq!(status, StatusCode::NO_CONTENT, "fixed already");
        let (_, body) = call(&app, "GET", &format!("/robots/{id}/causes"), auth, "").await;
        assert_eq!(body, "[]");
    }

    #[tokio::test]
    async fn a_door_fault_goes_on_shows_and_comes_off_before_any_robot_meets_the_door() {
        let (app, _, _robot) = app();
        let developer = token("Developer", "fleet_access");
        let auth = Some(developer.as_str());
        let slow = "/world/doors/door-1/causes/slow";
        let (status, _) = call(
            &app,
            "PUT",
            slow,
            auth,
            r#"{"open_ms":4000,"close_ms":2500}"#,
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let stuck = "/world/doors/door-1/causes/stuck_closed";
        let (status, _) = call(&app, "PUT", stuck, auth, "").await;
        assert_eq!(status, StatusCode::NO_CONTENT);

        let (status, body) = call(&app, "GET", "/world/doors", auth, "").await;
        assert_eq!(status, StatusCode::OK);
        let world: Value = serde_json::from_str(&body).unwrap();
        let door = &world["doors"][0];
        assert_eq!(door["equipment_id"], "door-1");
        assert_eq!(door["open"], Value::Null, "no robot has met it");
        assert_eq!(door["causes"][0]["cause"], "stuck_closed");
        assert_eq!(door["causes"][1]["params"]["open_ms"], 4000);
        assert!(
            world["accepts"]
                .as_array()
                .unwrap()
                .contains(&json!("closes_on_pass"))
        );

        let (status, body) = call(
            &app,
            "PUT",
            "/world/doors/door-1/causes/stuck_open",
            auth,
            "",
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT, "stuck_closed stands");
        assert!(body.contains("stuck_closed"), "{body}");

        for path in [stuck, slow, stuck] {
            let (status, _) = call(&app, "DELETE", path, auth, "").await;
            assert_eq!(status, StatusCode::NO_CONTENT, "{path}");
        }
        let (_, body) = call(&app, "GET", "/world/doors", auth, "").await;
        let world: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(world["doors"], json!([]));

        for (method, uri, body, expected) in [
            (
                "PUT",
                "/world/doors/door-1/causes/jammed",
                "",
                StatusCode::NOT_FOUND,
            ),
            (
                "DELETE",
                "/world/doors/door-1/causes/jammed",
                "",
                StatusCode::NOT_FOUND,
            ),
            (
                "PUT",
                slow,
                r#"{"open_ms":0,"close_ms":1}"#,
                StatusCode::UNPROCESSABLE_ENTITY,
            ),
            (
                "PUT",
                stuck,
                r#"{"extra":1}"#,
                StatusCode::UNPROCESSABLE_ENTITY,
            ),
            ("PUT", stuck, "not json", StatusCode::UNPROCESSABLE_ENTITY),
        ] {
            let (status, _) = call(&app, method, uri, auth, body).await;
            assert_eq!(status, expected, "{method} {uri} {body}");
        }
    }

    /// A reset held for `held_s` takes seconds more than 0 and at most 60 under that
    /// name and nothing else, and goes on to the robot's panel.
    #[tokio::test]
    async fn a_held_reset_takes_seconds_more_than_0_and_up_to_60() {
        let (app, id, _robot) = app();
        let developer = token("Administrator", "fleet_access");
        let auth = Some(developer.as_str());
        for (query, expected) in [
            ("held_s=12", StatusCode::CONFLICT),
            ("held_s=60", StatusCode::CONFLICT),
            ("held_s=0", StatusCode::BAD_REQUEST),
            ("held_s=61", StatusCode::BAD_REQUEST),
            ("held_s=long", StatusCode::BAD_REQUEST),
            ("hold_s=12", StatusCode::BAD_REQUEST),
        ] {
            let uri = format!("/robots/{id}/reset?{query}");
            let (status, _) = call(&app, "POST", &uri, auth, "").await;
            assert_eq!(
                status, expected,
                "{query}: past the query, a robot without a panel"
            );
        }
    }

    /// A person drives a robot to a place alone, and only one whose key is on manual.
    #[tokio::test]
    async fn a_robot_is_driven_by_hand_to_a_place_and_only_on_manual() {
        let (app, id, _robot) = app();
        let developer = token("Administrator", "fleet_access");
        let auth = Some(developer.as_str());
        let uri = format!("/robots/{id}/drive_by_hand");
        for (body, expected) in [
            ("{\"x\": 1, \"y\": 2.5}", StatusCode::CONFLICT),
            ("{\"x\": 1, \"y\": 2, \"theta\": 0.5}", StatusCode::CONFLICT),
            ("{\"x\": 1}", StatusCode::UNPROCESSABLE_ENTITY),
            (
                "{\"x\": 1, \"y\": 2, \"z\": 0}",
                StatusCode::UNPROCESSABLE_ENTITY,
            ),
            ("", StatusCode::UNPROCESSABLE_ENTITY),
        ] {
            let (status, why) = call(&app, "POST", &uri, auth, body).await;
            assert_eq!(status, expected, "{body}: {why}");
        }
        let (status, _) = call(&app, "POST", &uri, None, "{\"x\": 1, \"y\": 2}").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn refusals_say_which_part_was_wrong() {
        let (app, id, _robot) = app();
        let developer = token("Administrator", "fleet_access");
        let auth = Some(developer.as_str());
        let stranger = uuid::Uuid::new_v4();
        let cases = [
            (
                "PUT",
                format!("/robots/{stranger}/causes/estop_pressed"),
                "",
                StatusCode::NOT_FOUND,
            ),
            (
                "PUT",
                "/robots/not-an-id/causes/estop_pressed".to_owned(),
                "",
                StatusCode::NOT_FOUND,
            ),
            (
                "PUT",
                format!("/robots/{id}/causes/warp_core_breach"),
                "",
                StatusCode::NOT_FOUND,
            ),
            (
                "DELETE",
                format!("/robots/{id}/causes/warp_core_breach"),
                "",
                StatusCode::NOT_FOUND,
            ),
            (
                "PUT",
                format!("/robots/{id}/causes/fleet_link_lost"),
                "",
                StatusCode::CONFLICT,
            ),
            (
                "PUT",
                format!("/robots/{id}/causes/field_breach"),
                r#"{"field":"hw"}"#,
                StatusCode::UNPROCESSABLE_ENTITY,
            ),
            (
                "PUT",
                format!("/robots/{id}/causes/estop_pressed"),
                r#"{"extra":1}"#,
                StatusCode::UNPROCESSABLE_ENTITY,
            ),
            (
                "PUT",
                format!("/robots/{id}/causes/estop_pressed"),
                "not json",
                StatusCode::UNPROCESSABLE_ENTITY,
            ),
            (
                "PUT",
                format!("/robots/{id}/causes/brake_stuck_released"),
                "",
                StatusCode::CONFLICT,
            ),
            (
                "POST",
                format!("/robots/{id}/reset"),
                "",
                StatusCode::CONFLICT,
            ),
            (
                "GET",
                format!("/robots/{stranger}/causes"),
                "",
                StatusCode::NOT_FOUND,
            ),
        ];
        for (method, uri, body, expected) in cases {
            let (status, _) = call(&app, method, &uri, auth, body).await;
            assert_eq!(status, expected, "{method} {uri} {body}");
        }
    }
}
