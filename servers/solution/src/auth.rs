//! Authentication — password hashing, JWT issuance/verification, the
//! `AuthUser` request extractor, and the `/auth/*` routes (TASK-136).
//!
//! Tokens are stateless HS256 JWTs (`interface_contract` §5.2.1). Passwords are
//! bcrypt-hashed (`requirement_spec` §1.2.1). Repeated failures lock an account
//! for a configured window (BR-SOL-06).
//!
//! Logout is client-side token discard: a stateless JWT cannot be revoked
//! server-side without a denylist, which is a documented follow-up (a `jti`
//! blocklist or per-user token version). The endpoint exists so clients have a
//! single place to call and so the follow-up is additive.

use std::sync::LazyLock;

use axum::extract::{ConnectInfo, FromRequestParts, Request, State};
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use axum::http::{Method, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::app::AppState;
use crate::config::AuthConfig;
use crate::error::{ApiError, ApiResult};

/// The four roles of the RBAC model (`requirement_spec` SOL-USR-007).
pub(crate) const ROLES: [&str; 4] = ["Developer", "Administrator", "Manager", "Operator"];

/// Roles permitted to manage users (create/update/delete) — the privilege-
/// granting surface, so it is restricted beyond mere authentication.
pub(crate) const USER_ADMIN_ROLES: [&str; 2] = ["Developer", "Administrator"];

/// Roles permitted to write master data and solution definitions — the server
/// mirror of the client `solution:write` permission (`ui_spec` §7.1; #101 Master
/// decision: server tiers mirror the client matrix 1:1, per the #088
/// `users:manage` precedent).
pub(crate) const SOLUTION_WRITE_ROLES: [&str; 2] = ["Developer", "Administrator"];

/// Roles permitted to operate a solution (start/stop) — mirror of the client
/// `solution:operate` permission: Manager may operate but not edit definitions.
pub(crate) const SOLUTION_OPERATE_ROLES: [&str; 3] = ["Developer", "Administrator", "Manager"];

/// Minimum accepted password length.
pub(crate) const MIN_PASSWORD_LEN: usize = 8;

/// bcrypt hashes at most the first 72 bytes of input; longer passwords would be
/// silently truncated, so we reject them rather than accept a weakened secret.
pub(crate) const MAX_PASSWORD_BYTES: usize = 72;

/// Usernames that cannot be claimed through the API (TASK-058B): the bootstrap
/// admin account name plus the four role names, which would invite privilege
/// confusion (a user literally named `Administrator`). Compared
/// case-insensitively. The bootstrap seeder inserts `admin` directly via SQL,
/// so reserving it here makes that identity unsquattable.
pub(crate) const RESERVED_USERNAMES: [&str; 5] =
    ["admin", "administrator", "developer", "manager", "operator"];

/// Whether `role` is one of the four well-known roles.
pub(crate) fn valid_role(role: &str) -> bool {
    ROLES.contains(&role)
}

/// Whether `username` collides with a reserved name (case-insensitive).
pub(crate) fn reserved_username(username: &str) -> bool {
    RESERVED_USERNAMES
        .iter()
        .any(|reserved| username.eq_ignore_ascii_case(reserved))
}

/// Reject reserved usernames with a single, shared validation error so the
/// create and update paths cannot drift.
///
/// # Errors
///
/// [`ApiError::Validation`] if the username is reserved.
pub(crate) fn validate_username(username: &str) -> ApiResult<()> {
    if reserved_username(username) {
        return Err(ApiError::Validation(format!(
            "username '{username}' is reserved"
        )));
    }
    Ok(())
}

/// Enforce the password policy (`requirement_spec` §1.2.1): a minimum length and
/// bcrypt's 72-byte input ceiling (no silent truncation).
///
/// # Errors
///
/// [`ApiError::Validation`] if the password is too short or exceeds 72 bytes.
pub(crate) fn validate_password(password: &str) -> ApiResult<()> {
    if password.len() < MIN_PASSWORD_LEN {
        return Err(ApiError::Validation(format!(
            "password must be at least {MIN_PASSWORD_LEN} characters"
        )));
    }
    if password.len() > MAX_PASSWORD_BYTES {
        return Err(ApiError::Validation(format!(
            "password must not exceed {MAX_PASSWORD_BYTES} bytes"
        )));
    }
    Ok(())
}

/// A fixed bcrypt hash used to equalize login timing on the "no such user" path,
/// so a missing account costs the same bcrypt verify as a real one and cannot be
/// distinguished by response latency (username enumeration). Computed once.
static DUMMY_HASH: LazyLock<String> = LazyLock::new(|| {
    bcrypt::hash("timing-equalizer-not-a-real-password", bcrypt::DEFAULT_COST)
        .expect("hash dummy password")
});

// --- password hashing ------------------------------------------------------

/// Hash a plaintext password with bcrypt at the default cost.
///
/// # Errors
///
/// Returns [`ApiError::Internal`] if hashing fails (e.g. the password exceeds
/// bcrypt's 72-byte input limit).
pub(crate) fn hash_password(plaintext: &str) -> ApiResult<String> {
    bcrypt::hash(plaintext, bcrypt::DEFAULT_COST)
        .map_err(|e| ApiError::Internal(format!("password hashing failed: {e}")))
}

/// Verify a plaintext password against a stored bcrypt hash. A malformed stored
/// hash verifies as `false` rather than erroring, so a corrupt row cannot be
/// used to authenticate.
fn verify_password(plaintext: &str, hash: &str) -> bool {
    bcrypt::verify(plaintext, hash).unwrap_or(false)
}

// --- JWT -------------------------------------------------------------------

/// Which kind of token a set of claims represents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TokenType {
    /// Short-lived token authorizing API calls.
    Access,
    /// Long-lived token used only to mint fresh access tokens.
    Refresh,
}

