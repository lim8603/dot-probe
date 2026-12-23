//! Read and control surface for the console's order simulation view.
//!
//! Without it nothing could look at the simulator: its reservations, recent
//! publications and reconciliation counters live in this process's memory.
//!
//! The console reaches this server directly (`ORDER_SIM_URL`), the same way it reaches
//! the Fleet's `/ws` and `/rewind`. Routing it through the Solution Server would put
//! us in the middle of a system that is supposed to be outside us, which is the one
//! property that makes the stand-in worth having.
//!
//! Authentication is the Solution Server's HS256 access token, verified exactly as the
//! Fleet verifies it (ADR-029). The CORS header is what lets a browser on another
//! origin read this at all, and it is why a loopback bind would not be protection: any
//! page the operator visits can reach 127.0.0.1.
//!
//! The control half (`POST /orders/{external_id}/cancel`, `POST /control/{action}`)
//! brings authorization with it: every route also checks the caller's role.

use std::sync::Arc;

use axum::Router;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header::AUTHORIZATION};
use axum::middleware::map_response;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use probe_auth::TokenType;
use probe_rest::{ErrorBody, json_errors, response as refuse};

use crate::SimSnapshot;
use crate::message_codes as codes;

/// Roles allowed to read or drive the simulator.
///
/// Reading sits at the same tier as controlling, deliberately. The console hides the
/// whole simulation section below this tier, so guarding only the control routes would
/// leave an Operator token free to read the simulator directly.
///
/// Spelled the way the issuer spells them (the Solution Server's `ROLES`) and compared
/// exactly; a case-insensitive compare here would be one more set of semantics for one
/// fact.
///
/// This list is a rung, not a set: roles are a total order with inclusion, so it means
/// Administrator and above. Narrowing it to one role would drop Developer.
const SIMULATION_ROLES: [&str; 2] = ["Developer", "Administrator"];

/// Anything that can produce a current snapshot — the runner's shared runtime.
pub trait SnapshotSource: Send + Sync {
    /// Read schedules, recent publications and counters from one instant.
    fn snapshot(&self) -> SimSnapshot;
}

/// What the run bar can do to a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    /// Resume issuing orders.
    Start,
    /// Hold — the sim clock stops with it.
    Stop,
    /// Back to the start of the run: counters, journal and rules.
    Reset,
}

impl Control {
    /// Parse the path segment, or `None` if it names nothing we do.
    fn parse(raw: &str) -> Option<Self> {
        match raw {
            "start" => Some(Self::Start),
            "stop" => Some(Self::Stop),
            "reset" => Some(Self::Reset),
            _ => None,
        }
    }
}

/// Anything that can be started, stopped and reset — the runner's shared state.
///
/// Separate from [`SnapshotSource`] because reading and driving are different
/// rights, and a future surface that may only read should not be handed this by
/// having asked for the other.
pub trait RunControl: Send + Sync {
    /// Apply `control`, reporting whether the run bar was allowed to.
    ///
    /// Idempotent: starting a running simulator is not an error, it is what an operator
    /// who lost the last response would press.
    ///
    /// The one refusal is `Start` on a simulator no solution has started (ADR-070). This
    /// bar is pause/resume for a running scenario, not a second way to turn simulation on;
    /// that door is the solution's, and a duplicate here would put the live/simulation
    /// split in the hands of whoever is looking at the console.
    fn apply(&self, control: Control) -> ControlOutcome;
}

/// What [`RunControl::apply`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlOutcome {
    Applied,
    /// `Start` on a simulator with no scenario from a solution.
    NotStartedByASolution,
}

/// Anything that can ask the fleet to withdraw one of our orders.
///
/// A trait rather than the gRPC client itself, so this module stays free of
/// tonic and proto — the same boundary [`SnapshotSource`] draws for the read
/// side. The runner supplies the implementation.
#[async_trait::async_trait]
pub trait OrderWithdrawer: Send + Sync {
    /// Ask the fleet to withdraw `external_id`.
    ///
    /// `Ok(true)` means the fleet queued the withdrawal for its next tick.
    /// **The verdict is not here** — `CancelOrderResponse` carries only whether
    /// the request was taken, because how far the order had got is decided by
    /// the tick that acts on it and reaches us on the status stream (ADR-034).
    /// So this answers "did the request land", and the row answers the rest.
    ///
    /// # Errors
    /// The fleet could not be reached, or answered that it cannot.
    async fn withdraw(&self, external_id: &str) -> Result<bool, WithdrawFailure>;
}

