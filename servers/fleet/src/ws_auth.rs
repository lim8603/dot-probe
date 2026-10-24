//! Handshake authentication for the `/ws` fanout (ADR-029).
//!
//! The console reaches the Fleet Server over a browser `WebSocket`, which cannot
//! carry an `Authorization` header — the only client-controlled header in the
//! handshake is `Sec-WebSocket-Protocol`. The access token therefore rides as a
//! second subprotocol entry (`bearer.<jwt>`) next to the real one
//! ([`WS_SUBPROTOCOL`]), so the credential never lands in a URL, an access log,
//! or a `Referer`.
//!
//! Fleet is **not** the token issuer: the Solution Server mints HS256 access
//! tokens (`servers/solution/src/auth.rs`) and Fleet verifies them with the same
//! `JWT_SECRET`. That shared secret means a compromised Fleet could also *mint*
//! tokens. That is accepted because both servers are one deployment trust
//! domain; the asymmetric split (Solution signs, Fleet only verifies) is the
//! planned follow-up. See ADR-029.
//!
//! Only the [`TokenType::FleetAccess`] type is accepted. Solution's own access
//! token is refused, so the console never sends it here: the address it reaches
//! a fleet at comes from master data, and whoever answers there must not be
//! handed a credential for Solution's API. A refresh token is a credential for
//! minting, not for reading the fleet.

use std::time::{SystemTime, UNIX_EPOCH};

use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode};
use serde::Deserialize;
use uuid::Uuid;

/// The subprotocol the server speaks. The client must offer it and the server
/// echoes it back; a browser fails the connection if it offered subprotocols and
/// the server selects none.
pub const WS_SUBPROTOCOL: &str = "probe.fleet.v1";

/// Prefix marking the credential-bearing subprotocol entry.
pub const BEARER_PREFIX: &str = "bearer.";

/// Close code sent when an authenticated socket reaches its token's `exp`.
/// In the private range (4000–4999) so it cannot collide with a protocol code;
/// the client reads it as "refresh and reconnect", not "the server is down".
pub const CLOSE_TOKEN_EXPIRED: u16 = 4401;

/// Which kind of token a set of claims represents. Mirrors the Solution
/// Server's `TokenType` — same wire spelling, so the two must move together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TokenType {
    /// Short-lived token authorizing API calls.
    Access,
    /// Long-lived token used only to mint fresh access tokens.
    Refresh,
    /// The token Solution issues for the servers beside it; the one this
    /// server takes.
    FleetAccess,
}

/// The subset of the Solution Server's JWT payload Fleet needs. Unknown claims
/// are ignored, so the issuer can add fields without breaking this verifier.
#[derive(Debug, Deserialize)]
pub struct WsClaims {
    /// User id.
    pub sub: Uuid,
    /// The caller's role (a `ROLE_LADDER` rung), checked by the write gates.
    pub role: String,
    /// Which kind of token; only [`TokenType::FleetAccess`] gets through.
    pub token_type: TokenType,
    /// Expiry (Unix seconds).
    pub exp: i64,
    /// Issued at (Unix seconds), by the issuer's clock.
    #[serde(default)]
    pub iat: i64,
}

/// How far the issuer's clock (Solution) and this host's may differ before a
/// token reads as expired or not yet issued. Stated here rather than left to
/// the library default: two hosts' clocks are compared, and the gap is theirs
/// to keep inside it (time synchronisation, TASK-194).
pub const CLOCK_LEEWAY_S: u64 = 60;

/// How far ahead of this host's clock the issuer's clock reads, when more than
/// the leeway: a token issued in this host's future.
#[must_use]
pub fn issuer_clock_ahead_s(iat: i64, now: i64) -> Option<i64> {
    let ahead = iat.saturating_sub(now);
    (ahead > i64::try_from(CLOCK_LEEWAY_S).unwrap_or(i64::MAX)).then_some(ahead)
}

/// Unix seconds by this host's clock.
fn now_s() -> i64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    i64::try_from(now).unwrap_or(i64::MAX)
}

/// Unix second of the last clock warning, so a skewed pair of hosts warns
/// once a minute, not on every request.
static LAST_CLOCK_WARNING: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

fn warn_about_clocks(now: i64, message: std::fmt::Arguments<'_>) {
    use std::sync::atomic::Ordering;
    let last = LAST_CLOCK_WARNING.load(Ordering::Relaxed);
    if now.saturating_sub(last) >= 60
        && LAST_CLOCK_WARNING
            .compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
    {
        tracing::warn!("{message}");
    }
}