/// JWT payload. `sub` is the user id; `role` is carried so authorization checks
/// need no database round-trip.
#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    pub sub: Uuid,
    pub role: String,
    pub token_type: TokenType,
    pub exp: i64,
    pub iat: i64,
}

/// Mint a signed token of `token_type` for `user_id`/`role`.
fn encode_token(
    config: &AuthConfig,
    user_id: Uuid,
    role: &str,
    token_type: TokenType,
) -> ApiResult<String> {
    let now = Utc::now().timestamp();
    let ttl = match token_type {
        TokenType::Access => config.access_ttl_secs,
        TokenType::Refresh => config.refresh_ttl_secs,
    };
    let claims = Claims {
        sub: user_id,
        role: role.to_owned(),
        token_type,
        iat: now,
        exp: now + ttl,
    };
    encode(
        &Header::new(Algorithm::HS256),
        &claims,
        &EncodingKey::from_secret(&config.secret),
    )
    .map_err(|e| ApiError::Internal(format!("token encoding failed: {e}")))
}

/// Verify `token`'s signature and expiry and confirm it is of `expected` type.
///
/// # Errors
///
/// Returns [`ApiError::Unauthorized`] if the token is malformed, expired,
/// signed with the wrong key, or of the wrong type.
pub(crate) fn decode_token(
    config: &AuthConfig,
    token: &str,
    expected: TokenType,
) -> ApiResult<Claims> {
    let data = decode::<Claims>(
        token,
        &DecodingKey::from_secret(&config.secret),
        &Validation::new(Algorithm::HS256),
    )
    .map_err(|e| ApiError::Unauthorized(format!("invalid token: {e}")))?;

    if data.claims.token_type != expected {
        return Err(ApiError::Unauthorized("wrong token type".to_owned()));
    }
    Ok(data.claims)
}

// --- AuthUser extractor ----------------------------------------------------

/// An authenticated caller, resolved from a valid `Authorization: Bearer`
/// access token. Handlers that need auth take this as an argument.
#[derive(Debug, Clone)]
pub struct AuthUser {
    pub user_id: Uuid,
    pub role: String,
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let header = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| ApiError::Unauthorized("missing Authorization header".to_owned()))?;
        let token = header
            .strip_prefix("Bearer ")
            .ok_or_else(|| ApiError::Unauthorized("expected Bearer token".to_owned()))?;
        let claims = decode_token(&state.auth, token.trim(), TokenType::Access)?;
        Ok(Self {
            user_id: claims.sub,
            role: claims.role,
        })
    }
}

// --- routes ----------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct LoginRequest {
    username: String,
    password: String,
}

#[derive(Debug, Deserialize)]
struct RefreshRequest {
    refresh_token: String,
}

