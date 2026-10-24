//! The simulator's entrance for causes inside a virtual robot's body: put one on,
//! fix it, and press the robot's reset, robot by robot. See ADR-101.
//!
//! It lives in this process, never in `robot-serve`: a robot on site carries no way
//! to fake a fault. Each cause goes in as a virtual device's input
//! ([`probe_robot_server::causes`]), so what it leads to is the real runtime's.
//!
//! Authentication is the fleet's access token, verified by the same rule as
//! order-sim's (ADR-029 Amendment 1), and every route checks the caller's role: there
//! is no path without both. A loopback bind is no protection, as any page the
//! operator visits can reach 127.0.0.1.

use std::sync::Arc;

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header::AUTHORIZATION};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode};
use probe_robot_server::causes::{CAUSE_NAMES, Cause, CauseBoard, CauseError};
use serde::Deserialize;
use serde_json::{Value, json};

/// Roles allowed to put causes on robots: Administrator and above, the same rung
/// as order-sim's, spelled as the issuer spells them.
const SIMULATION_ROLES: [&str; 2] = ["Developer", "Administrator"];

/// One robot the simulator runs, as the entrance sees it.
pub struct SimRobot {
    pub id: uuid::Uuid,
    /// The name its model gives it.
    pub model: String,
    pub board: Arc<CauseBoard>,
}

/// Which kind of token. Same wire spelling as the Solution Server's; only the
/// fleet's gets through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum TokenType {
    Access,
    Refresh,
    FleetAccess,
}

/// The claims this server needs, exactly order-sim's: a token that works there
/// works here.
#[derive(Debug, Deserialize)]
struct Claims {
    #[allow(dead_code)]
    sub: uuid::Uuid,
    role: String,
    token_type: TokenType,
    /// Checked by `Validation`.
    #[allow(dead_code)]
    exp: i64,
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
    key: DecodingKey,
    validation: Validation,
}

impl std::fmt::Debug for TokenVerifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print key material.
        f.debug_struct("TokenVerifier").finish_non_exhaustive()
    }
}

impl TokenVerifier {
    /// A verifier for tokens signed with `secret` (HS256, `exp` required, a minute
    /// of leeway for the issuer's clock).
    #[must_use]
    pub fn from_secret(secret: &[u8]) -> Self {
        let mut validation = Validation::new(Algorithm::HS256);
        validation.leeway = 60;
        Self {
            key: DecodingKey::from_secret(secret),
            validation,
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
        let claims = decode::<Claims>(token.trim(), &self.key, &self.validation)
            .map(|data| data.claims)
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
    verifier: Arc<TokenVerifier>,
}

impl AppState {
    fn robot(&self, id: &str) -> Option<&SimRobot> {
        let id = uuid::Uuid::parse_str(id).ok()?;
        self.robots.iter().find(|r| r.id == id)
    }
}

/// The router: `GET /robots`, `GET /robots/{robot_id}/causes`,
/// `PUT` and `DELETE /robots/{robot_id}/causes/{cause}`, `POST /robots/{robot_id}/reset`.
///
/// `verifier` is required, not optional, so no path serves this unauthenticated.
pub fn router(robots: Arc<Vec<SimRobot>>, verifier: Arc<TokenVerifier>) -> Router {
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
        .with_state(AppState { robots, verifier })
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
    let params = if body.iter().all(u8::is_ascii_whitespace) {
        Value::Null
    } else {
        match serde_json::from_slice(&body) {
            Ok(params) => params,
            Err(e) => {
                let why = format!("the body is no JSON: {e}");
                return with_cors((StatusCode::UNPROCESSABLE_ENTITY, why).into_response());
            }
        }
    };
    let outcome = Cause::parse(&name, &params).and_then(|cause| robot.board.put(cause, now_ms()));
    with_cors(match outcome {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => refused(&e),
    })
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

/// A person's reset at the robot's panel.
async fn reset(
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
    with_cors(match robot.board.reset().await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => refused(&e),
    })
}

/// An unknown cause names nothing here (404), parameters it cannot take are the
/// caller's to fix (422), and a cause whose device the model lacks cannot be put
/// on this robot at all (409).
fn refused(error: &CauseError) -> Response {
    let status = match error {
        CauseError::Unknown(_) => StatusCode::NOT_FOUND,
        CauseError::Params(_) => StatusCode::UNPROCESSABLE_ENTITY,
        CauseError::NoDevice(_) => StatusCode::CONFLICT,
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
            &jsonwebtoken::Header::new(Algorithm::HS256),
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
        }];
        let verifier = Arc::new(TokenVerifier::from_secret(SECRET));
        (router(Arc::new(robots), verifier), id, process)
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

    #[tokio::test]
    async fn every_route_wants_a_fleet_token_from_a_simulation_role() {
        let (app, id, _robot) = app();
        let routes = [
            ("GET", "/robots".to_owned()),
            ("GET", format!("/robots/{id}/causes")),
            ("PUT", format!("/robots/{id}/causes/estop_pressed")),
            ("DELETE", format!("/robots/{id}/causes/estop_pressed")),
            ("POST", format!("/robots/{id}/reset")),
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