/// Why a withdrawal did not reach the fleet's queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WithdrawFailure {
    /// No answer from the fleet: the transport failure, as text.
    Unreachable(String),
    /// The fleet answered with an error, in its own words.
    Refused(String),
}

impl std::fmt::Display for WithdrawFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unreachable(why) => write!(f, "the fleet could not be reached: {why}"),
            Self::Refused(why) => write!(f, "the fleet refused the withdrawal: {why}"),
        }
    }
}

/// Why a request was turned away. The two are different answers to different
/// questions — *who are you* and *may you* — and collapsing them would tell an
/// Operator with a perfectly good token to go and log in again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Denial {
    /// No token, not ours, expired, or not an access token.
    Unauthenticated,
    /// A valid token whose role is not allowed here.
    Forbidden,
}

impl Denial {
    /// The response this denial becomes.
    fn response(self) -> Response {
        match self {
            Self::Unauthenticated => refuse(
                StatusCode::UNAUTHORIZED,
                ErrorBody::coded(codes::TOKEN_REFUSED, "invalid or missing token"),
            ),
            Self::Forbidden => refuse(
                StatusCode::FORBIDDEN,
                ErrorBody::coded(
                    codes::ROLE_REQUIRED,
                    "the simulator requires the Developer or Administrator role",
                ),
            ),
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
    /// Build a verifier for tokens signed with `secret`. The claims and the checks are
    /// `probe-auth`'s, the Fleet's and the issuer's too.
    #[must_use]
    pub fn from_secret(secret: &[u8]) -> Self {
        Self {
            tokens: probe_auth::TokenVerifier::from_secret(secret),
        }
    }

    /// Whether an `Authorization: Bearer <jwt>` header carries a valid access
    /// token **from a role allowed here**. A refresh token is a credential for
    /// minting, not for reading.
    ///
    /// One gate for every route: a per-route tier would be a second place to
    /// remember, and the route added next is the one that gets forgotten.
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
    source: Arc<dyn SnapshotSource>,
    withdrawer: Arc<dyn OrderWithdrawer>,
    control: Arc<dyn RunControl>,
    verifier: Arc<TokenVerifier>,
}

/// Build the router: `GET /state`, `POST /orders/{external_id}/cancel` and
/// `POST /control/{action}`.
///
/// `verifier` is a required argument rather than an `Option` so there is no
/// code path — production or test — that serves this unauthenticated.
pub fn router(
    source: Arc<dyn SnapshotSource>,
    withdrawer: Arc<dyn OrderWithdrawer>,
    control: Arc<dyn RunControl>,
    verifier: Arc<TokenVerifier>,
) -> Router {
    Router::new()
        .route("/state", get(state_handler).options(preflight))
        .route(
            "/orders/{external_id}/cancel",
            post(cancel_handler).options(preflight),
        )
        .route(
            "/control/{action}",
            post(control_handler).options(preflight),
        )
        // What the framework refuses is the same body as a handler's refusal.
        .layer(map_response(json_errors))
        .layer(map_response(readable_errors))
        .with_state(AppState {
            source,
            withdrawer,
            control,
            verifier,
        })
}

/// `*` is safe here: the credential is an explicit bearer header, never a
/// cookie, so a foreign page has no ambient credential to ride on.
fn with_cors(mut response: Response) -> Response {
    let headers = response.headers_mut();
    headers.insert(
        axum::http::header::ACCESS_CONTROL_ALLOW_ORIGIN,
        axum::http::HeaderValue::from_static("*"),
    );
    response
}

/// Lets the console, served from another origin, read an error no handler answered.
async fn readable_errors(answer: Response) -> Response {
    let status = answer.status();
    if status.is_client_error() || status.is_server_error() {
        with_cors(answer)
    } else {
        answer
    }
}

/// The `Authorization` header makes the browser preflight the request.
async fn preflight() -> Response {
    let mut response = StatusCode::NO_CONTENT.into_response();
    let headers = response.headers_mut();
    headers.insert(
        axum::http::header::ACCESS_CONTROL_ALLOW_METHODS,
        axum::http::HeaderValue::from_static("GET, POST, OPTIONS"),
    );
    headers.insert(
        axum::http::header::ACCESS_CONTROL_ALLOW_HEADERS,
        axum::http::HeaderValue::from_static("authorization"),
    );
    with_cors(response)
}

async fn state_handler(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(denial) = state.verifier.authorize(&headers) {
        return with_cors(denial.response());
    }
    with_cors(axum::Json(state.source.snapshot()).into_response())
}

/// Withdraw one published order: the aimed half of cancellation. The rate dial is
/// background noise; this half can verify "does the fleet handle a withdrawal
/// mid-flight", because it can be pointed at a specific row and reproduced.
///
/// The id is not checked against our journal first: the display ring is capped, so an
/// order older than the window would be refused for being old rather than unknown. A
/// truncated window can only say "not yet", never "absent".
///
/// The fleet does not judge this request either: `CancelOrder` queues it for the next
/// tick and answers `accepted: true` unconditionally (ADR-034; judging at RPC time
/// would read a world one tick stale). So no layer tells the caller whether an order
/// with that id was cancellable. 202 means the request landed, and the row is where
/// the answer shows up.
async fn cancel_handler(
    State(state): State<AppState>,
    Path(external_id): Path<String>,
    headers: HeaderMap,
) -> Response {
    if let Err(denial) = state.verifier.authorize(&headers) {
        return with_cors(denial.response());
    }
    let response = match state.withdrawer.withdraw(&external_id).await {
        // Accepted, not done: the fleet acts on its next tick and the outcome
        // arrives on the status stream. Saying "cancelled" here would be a
        // second, earlier, and sometimes wrong answer to the row's question.
        Ok(true) => (StatusCode::ACCEPTED, "withdrawal queued").into_response(),
        // Unreachable against today's fleet. Kept because `accepted` is a contract field and
        // a build that starts sending `false` must not be read as success; no screen state
        // should be designed around it firing.
        Ok(false) => refuse(
            StatusCode::CONFLICT,
            ErrorBody::coded(
                codes::WITHDRAWAL_NOT_TAKEN,
                "the fleet did not take the withdrawal",
            ),
        ),
        // Never swallow this: an operator who pressed cancel and got a quiet 202 would go on
        // believing the order was withdrawn.
        Err(WithdrawFailure::Unreachable(message)) => {
            tracing::warn!("cancel {external_id} did not reach the fleet: {message}");
            refuse(
                StatusCode::BAD_GATEWAY,
                ErrorBody::coded(codes::FLEET_UNREACHABLE, message),
            )
        }
        Err(WithdrawFailure::Refused(reason)) => {
            tracing::warn!("the fleet refused to cancel {external_id}: {reason}");
            let sentence = WithdrawFailure::Refused(reason.clone()).to_string();
            refuse(
                StatusCode::BAD_GATEWAY,
                ErrorBody {
                    reason_params: Some([("reason".to_owned(), reason)].into()),
                    ..ErrorBody::coded(codes::WITHDRAWAL_REFUSED, sentence)
                },
            )
        }
    };
    with_cors(response)
}

/// Start, stop or reset the run from the console's run bar.
///
/// The response says only that the instruction was applied; what the run is now comes
/// from `/state`, which the console already polls. Returning a snapshot here would be
/// a second, immediately stale copy of the same fact.
///
/// An unknown action is 404 rather than a no-op: a console built against a newer
/// vocabulary must find out, not silently press a button that does nothing.
async fn control_handler(
    State(state): State<AppState>,
    Path(action): Path<String>,
    headers: HeaderMap,
) -> Response {
    if let Err(denial) = state.verifier.authorize(&headers) {
        return with_cors(denial.response());
    }
    let Some(control) = Control::parse(&action) else {
        return with_cors(refuse(
            StatusCode::NOT_FOUND,
            ErrorBody::new("unknown control action"),
        ));
    };
    match state.control.apply(control) {
        ControlOutcome::Applied => with_cors(StatusCode::NO_CONTENT.into_response()),
        // 409, not 403: nothing is wrong with the caller or the request — the
        // simulator is simply not in a state this button acts on, and it will be
        // the moment a solution starts it.
        ControlOutcome::NotStartedByASolution => with_cors(refuse(
            StatusCode::CONFLICT,
            ErrorBody::coded(
                codes::NOT_STARTED,
                "no solution has started this simulator yet: the run bar pauses and resumes a \
                 running scenario, and starting one is the solution's",
            ),
        )),
    }
}

/// The runner's shared state behind the lock the HTTP task and the publish loop
/// both hold.
///
/// A `std` mutex, not tokio's: neither holder awaits while holding it, and the
/// publish loop's critical section is one tick's bookkeeping.
pub struct SharedRuntime<T>(pub Arc<std::sync::Mutex<T>>);

impl<T> SnapshotSource for SharedRuntime<T>
where
    T: SnapshotSource + Send + 'static,
{
    fn snapshot(&self) -> SimSnapshot {
        // A panicked tick must not also take the read surface down — the whole
        // point of this endpoint is to be able to look at a run that went wrong.
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .snapshot()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jsonwebtoken::{EncodingKey, Header, encode};
    use serde::Serialize;

    const SECRET: &[u8] = b"shared-with-solution-and-fleet";

    #[derive(Serialize)]
    struct TestClaims {
        sub: String,
        role: String,
        token_type: &'static str,
        exp: i64,
    }

    /// A token for `role`. The spelling matters: it is the issuer's (the Solution
    /// Server's `ROLES`).
    fn token_as(role: &str, token_type: &'static str, expires_in_secs: i64) -> String {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("after epoch")
            .as_secs()
            .cast_signed();
        encode(
            &Header::default(),
            &TestClaims {
                sub: "00000000-0000-0000-0000-000000000001".to_string(),
                role: role.to_string(),
                token_type,
                exp: now + expires_in_secs,
            },
            &EncodingKey::from_secret(SECRET),
        )
        .expect("encode")
    }

    fn token(token_type: &'static str, expires_in_secs: i64) -> String {
        token_as("Developer", token_type, expires_in_secs)
    }

    fn headers(value: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(AUTHORIZATION, value.parse().expect("header value"));
        headers
    }

    fn verdict(secret: &[u8], header: &str) -> Result<(), Denial> {
        TokenVerifier::from_secret(secret).authorize(&headers(header))
    }

    #[test]
    fn a_valid_access_token_is_accepted() {
        assert_eq!(
            verdict(SECRET, &format!("Bearer {}", token("fleet_access", 300))),
            Ok(())
        );
    }

    /// Both allowed roles really are allowed — without this the suite would
    /// still pass if the list held only the one the other tests use.
    #[test]
    fn every_permitted_role_is_accepted() {
        for role in SIMULATION_ROLES {
            assert_eq!(
                verdict(
                    SECRET,
                    &format!("Bearer {}", token_as(role, "fleet_access", 300))
                ),
                Ok(()),
                "{role} should be allowed"
            );
        }
    }

    /// A perfectly valid token from a role that may not drive the simulator. 403, not
    /// 401: telling an Operator to log in again sends them round a loop that cannot
    /// succeed.
    #[test]
    fn a_role_outside_the_tier_is_forbidden() {
        for role in ["Operator", "Manager"] {
            assert_eq!(
                verdict(
                    SECRET,
                    &format!("Bearer {}", token_as(role, "fleet_access", 300))
                ),
                Err(Denial::Forbidden),
                "{role} should be refused"
            );
        }
    }

    /// Roles are compared exactly, as the issuer writes them. Spelled loosely here, the
    /// copies of this check drift apart in silence.
    #[test]
    fn a_role_in_the_wrong_case_is_forbidden() {
        assert_eq!(
            verdict(
                SECRET,
                &format!("Bearer {}", token_as("developer", "fleet_access", 300))
            ),
            Err(Denial::Forbidden)
        );
    }

    /// The guard that matters: no header must never fall through to the data.
    #[test]
    fn a_request_without_a_token_is_refused() {
        let verifier = TokenVerifier::from_secret(SECRET);
        assert_eq!(
            verifier.authorize(&HeaderMap::new()),
            Err(Denial::Unauthenticated)
        );
        assert_eq!(verdict(SECRET, "Bearer"), Err(Denial::Unauthenticated));
        assert_eq!(verdict(SECRET, "Basic abc"), Err(Denial::Unauthenticated));
    }

    /// A refresh token is a credential for minting, not for reading.
    #[test]
    fn a_refresh_token_is_refused() {
        assert_eq!(
            verdict(SECRET, &format!("Bearer {}", token("refresh", 300))),
            Err(Denial::Unauthenticated)
        );
    }

    /// Solution's own token stays with Solution; the console sends this server
    /// the fleet's.
    #[test]
    fn a_solution_access_token_is_refused() {
        assert_eq!(
            verdict(SECRET, &format!("Bearer {}", token("access", 300))),
            Err(Denial::Unauthenticated)
        );
    }

    #[test]
    fn an_expired_token_is_refused() {
        assert_eq!(
            verdict(SECRET, &format!("Bearer {}", token("fleet_access", -300))),
            Err(Denial::Unauthenticated)
        );
    }

    /// `iat`, when present, is a whole number of seconds: the Fleet reads it so, and a token
    /// it refuses must not work here.
    #[test]
    fn a_token_whose_iat_is_not_an_integer_is_refused() {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("after epoch")
            .as_secs()
            .cast_signed();
        for iat in [serde_json::json!("1700000000"), serde_json::json!(1.5)] {
            let token = encode(
                &Header::default(),
                &serde_json::json!({
                    "sub": "00000000-0000-0000-0000-000000000001",
                    "role": "Developer",
                    "token_type": "fleet_access",
                    "exp": now + 300,
                    "iat": iat,
                }),
                &EncodingKey::from_secret(SECRET),
            )
            .expect("encode");
            assert_eq!(
                verdict(SECRET, &format!("Bearer {token}")),
                Err(Denial::Unauthenticated),
                "iat {iat}"
            );
        }
    }

    /// A token minted with someone else's secret is not ours.
    #[test]
    fn a_foreign_signature_is_refused() {
        assert_eq!(
            verdict(
                b"a-different-secret",
                &format!("Bearer {}", token("fleet_access", 300))
            ),
            Err(Denial::Unauthenticated)
        );
    }

    /// An action we do not implement must not read as one we do — a console
    /// built against a newer vocabulary has to find out (404), not press a
    /// button that quietly does nothing.
    #[test]
    fn only_the_three_control_actions_parse() {
        assert_eq!(Control::parse("start"), Some(Control::Start));
        assert_eq!(Control::parse("stop"), Some(Control::Stop));
        assert_eq!(Control::parse("reset"), Some(Control::Reset));
        for unknown in ["", "pause", "Start", "restart", "reset/"] {
            assert_eq!(Control::parse(unknown), None, "`{unknown}` must not parse");
        }
    }

    /// Same token set as the Fleet's verifier: a payload the Fleet would reject must not
    /// slip in here.
    #[test]
    fn a_token_without_the_issuers_shape_is_refused() {
        #[derive(Serialize)]
        struct Thin {
            token_type: &'static str,
            exp: i64,
        }
        let thin = encode(
            &Header::default(),
            &Thin {
                token_type: "fleet_access",
                exp: 4_102_444_800,
            },
            &EncodingKey::from_secret(SECRET),
        )
        .expect("encode");
        assert_eq!(
            verdict(SECRET, &format!("Bearer {thin}")),
            Err(Denial::Unauthenticated)
        );
    }
}