#[derive(Debug, Serialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: String,
    token_type: &'static str,
    /// Access-token lifetime in seconds.
    expires_in: i64,
    /// Authenticated user's id — carried here so the client needs no follow-up
    /// `/auth/me` round-trip after login.
    user_id: Uuid,
    /// Authenticated user's role, same rationale as `user_id`.
    role: String,
}

/// Row shape needed to authenticate a login attempt. The failure counter is not
/// read here — it is incremented atomically via `RETURNING` on the wrong-password
/// path — so it is intentionally absent.
#[derive(sqlx::FromRow)]
struct AuthRow {
    id: Uuid,
    password_hash: String,
    role: String,
    state: String,
    locked_until: Option<chrono::DateTime<Utc>>,
}

/// Unauthenticated `/auth/*` routes — the only endpoints reachable without a
/// token: obtaining one (`login`) and rotating one (`refresh`).
pub fn public_routes() -> Router<AppState> {
    Router::new()
        .route("/auth/login", post(login))
        .route("/auth/refresh", post(refresh))
}

/// Authenticated `/auth/*` routes — mounted behind [`require_auth`].
pub fn protected_routes() -> Router<AppState> {
    Router::new()
        .route("/auth/logout", post(logout))
        .route("/auth/me", get(me))
}

/// Middleware that rejects any request lacking a valid Bearer access token, so
/// every route it wraps is authenticated. The resolved [`AuthUser`] is stashed
/// in request extensions for handlers that want it without re-parsing.
///
/// # Errors
///
/// [`ApiError::Unauthorized`] when the token is missing, malformed, or invalid.
pub async fn require_auth(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let (mut parts, body) = request.into_parts();
    let user = AuthUser::from_request_parts(&mut parts, &state).await?;
    request = Request::from_parts(parts, body);
    request.extensions_mut().insert(user);
    Ok(next.run(request).await)
}

/// Authorize a user-management action: only [`USER_ADMIN_ROLES`] may create,
/// modify, or delete accounts, closing the "any authenticated user grants
/// itself admin" escalation.
///
/// # Errors
///
/// [`ApiError::Unauthorized`] (403-equivalent) if the caller's role is not
/// permitted.
pub(crate) fn require_user_admin(user: &AuthUser) -> ApiResult<()> {
    if USER_ADMIN_ROLES.contains(&user.role.as_str()) {
        Ok(())
    } else {
        Err(ApiError::Forbidden(
            "user management requires an administrator role".to_owned(),
        ))
    }
}

/// Authorize a promotion or manual gate record: switching which solution is
/// live is an Administrator-only action (#092 Master decision — stricter than
/// the client-side Dev/Admin write tier; other solution writes have no
/// server-side role gate yet, see the #092 review backlog).
///
/// # Errors
///
/// [`ApiError::Forbidden`] if the caller is not an `Administrator`.
pub(crate) fn require_administrator(user: &AuthUser) -> ApiResult<()> {
    if user.role == "Administrator" {
        Ok(())
    } else {
        Err(ApiError::Forbidden(
            "promotion requires the Administrator role".to_owned(),
        ))
    }
}

/// Authorize installing, updating or reclaiming software on a host
/// (ADR-046, Master #141): **Administrator only**.
///
/// Deliberately stricter than the master-data write tier that the router group
/// already applies — so this narrows rather than duplicates. The split is
/// between two different risks: **registering a release into the catalog** is a
/// Developer action (nothing runs yet), while **putting it on a host** changes
/// what is running in the field.
///
/// Its own function rather than [`require_administrator`] because the message
/// is part of the contract — an operator told "promotion requires..." while
/// trying to install would go looking in the wrong place (#130: 안내 문자열도
/// 계약이다).
///
/// # Errors
///
/// [`ApiError::Forbidden`] if the caller is not an `Administrator`.
pub(crate) fn require_sw_install(user: &AuthUser) -> ApiResult<()> {
    if user.role == "Administrator" {
        Ok(())
    } else {
        Err(ApiError::Forbidden(
            "installing or updating software on a host requires the Administrator role".to_owned(),
        ))
    }
}

