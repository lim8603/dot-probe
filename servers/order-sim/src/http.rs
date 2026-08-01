//! Read surface for the console's 오더 시뮬레이션 view (TASK-066 ②-a).
//!
//! The simulator publishes; until now nothing could *look* at it. Its
//! reservations, its recent publications and the 대조 counters lived in this
//! process's memory and its stdout, so the view the mockup describes had no
//! source at all.
//!
//! The console reaches this server **directly** (`ORDER_SIM_URL`), the same way
//! it reaches the Fleet's `/ws` and `/rewind` — routing it through the Solution
//! Server would put us in the middle of a system that is supposed to be outside
//! us, which is the one property that makes the stand-in worth having (#122).
//!
//! Authentication is the Solution Server's HS256 access token, verified here
//! exactly as the Fleet verifies it (ADR-029). The CORS header is what lets a
//! browser on another origin read this at all, and it is why loopback binding
//! would not be protection: any page the operator visits can reach 127.0.0.1.

use std::sync::Arc;

use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header::AUTHORIZATION};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode};
use serde::Deserialize;

use crate::SimSnapshot;

/// Anything that can produce a current snapshot — the runner's shared runtime.
pub trait SnapshotSource: Send + Sync {
    /// Read schedules, recent publications and counters from one instant.
    fn snapshot(&self) -> SimSnapshot;
}

/// Access vs refresh. Same wire spelling as the Solution Server's `TokenType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum TokenType {
    Access,
    Refresh,
}

/// The claims this server needs. Unknown ones are ignored.
///
/// `sub` is required but unused: it makes this verifier accept exactly the same
/// token set as the Fleet's (`ws_auth.rs`), so a token that works on one works
/// on the other. Three copies of this check now exist (Solution issues, Fleet
/// verifies, this verifies) — keeping them literally identical is what makes
/// the eventual extraction a no-op rather than a merge (이월 B23).
#[derive(Debug, Deserialize)]
struct Claims {
    #[allow(dead_code)]
    sub: uuid::Uuid,
    token_type: TokenType,
    /// Checked by `Validation` (`validate_exp` is on by default), not by us.
    #[allow(dead_code)]
    exp: i64,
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
    /// Build a verifier for tokens signed with `secret` (HS256, `exp` required).
    #[must_use]
    pub fn from_secret(secret: &[u8]) -> Self {
        Self {
            key: DecodingKey::from_secret(secret),
            validation: Validation::new(Algorithm::HS256),
        }
    }

    /// Whether an `Authorization: Bearer <jwt>` header carries a valid access
    /// token. A refresh token is a credential for minting, not for reading.
    fn accepts(&self, headers: &HeaderMap) -> bool {
        let Some(token) = headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
        else {
            return false;
        };
        decode::<Claims>(token.trim(), &self.key, &self.validation)
            .is_ok_and(|data| data.claims.token_type == TokenType::Access)
    }
}

#[derive(Clone)]
struct AppState {
    source: Arc<dyn SnapshotSource>,
    verifier: Arc<TokenVerifier>,
}

/// Build the router exposing `GET /state`.
///
/// `verifier` is a required argument rather than an `Option` so there is no
/// code path — production or test — that serves this unauthenticated.
pub fn router(source: Arc<dyn SnapshotSource>, verifier: Arc<TokenVerifier>) -> Router {
    Router::new()
        .route("/state", get(state_handler).options(preflight))
        .with_state(AppState { source, verifier })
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

/// The `Authorization` header makes the browser preflight the request.
async fn preflight() -> Response {
    let mut response = StatusCode::NO_CONTENT.into_response();
    let headers = response.headers_mut();
    headers.insert(
        axum::http::header::ACCESS_CONTROL_ALLOW_METHODS,
        axum::http::HeaderValue::from_static("GET, OPTIONS"),
    );
    headers.insert(
        axum::http::header::ACCESS_CONTROL_ALLOW_HEADERS,
        axum::http::HeaderValue::from_static("authorization"),
    );
    with_cors(response)
}

async fn state_handler(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if !state.verifier.accepts(&headers) {
        return with_cors((StatusCode::UNAUTHORIZED, "invalid or missing token").into_response());
    }
    with_cors(axum::Json(state.source.snapshot()).into_response())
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

    fn token(token_type: &'static str, expires_in_secs: i64) -> String {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("after epoch")
            .as_secs()
            .cast_signed();
        encode(
            &Header::default(),
            &TestClaims {
                sub: "00000000-0000-0000-0000-000000000001".to_string(),
                role: "developer".to_string(),
                token_type,
                exp: now + expires_in_secs,
            },
            &EncodingKey::from_secret(SECRET),
        )
        .expect("encode")
    }

    fn headers(value: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(AUTHORIZATION, value.parse().expect("header value"));
        headers
    }

    #[test]
    fn a_valid_access_token_is_accepted() {
        let verifier = TokenVerifier::from_secret(SECRET);
        assert!(verifier.accepts(&headers(&format!("Bearer {}", token("access", 300)))));
    }

    /// The guard that matters: no header must never fall through to the data.
    #[test]
    fn a_request_without_a_token_is_refused() {
        let verifier = TokenVerifier::from_secret(SECRET);
        assert!(!verifier.accepts(&HeaderMap::new()));
        assert!(!verifier.accepts(&headers("Bearer")));
        assert!(!verifier.accepts(&headers("Basic abc")));
    }

    /// A refresh token is a credential for minting, not for reading.
    #[test]
    fn a_refresh_token_is_refused() {
        let verifier = TokenVerifier::from_secret(SECRET);
        assert!(!verifier.accepts(&headers(&format!("Bearer {}", token("refresh", 300)))));
    }

    #[test]
    fn an_expired_token_is_refused() {
        let verifier = TokenVerifier::from_secret(SECRET);
        assert!(!verifier.accepts(&headers(&format!("Bearer {}", token("access", -300)))));
    }

    /// A token minted with someone else's secret is not ours.
    #[test]
    fn a_foreign_signature_is_refused() {
        let verifier = TokenVerifier::from_secret(b"a-different-secret");
        assert!(!verifier.accepts(&headers(&format!("Bearer {}", token("access", 300)))));
    }

    /// Same token set as the Fleet's verifier — a payload the Fleet would
    /// reject must not slip in here (이월 B23: 세 벌이 조용히 갈라지지 않게).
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
                token_type: "access",
                exp: 4_102_444_800,
            },
            &EncodingKey::from_secret(SECRET),
        )
        .expect("encode");
        let verifier = TokenVerifier::from_secret(SECRET);
        assert!(!verifier.accepts(&headers(&format!("Bearer {thin}"))));
    }
}