/// Why a handshake was refused. Every variant answers `401` — the distinction
/// exists for the server log, not for the client, which must not learn whether
/// a token was merely of the wrong type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WsAuthError {
    /// No `bearer.<jwt>` entry among the offered subprotocols.
    MissingToken,
    /// Malformed, expired, or wrongly signed.
    InvalidToken,
    /// Well-formed but a refresh token.
    WrongTokenType,
}

impl WsAuthError {
    /// A short reason for the response body / log line.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MissingToken => "missing bearer subprotocol",
            Self::InvalidToken => "invalid token",
            Self::WrongTokenType => "wrong token type",
        }
    }
}

impl std::fmt::Display for WsAuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::error::Error for WsAuthError {}

/// The role ladder, most to least privileged, mirroring the Solution Server's
/// `ROLES` (the source of truth).
///
/// Roles are inclusive: a request is authorized at a rung if its role is that
/// rung or higher (Developer includes Administrator includes Manager includes
/// Operator). Fleet only needs this for the few write surfaces it owns (the
/// retention settings, software update orders); reads take any access token.
const ROLE_LADDER: [&str; 4] = ["Developer", "Administrator", "Manager", "Operator"];

/// Rank of a role string — lower is more privileged (0 = Developer). An unknown
/// role ranks below every real one, so an unrecognized token never clears a
/// minimum-rank gate.
fn role_rank(role: &str) -> usize {
    ROLE_LADDER
        .iter()
        .position(|r| *r == role)
        .unwrap_or(ROLE_LADDER.len())
}

/// Whether `role` is at least Administrator (Developer or Administrator), the
/// rung server-side settings writes require. Mirrors the Solution Server's
/// `require_administrator`.
#[must_use]
pub fn role_at_least_administrator(role: &str) -> bool {
    role_rank(role) <= role_rank("Administrator")
}

/// Verifier for `/ws` handshakes, built once from the shared HMAC secret.
pub struct WsAuth {
    key: DecodingKey,
    validation: Validation,
}

impl std::fmt::Debug for WsAuth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print the key material.
        f.debug_struct("WsAuth").finish_non_exhaustive()
    }
}

impl WsAuth {
    /// Build a verifier for tokens signed with `secret` (HS256, `exp` required).
    #[must_use]
    pub fn from_secret(secret: &[u8]) -> Self {
        let mut validation = Validation::new(Algorithm::HS256);
        validation.leeway = CLOCK_LEEWAY_S;
        Self {
            key: DecodingKey::from_secret(secret),
            validation,
        }
    }

    /// Authenticate a handshake from the raw `Sec-WebSocket-Protocol` header.
    ///
    /// # Errors
    ///
    /// [`WsAuthError`] when no credential is offered, the token fails
    /// signature/expiry validation, or it is not an access token.
    pub fn authenticate(&self, protocols: Option<&str>) -> Result<WsClaims, WsAuthError> {
        let token = bearer_token(protocols.unwrap_or_default()).ok_or(WsAuthError::MissingToken)?;
        self.verify(token)
    }

    /// Authenticate a REST request from its `Authorization` header value
    /// (`Bearer <jwt>`). Same token, same rules as the fanout handshake — the
    /// subprotocol detour exists only because a browser `WebSocket` cannot set
    /// this header; plain HTTP (the rewind, timeline and settings routes) can.
    ///
    /// # Errors
    ///
    /// [`WsAuthError`] when the header is absent or not a bearer credential,
    /// the token fails signature/expiry validation, or it is not an access
    /// token.
    pub fn authenticate_bearer(
        &self,
        authorization: Option<&str>,
    ) -> Result<WsClaims, WsAuthError> {
        let token = authorization
            .and_then(|h| h.strip_prefix("Bearer "))
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .ok_or(WsAuthError::MissingToken)?;
        self.verify(token)
    }

    /// Decode + validate one JWT and require the fleet's access type. A token issued in
    /// this host's future, or refused as expired, is logged with the clock
    /// reading that decided it: when two hosts' clocks drift apart, every token
    /// fails at once and nothing else says why.
    fn verify(&self, token: &str) -> Result<WsClaims, WsAuthError> {
        let now = now_s();
        let data = match decode::<WsClaims>(token, &self.key, &self.validation) {
            Ok(data) => data,
            Err(e) => {
                if matches!(e.kind(), jsonwebtoken::errors::ErrorKind::ExpiredSignature) {
                    self.explain_expiry(token, now);
                }
                return Err(WsAuthError::InvalidToken);
            }
        };
        if let Some(ahead) = issuer_clock_ahead_s(data.claims.iat, now) {
            warn_about_clocks(
                now,
                format_args!(
                    "a token was issued {ahead}s in this host's future: the issuer's clock is ahead \
                     of this one, so tokens stay valid that much longer (time synchronisation)"
                ),
            );
        }
        if data.claims.token_type != TokenType::FleetAccess {
            return Err(WsAuthError::WrongTokenType);
        }
        Ok(data.claims)
    }
}