/// Authorize a master-data / solution-definition write: the server mirror of
/// the client `solution:write` permission (#101).
///
/// # Errors
///
/// [`ApiError::Forbidden`] if the caller's role is not in
/// [`SOLUTION_WRITE_ROLES`].
pub(crate) fn require_solution_write(user: &AuthUser) -> ApiResult<()> {
    if SOLUTION_WRITE_ROLES.contains(&user.role.as_str()) {
        Ok(())
    } else {
        Err(ApiError::Forbidden(
            "writing master data requires the Developer or Administrator role".to_owned(),
        ))
    }
}

/// Authorize a solution operation (start/stop): the server mirror of the
/// client `solution:operate` permission (#101).
///
/// # Errors
///
/// [`ApiError::Forbidden`] if the caller's role is not in
/// [`SOLUTION_OPERATE_ROLES`].
pub(crate) fn require_solution_operate(user: &AuthUser) -> ApiResult<()> {
    if SOLUTION_OPERATE_ROLES.contains(&user.role.as_str()) {
        Ok(())
    } else {
        Err(ApiError::Forbidden(
            "operating a solution requires the Developer, Administrator or Manager role".to_owned(),
        ))
    }
}

/// Middleware gating every mutating method on the master-data routers behind
/// the solution-write tier, so the ~30 write handlers don't each repeat the
/// check (#101). Reads the [`AuthUser`] stashed by [`require_auth`], which must
/// therefore be layered outside this middleware. GET/HEAD/OPTIONS pass through
/// — reads are open to every authenticated role (`ui_spec` §7.1).
///
/// # Errors
///
/// [`ApiError::Forbidden`] on a mutation from a role outside
/// [`SOLUTION_WRITE_ROLES`].
pub(crate) async fn require_master_write(
    request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let method = request.method();
    if !matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS) {
        let user = request
            .extensions()
            .get::<AuthUser>()
            .ok_or_else(|| ApiError::Unauthorized("missing authenticated user".to_owned()))?;
        require_solution_write(user)?;
    }
    Ok(next.run(request).await)
}

/// Middleware gating **every** method — reads included — on the simulation
/// domain routers behind the Developer/Administrator tier (IA-Q9, #131:
/// 시뮬레이션 표면은 읽기·제어 동일 등급). This is why those routers sit outside
/// the [`require_master_write`] group, whose GET pass-through would open reads
/// to every authenticated role.
///
/// # Errors
///
/// [`ApiError::Forbidden`] when the caller's role is outside
/// [`SOLUTION_WRITE_ROLES`].
pub(crate) async fn require_simulation_domain(
    request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let user = request
        .extensions()
        .get::<AuthUser>()
        .ok_or_else(|| ApiError::Unauthorized("missing authenticated user".to_owned()))?;
    if !SOLUTION_WRITE_ROLES.contains(&user.role.as_str()) {
        return Err(ApiError::Forbidden(
            "the simulation domain requires the Developer or Administrator role".to_owned(),
        ));
    }
    Ok(next.run(request).await)
}

/// Best-effort client IP for audit records (#097 B3): the rightmost
/// `X-Forwarded-For` hop that is not itself a trusted proxy, honored only when
/// the connecting peer is inside [`AuthConfig::trusted_proxies`] (#102 — an
/// untrusted peer can no longer spoof the audit trail by sending the header).
/// Falls back to the socket peer address stamped by
/// `into_make_service_with_connect_info`; `None` in test harnesses that drive
/// the router without a connection (there the header is honored — no peer
/// exists to distrust). Forensic context only, not a security control. Each
/// hop must parse as a real `IpAddr` (#101 Sage): arbitrary header text
/// otherwise flows into `audit_log.ip_address VARCHAR(45)`, and an oversized
/// value would abort the audited transaction — turning every audited mutation
/// into a header-triggerable 500.
#[derive(Debug, Clone)]
pub(crate) struct ClientIp(pub Option<String>);

impl<S: Send + Sync> FromRequestParts<S> for ClientIp
where
    AuthConfig: axum::extract::FromRef<S>,
{
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let config = <AuthConfig as axum::extract::FromRef<S>>::from_ref(state);
        let peer = parts
            .extensions
            // `PeerAddr` 은 평문 리스너와 TLS 리스너 양쪽에 대해 구현돼 있다 —
            // `SocketAddr` 을 쓰면 TLS 를 켠 순간 이 값이 비고, 감사 기록이
            // 조용히 클라이언트 IP 를 잃는다 (ADR-041).
            .get::<ConnectInfo<probe_tls::PeerAddr>>()
            .map(|info| info.0.0.ip());
        let forwarded = parts
            .headers
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok());
        Ok(Self(resolve_client_ip(
            peer,
            forwarded,
            &config.trusted_proxies,
        )))
    }
}

