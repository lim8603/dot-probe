//! What people do to the fleet's emergency stops over REST: stop one robot, release, resume.
//!
//! Each acts on the latch itself and does not wait for the fleet loop, which may be busy: the
//! robots' actors hear of it from the latch. See ADR-088.

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::header::AUTHORIZATION;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse as _, Response};
use uuid::Uuid;

use super::{WsState, administrator_required, refuse, token_refused, with_cors};
use crate::estop_latch::{LatchCause, Person, ReleaseRefused, ResumeRefused, StopScope};
use crate::estop_live::{ReleaseEstop, RobotStopped};
use crate::message_codes as codes;
use probe_rest::ErrorBody;

/// Who sent the request with these `headers`, or the refusal to answer with.
fn person(state: &WsState, headers: &HeaderMap) -> Result<Person, Response> {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    match state.auth.authenticate_bearer(authorization) {
        Ok(claims) => Ok(Person {
            sub: claims.sub.to_string(),
            role: claims.role,
        }),
        Err(e) => Err(token_refused(e)),
    }
}

/// Like [`person`], for what takes an administrator: `why` says so.
fn administrator(
    state: &WsState,
    headers: &HeaderMap,
    why: &'static str,
) -> Result<Person, Response> {
    let by = person(state, headers)?;
    if crate::ws_auth::role_at_least_administrator(&by.role) {
        Ok(by)
    } else {
        Err(administrator_required(why))
    }
}

/// `POST /robots/{id}/estop` — stops one robot at once and until it is released and resumed;
/// the others go on. Any access token, as releasing its breaker: stopping is open to all who
/// see it needed. A robot not heard is stopped once it is.
pub(super) async fn stop_robot_handler(
    State(state): State<WsState>,
    Path(robot): Path<Uuid>,
    headers: HeaderMap,
) -> Response {
    let by = match person(&state, &headers) {
        Ok(by) => by,
        Err(refusal) => return refusal,
    };
    let latch = &state.run.estop_latch;
    if !latch.has_robot(robot) {
        return refuse(
            StatusCode::NOT_FOUND,
            ErrorBody::coded(codes::UNKNOWN_ROBOT, "no such robot".to_owned()),
        );
    }
    tracing::warn!(%robot, sub = %by.sub, role = %by.role, "a person stops a robot");
    let scope = StopScope::Robot(robot);
    let (stop_id, _) = latch.stop(scope, LatchCause::RobotStoppedByPerson, by.into());
    with_cors((StatusCode::OK, axum::Json(RobotStopped { stop_id })).into_response())
}

/// `POST /estop/release` — releases one emergency stop, or every one where the body names
/// none. The robots let go of it and stand on: nobody moves, and nothing is dispatched to
/// them, before the resume. Administrator.
pub(super) async fn release_handler(
    State(state): State<WsState>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let why = "releasing the emergency stop requires Administrator";
    let by = match administrator(&state, &headers, why) {
        Ok(by) => by,
        Err(refusal) => return refusal,
    };
    // An older console sends no body.
    let asked = if body.is_empty() {
        Ok(ReleaseEstop::default())
    } else {
        serde_json::from_slice::<ReleaseEstop>(&body)
    };
    let stop = match asked {
        Ok(asked) => asked.stop_id,
        Err(e) => return refuse(StatusCode::BAD_REQUEST, ErrorBody::new(e.to_string())),
    };
    let released = state.run.estop_latch.release(stop, by.clone());
    let (status, code, e) = match released {
        Ok(()) => {
            tracing::warn!(?stop, sub = %by.sub, role = %by.role, "emergency stop released");
            return with_cors(StatusCode::OK.into_response());
        }
        Err(e @ ReleaseRefused::NotEngaged) => (StatusCode::CONFLICT, codes::NO_ESTOP_LATCHED, e),
        Err(e @ ReleaseRefused::Unread) => {
            (StatusCode::SERVICE_UNAVAILABLE, codes::ESTOP_UNREAD, e)
        }
    };
    refuse(status, ErrorBody::coded(code, e.to_string()))
}

/// `POST /estop/resume` — lets the robots of every released stop go on, each when it finds it
/// safe. Refused while a stop of the whole fleet is in force. Administrator.
pub(super) async fn resume_handler(State(state): State<WsState>, headers: HeaderMap) -> Response {
    let why = "resuming after an emergency stop requires Administrator";
    let by = match administrator(&state, &headers, why) {
        Ok(by) => by,
        Err(refusal) => return refusal,
    };
    let resumed = state.run.estop_latch.resume(by.clone());
    let (status, code, e) = match resumed {
        Ok(()) => {
            tracing::warn!(sub = %by.sub, role = %by.role, "the robots are resumed after an emergency stop");
            return with_cors(StatusCode::OK.into_response());
        }
        Err(e @ ResumeRefused::NotReleased) => (StatusCode::CONFLICT, codes::ESTOP_NOT_RELEASED, e),
        Err(e @ ResumeRefused::NothingReleased) => {
            (StatusCode::CONFLICT, codes::NO_ESTOP_RELEASED, e)
        }
        Err(e @ ResumeRefused::Unread) => (StatusCode::SERVICE_UNAVAILABLE, codes::ESTOP_UNREAD, e),
    };
    refuse(status, ErrorBody::coded(code, e.to_string()))
}