impl WsAuth {
    /// Log how old an expired token was by this host's clock.
    fn explain_expiry(&self, token: &str, now: i64) {
        let mut lenient = self.validation.clone();
        lenient.validate_exp = false;
        let Ok(data) = decode::<WsClaims>(token, &self.key, &lenient) else {
            return;
        };
        let WsClaims { iat, exp, .. } = data.claims;
        warn_about_clocks(
            now,
            format_args!(
                "a token expired {}s ago by this host's clock (issued {}s ago, lifetime {}s); \
                 when fresh tokens fail this way the issuer's clock is behind this one \
                 (time synchronisation)",
                now.saturating_sub(exp),
                now.saturating_sub(iat),
                exp.saturating_sub(iat)
            ),
        );
    }
}

/// Pull the `bearer.<jwt>` entry out of an offered subprotocol list.
///
/// The header is a comma-separated list of tokens; browsers send it verbatim in
/// the order the client listed them, so the credential is found by prefix rather
/// than by position.
fn bearer_token(header: &str) -> Option<&str> {
    header.split(',').find_map(|entry| {
        let entry = entry.trim();
        entry
            .strip_prefix(BEARER_PREFIX)
            .filter(|token| !token.is_empty())
    })
}

/// Seconds remaining until `exp`, saturating at zero for an already-expired
/// claim. Used to schedule the [`CLOSE_TOKEN_EXPIRED`] close.
#[must_use]
pub fn seconds_until(exp: i64) -> u64 {
    u64::try_from(exp.saturating_sub(now_s())).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::{
        BEARER_PREFIX, CLOCK_LEEWAY_S, TokenType, WsAuth, WsAuthError, bearer_token,
        issuer_clock_ahead_s, seconds_until,
    };
    use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
    use serde::Serialize;
    use uuid::Uuid;

    const SECRET: &[u8] = b"test-secret-please-do-not-use-in-prod";

    /// The issuer's payload as it appears on the wire — `token_type` is spelled
    /// out rather than reusing [`TokenType`], so a rename on our side cannot
    /// silently rewrite the fixture too.
    #[derive(Serialize)]
    struct TestClaims {
        sub: Uuid,
        role: String,
        token_type: &'static str,
        exp: i64,
        iat: i64,
    }

    fn token(token_type: &'static str, ttl_secs: i64) -> String {
        let now = chrono_now();
        let claims = TestClaims {
            sub: Uuid::new_v4(),
            role: "Operator".to_owned(),
            token_type,
            exp: now + ttl_secs,
            iat: now,
        };
        encode(
            &Header::new(Algorithm::HS256),
            &claims,
            &EncodingKey::from_secret(SECRET),
        )
        .expect("encode")
    }

    fn chrono_now() -> i64 {
        i64::try_from(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system clock after epoch")
                .as_secs(),
        )
        .expect("timestamp fits i64")
    }

    fn offered(token: &str) -> String {
        format!("{}, {BEARER_PREFIX}{token}", super::WS_SUBPROTOCOL)
    }

    #[test]
    fn a_valid_access_token_authenticates() {
        let auth = WsAuth::from_secret(SECRET);
        let claims = auth
            .authenticate(Some(&offered(&token("fleet_access", 900))))
            .expect("authenticated");
        assert_eq!(claims.role, "Operator");
        assert_eq!(claims.token_type, TokenType::FleetAccess);
    }

    /// Solution's own token is never sent to a fleet address, so it must not
    /// open one either.
    #[test]
    fn a_solution_access_token_is_refused() {
        let auth = WsAuth::from_secret(SECRET);
        let got = auth.authenticate(Some(&offered(&token("access", 900))));
        assert_eq!(got.unwrap_err(), WsAuthError::WrongTokenType);
        assert_eq!(
            auth.authenticate_bearer(Some(&format!("Bearer {}", token("access", 900))))
                .unwrap_err(),
            WsAuthError::WrongTokenType
        );
    }

    /// The fanout is not a minting surface — a refresh token must not open it.
    #[test]
    fn a_refresh_token_is_refused() {
        let auth = WsAuth::from_secret(SECRET);
        let got = auth.authenticate(Some(&offered(&token("refresh", 900))));
        assert_eq!(got.unwrap_err(), WsAuthError::WrongTokenType);
    }

    #[test]
    fn an_expired_token_is_refused() {
        let auth = WsAuth::from_secret(SECRET);
        // Past the 60s default leeway so it reads as expired.
        let got = auth.authenticate(Some(&offered(&token("fleet_access", -120))));
        assert_eq!(got.unwrap_err(), WsAuthError::InvalidToken);
    }

    #[test]
    fn a_token_signed_with_another_secret_is_refused() {
        let auth = WsAuth::from_secret(b"a-completely-different-secret-key-value");
        let got = auth.authenticate(Some(&offered(&token("fleet_access", 900))));
        assert_eq!(got.unwrap_err(), WsAuthError::InvalidToken);
    }

    /// A handshake that offers no credential fails rather than falling through
    /// to an open fanout.
    #[test]
    fn no_credential_is_refused() {
        let auth = WsAuth::from_secret(SECRET);
        assert_eq!(
            auth.authenticate(None).unwrap_err(),
            WsAuthError::MissingToken
        );
        assert_eq!(
            auth.authenticate(Some(super::WS_SUBPROTOCOL)).unwrap_err(),
            WsAuthError::MissingToken
        );
        assert_eq!(
            auth.authenticate(Some("probe.fleet.v1, bearer."))
                .unwrap_err(),
            WsAuthError::MissingToken
        );
    }

    /// Browsers send the list in the client's order, and a proxy may respace it.
    #[test]
    fn the_credential_is_found_by_prefix_not_position() {
        assert_eq!(bearer_token("probe.fleet.v1,bearer.abc"), Some("abc"));
        assert_eq!(bearer_token("bearer.abc, probe.fleet.v1"), Some("abc"));
        assert_eq!(
            bearer_token("  probe.fleet.v1 ,  bearer.abc  "),
            Some("abc")
        );
        assert_eq!(bearer_token("probe.fleet.v1"), None);
    }

    /// REST reads take the same token over the header a browser *can* set.
    #[test]
    fn a_bearer_header_authenticates_and_shares_the_rules() {
        let auth = WsAuth::from_secret(SECRET);
        let claims = auth
            .authenticate_bearer(Some(&format!("Bearer {}", token("fleet_access", 900))))
            .expect("authenticated");
        assert_eq!(claims.token_type, TokenType::FleetAccess);

        // Same refusals as the handshake: refresh type, absence, wrong scheme.
        assert_eq!(
            auth.authenticate_bearer(Some(&format!("Bearer {}", token("refresh", 900))))
                .unwrap_err(),
            WsAuthError::WrongTokenType
        );
        assert_eq!(
            auth.authenticate_bearer(None).unwrap_err(),
            WsAuthError::MissingToken
        );
        assert_eq!(
            auth.authenticate_bearer(Some("Basic abc")).unwrap_err(),
            WsAuthError::MissingToken
        );
        assert_eq!(
            auth.authenticate_bearer(Some("Bearer ")).unwrap_err(),
            WsAuthError::MissingToken
        );
    }

    /// The settings write gate: Developer/Administrator clear it, Manager/
    /// Operator and unknown roles do not (mirrors the Solution ladder).
    #[test]
    fn administrator_gate_follows_the_ladder() {
        use super::role_at_least_administrator as ok;
        assert!(ok("Developer"));
        assert!(ok("Administrator"));
        assert!(!ok("Manager"));
        assert!(!ok("Operator"));
        assert!(!ok("Nonsense"), "an unknown role clears nothing");
    }

    #[test]
    fn remaining_lifetime_saturates_at_zero() {
        assert_eq!(seconds_until(0), 0);
        assert_eq!(seconds_until(i64::MIN), 0);
        assert!(seconds_until(chrono_now() + 100) > 90);
    }

    /// A token from an issuer whose clock runs ahead still passes, and the gap
    /// is measured; within the leeway it is not reported.
    #[test]
    fn an_issuer_clock_ahead_is_measured_past_the_leeway() {
        let leeway = i64::try_from(CLOCK_LEEWAY_S).expect("fits");
        assert_eq!(issuer_clock_ahead_s(1_000 + 600, 1_000), Some(600));
        assert_eq!(issuer_clock_ahead_s(1_000 + leeway, 1_000), None);
        assert_eq!(issuer_clock_ahead_s(900, 1_000), None);
    }
}