/// Resolve the audit client IP from the peer address + `X-Forwarded-For`.
///
/// The header is only honored when the peer is a trusted proxy (or absent —
/// harness case); the client is then the rightmost hop that is not itself a
/// trusted proxy. An unparseable hop stops the walk (nothing beyond it can be
/// trusted), falling back to the peer. Every address is canonicalized before
/// matching and recording (#102 Sage): a dual-stack listener (`[::]`) hands
/// IPv4 peers over as IPv4-mapped IPv6 (`::ffff:10.0.0.5`), which would never
/// match an IPv4 CIDR entry and silently disable the whole feature.
fn resolve_client_ip(
    peer: Option<std::net::IpAddr>,
    forwarded: Option<&str>,
    trusted: &[ipnet::IpNet],
) -> Option<String> {
    let peer = peer.map(|ip| ip.to_canonical());
    let in_trusted = |ip: &std::net::IpAddr| trusted.iter().any(|net| net.contains(ip));
    let peer_trusted = peer.as_ref().is_none_or(in_trusted);
    if peer_trusted {
        for hop in forwarded.unwrap_or_default().split(',').rev() {
            let hop = hop.trim();
            if hop.is_empty() {
                continue;
            }
            let Ok(ip) = hop.parse::<std::net::IpAddr>() else {
                break;
            };
            let ip = ip.to_canonical();
            if !in_trusted(&ip) {
                return Some(ip.to_string());
            }
        }
    }
    peer.map(|ip| ip.to_string())
}

/// `GET /api/v1/auth/me` — the authenticated caller's identity, resolved from
/// the access token (SOL-USR-002 "본인 정보"). Requires a valid Bearer token.
async fn me(user: AuthUser) -> Json<serde_json::Value> {
    Json(serde_json::json!({ "user_id": user.user_id, "role": user.role }))
}

/// Build the access + refresh token pair for an authenticated user.
fn issue_tokens(config: &AuthConfig, user_id: Uuid, role: &str) -> ApiResult<TokenResponse> {
    Ok(TokenResponse {
        access_token: encode_token(config, user_id, role, TokenType::Access)?,
        refresh_token: encode_token(config, user_id, role, TokenType::Refresh)?,
        token_type: "Bearer",
        expires_in: config.access_ttl_secs,
        user_id,
        role: role.to_owned(),
    })
}

/// `POST /api/v1/auth/login` — verify credentials, apply the lock policy, and
/// issue a token pair.
async fn login(
    State(state): State<AppState>,
    Json(body): Json<LoginRequest>,
) -> ApiResult<Json<TokenResponse>> {
    // Generic error for "no such user" and "wrong password" alike, so login
    // cannot be used to enumerate usernames.
    let invalid = || ApiError::Unauthorized("invalid username or password".to_owned());

    let Some(row) = sqlx::query_as::<_, AuthRow>(
        "SELECT id, password_hash, role, state, locked_until
         FROM users WHERE username = $1",
    )
    .bind(&body.username)
    .fetch_optional(&state.pool)
    .await?
    else {
        // No such user: still run one bcrypt verify against a dummy hash so the
        // response time matches a real account, defeating username enumeration.
        verify_password(&body.password, &DUMMY_HASH);
        return Err(invalid());
    };

    if row.state == "Deleted" {
        verify_password(&body.password, &DUMMY_HASH);
        return Err(invalid());
    }

    // Still within an active lock window (BR-SOL-06).
    if row.locked_until.is_some_and(|until| until > Utc::now()) {
        return Err(ApiError::Locked(
            "account temporarily locked; try again later".to_owned(),
        ));
    }

    if !verify_password(&body.password, &row.password_hash) {
        // Atomically increment the failure counter (RETURNING the new value) so
        // concurrent wrong-password attempts cannot race past the threshold via
        // lost updates.
        let failures: i32 = sqlx::query_scalar(
            "UPDATE users SET failed_login_count = failed_login_count + 1, updated_at = now()
             WHERE id = $1
             RETURNING failed_login_count",
        )
        .bind(row.id)
        .fetch_one(&state.pool)
        .await?;

        if failures >= state.auth.max_failed_logins {
            // Threshold reached — lock and reset the counter for the next window.
            let until = Utc::now() + chrono::Duration::seconds(state.auth.lock_duration_secs);
            sqlx::query(
                "UPDATE users SET failed_login_count = 0, locked_until = $2, updated_at = now()
                 WHERE id = $1",
            )
            .bind(row.id)
            .bind(until)
            .execute(&state.pool)
            .await?;
            return Err(ApiError::Locked(
                "too many failed attempts; account locked".to_owned(),
            ));
        }
        return Err(invalid());
    }

    // Success — clear any failure state.
    sqlx::query(
        "UPDATE users SET failed_login_count = 0, locked_until = NULL, updated_at = now()
         WHERE id = $1",
    )
    .bind(row.id)
    .execute(&state.pool)
    .await?;

    Ok(Json(issue_tokens(&state.auth, row.id, &row.role)?))
}

/// `POST /api/v1/auth/refresh` — exchange a valid refresh token for a fresh
/// token pair (refresh-token rotation). The user must still be active; the role
/// is re-read so a role change takes effect on the next refresh.
async fn refresh(
    State(state): State<AppState>,
    Json(body): Json<RefreshRequest>,
) -> ApiResult<Json<TokenResponse>> {
    let claims = decode_token(&state.auth, body.refresh_token.trim(), TokenType::Refresh)?;

    let (role, account_state, locked_until) =
        sqlx::query_as::<_, (String, String, Option<chrono::DateTime<Utc>>)>(
            "SELECT role, state, locked_until FROM users WHERE id = $1",
        )
        .bind(claims.sub)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| ApiError::Unauthorized("user no longer exists".to_owned()))?;
    if account_state == "Deleted" {
        return Err(ApiError::Unauthorized("account is disabled".to_owned()));
    }
    // A locked account must not be able to mint fresh tokens via refresh
    // (BR-SOL-06) — the lock has to cover token rotation, not just the password.
    if locked_until.is_some_and(|until| until > Utc::now()) {
        return Err(ApiError::Locked(
            "account temporarily locked; try again later".to_owned(),
        ));
    }

    Ok(Json(issue_tokens(&state.auth, claims.sub, &role)?))
}

/// `POST /api/v1/auth/logout` — stateless: the client discards its tokens.
/// Server-side revocation is a documented follow-up (see module docs).
async fn logout() -> StatusCode {
    StatusCode::NO_CONTENT
}

#[cfg(test)]
mod tests {
    use super::{
        AuthConfig, TokenType, decode_token, encode_token, hash_password, reserved_username,
        resolve_client_ip, valid_role, verify_password,
    };
    use uuid::Uuid;

    fn ip(s: &str) -> std::net::IpAddr {
        s.parse().unwrap()
    }

    fn nets(entries: &[&str]) -> Vec<ipnet::IpNet> {
        crate::config::parse_trusted_proxies(&entries.join(",")).unwrap()
    }

    /// An untrusted peer cannot spoof the audit trail via `X-Forwarded-For`.
    #[test]
    fn untrusted_peer_forwarded_for_is_ignored() {
        let got = resolve_client_ip(Some(ip("198.51.100.7")), Some("203.0.113.9"), &[]);
        assert_eq!(got, Some("198.51.100.7".to_owned()));
    }

    /// A trusted proxy's header is honored: rightmost hop that is not itself a
    /// trusted proxy wins (trusted hops appended by chained proxies are
    /// skipped).
    #[test]
    fn trusted_peer_takes_rightmost_untrusted_hop() {
        let trusted = nets(&["10.0.0.0/8"]);
        let got = resolve_client_ip(
            Some(ip("10.0.0.1")),
            Some("203.0.113.9, 10.0.0.2"),
            &trusted,
        );
        assert_eq!(got, Some("203.0.113.9".to_owned()));
    }

    /// No peer (test harness / router-driven request) keeps honoring the
    /// header — there is no connection to distrust.
    #[test]
    fn absent_peer_honors_forwarded_for() {
        let got = resolve_client_ip(None, Some("203.0.113.9"), &[]);
        assert_eq!(got, Some("203.0.113.9".to_owned()));
        assert_eq!(resolve_client_ip(None, None, &[]), None);
    }

    /// An unparseable hop stops the walk (#101 Sage: header text must never
    /// reach `audit_log.ip_address`), falling back to the peer.
    #[test]
    fn garbage_forwarded_for_falls_back_to_peer() {
        let trusted = nets(&["10.0.0.0/8"]);
        let got = resolve_client_ip(Some(ip("10.0.0.1")), Some("evil<script>"), &trusted);
        assert_eq!(got, Some("10.0.0.1".to_owned()));
    }

    /// A dual-stack listener hands IPv4 peers over as IPv4-mapped IPv6 —
    /// matching and recording must canonicalize, or an IPv4 CIDR entry never
    /// matches and the feature silently no-ops (#102 Sage).
    #[test]
    fn ipv4_mapped_peer_and_hops_are_canonicalized() {
        let trusted = nets(&["127.0.0.1"]);
        let got = resolve_client_ip(
            Some(ip("::ffff:127.0.0.1")),
            Some("::ffff:203.0.113.9"),
            &trusted,
        );
        assert_eq!(got, Some("203.0.113.9".to_owned()));
        // Untrusted mapped peer records canonically, header ignored.
        let got = resolve_client_ip(
            Some(ip("::ffff:198.51.100.7")),
            Some("203.0.113.9"),
            &trusted,
        );
        assert_eq!(got, Some("198.51.100.7".to_owned()));
    }

    #[test]
    fn password_hash_round_trips() {
        let hash = hash_password("hunter2").expect("hash");
        assert!(verify_password("hunter2", &hash));
        assert!(!verify_password("wrong", &hash));
    }

    #[test]
    fn malformed_hash_verifies_false() {
        assert!(!verify_password("anything", "not-a-bcrypt-hash"));
    }

    #[test]
    fn access_token_round_trips() {
        let cfg = AuthConfig::for_tests();
        let id = Uuid::new_v4();
        let token = encode_token(&cfg, id, "Operator", TokenType::Access).expect("encode");
        let claims = decode_token(&cfg, &token, TokenType::Access).expect("decode");
        assert_eq!(claims.sub, id);
        assert_eq!(claims.role, "Operator");
        assert_eq!(claims.token_type, TokenType::Access);
    }

    #[test]
    fn wrong_token_type_is_rejected() {
        let cfg = AuthConfig::for_tests();
        let token =
            encode_token(&cfg, Uuid::new_v4(), "Manager", TokenType::Refresh).expect("encode");
        assert!(decode_token(&cfg, &token, TokenType::Access).is_err());
    }

    #[test]
    fn token_from_another_secret_is_rejected() {
        let signer = AuthConfig::for_tests();
        let mut other = AuthConfig::for_tests();
        other.secret = b"a-completely-different-secret-key-value".to_vec();
        let token =
            encode_token(&signer, Uuid::new_v4(), "Developer", TokenType::Access).expect("encode");
        assert!(decode_token(&other, &token, TokenType::Access).is_err());
    }

    #[test]
    fn expired_token_is_rejected() {
        let mut cfg = AuthConfig::for_tests();
        // Past the default 60s validation leeway so it reads as expired.
        cfg.access_ttl_secs = -120;
        let token =
            encode_token(&cfg, Uuid::new_v4(), "Operator", TokenType::Access).expect("encode");
        assert!(decode_token(&cfg, &token, TokenType::Access).is_err());
    }

    #[test]
    fn role_validation() {
        assert!(valid_role("Administrator"));
        assert!(!valid_role("Superuser"));
    }

    /// Reserved names cover the bootstrap admin and all role names,
    /// case-insensitively; ordinary names pass.
    #[test]
    fn reserved_username_matching() {
        assert!(reserved_username("admin"));
        assert!(reserved_username("ADMIN"));
        assert!(reserved_username("Administrator"));
        assert!(reserved_username("developer"));
        assert!(reserved_username("Manager"));
        assert!(reserved_username("oPeRaToR"));
        assert!(!reserved_username("admin2"));
        assert!(!reserved_username("alice"));
    }
}
