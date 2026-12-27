//! Authentication — password hashing, JWT issuance/verification, the
//! `AuthUser` request extractor, and the `/auth/*` routes.
//!
//! Tokens are stateless HS256 JWTs (`interface_contract` §5.2.1). Passwords are
//! bcrypt-hashed (`requirement_spec` §1.2.1). Repeated failures lock an account
//! for a configured window (BR-SOL-06).
//!
//! Logout is client-side token discard: a stateless JWT cannot be revoked
//! server-side without a denylist (a `jti` blocklist or per-user token version),
//! which is not built yet. The endpoint exists so clients have a single place to
//! call and so adding revocation later is additive.

use std::sync::LazyLock;

use axum::extract::{ConnectInfo, FromRequestParts, Request, State};
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use axum::http::{Method, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::Utc;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use probe_auth::TokenVerifier;
pub use probe_auth::{Claims, TokenType};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::app::AppState;
use crate::config::AuthConfig;
use crate::entities::settings::auth_in_force;
use crate::error::{ApiError, ApiResult};
use crate::message_codes as codes;

/// The four roles of the RBAC model (`requirement_spec` SOL-USR-007), ordered
/// **from most to least privileged**.
///
/// The model is a total order with inclusion: Developer ⊃ Administrator ⊃
/// Manager ⊃ Operator. Four inclusive tiers keep authorization simple: every rule
/// in this file is one **minimum rank**, so no exception vocabulary is needed.
/// "Developer only" is not a special case either; it is the minimum rank that
/// happens to sit at the top.
///
/// ⚠ **The order of this array is the ladder.** Writing `role == "X"` bypasses
/// it and silently drops every role above X. Compare through [`role_at_least`].
pub(crate) const ROLES: [&str; 4] = ["Developer", "Administrator", "Manager", "Operator"];

/// Managing users, promoting a solution, and installing software on a host share
/// one rung: **Administrator and above**.
///
/// Promotion is not stricter than master-data write. Under inclusion,
/// "Administrator only" *means* Administrator and Developer.
pub(crate) const MIN_ADMINISTRATOR: &str = "Administrator";

/// Operating a solution (start/stop) reaches one rung lower: a Manager may run a
/// solution without being able to edit its definition.
pub(crate) const MIN_MANAGER: &str = "Manager";

/// Registering a package or release into the catalog is the one action an
/// **Administrator cannot** do. Nothing runs as a result of it — it is a
/// development artifact reaching the shelf, which is why the ladder's top rung
/// owns it.
pub(crate) const MIN_DEVELOPER: &str = "Developer";

/// The bottom of the ladder, which an account that signed up holds until it is activated.
pub(crate) const LOWEST_ROLE: &str = "Operator";

/// `users.state` of an account that may sign in.
pub(crate) const STATE_ACTIVE: &str = "Active";

/// `users.state` of an account that signed up and waits for an administrator to activate it.
pub(crate) const STATE_INACTIVE: &str = "Inactive";

/// The longest username, in characters: the column's width.
pub(crate) const MAX_USERNAME_CHARS: usize = 100;

/// Minimum accepted password length.
pub(crate) const MIN_PASSWORD_LEN: usize = 8;

/// bcrypt hashes at most the first 72 bytes of input; longer passwords would be
/// silently truncated, so we reject them rather than accept a weakened secret.
pub(crate) const MAX_PASSWORD_BYTES: usize = 72;

/// Usernames that cannot be claimed through the API: the default bootstrap seat
/// names (`admin`, `developer`) plus the role names, which would invite privilege
/// confusion (a user literally named `Administrator`). Compared
/// case-insensitively. The bootstrap seeder inserts its seats directly via SQL,
/// so reserving the default names here keeps those identities unsquattable.
pub(crate) const RESERVED_USERNAMES: [&str; 5] =
    ["admin", "administrator", "developer", "manager", "operator"];

/// Whether `role` is one of the four well-known roles.
pub(crate) fn valid_role(role: &str) -> bool {
    ROLES.contains(&role)
}

/// Ladder position of `role` — **lower is more privileged**. `None` for an
/// unknown role.
fn rank(role: &str) -> Option<usize> {
    ROLES.iter().position(|known| *known == role)
}

/// Whether `role` sits at or above `minimum` on the [`ROLES`] ladder.
///
/// An unknown role is never authorized: a typo'd or retired name must fail
/// closed rather than slip past a comparison it never matches.
pub(crate) fn role_at_least(role: &str, minimum: &str) -> bool {
    match (rank(role), rank(minimum)) {
        (Some(actual), Some(floor)) => actual <= floor,
        _ => false,
    }
}

/// The single place a role meets a tier. Every named guard below delegates here,
/// so inclusion holds by construction rather than by each author remembering it.
///
/// `code` and `message` stay per-caller because the wording is part of the
/// contract: an operator told *"promotion requires…"* while trying to install
/// would go looking in the wrong place.
pub(crate) fn require_min_role(
    user: &AuthUser,
    minimum: &str,
    code: &str,
    message: &str,
) -> ApiResult<()> {
    if role_at_least(&user.role, minimum) {
        Ok(())
    } else {
        Err(ApiError::coded(StatusCode::FORBIDDEN, code, [], message))
    }
}

/// Whether `username` collides with a reserved name (case-insensitive).
pub(crate) fn reserved_username(username: &str) -> bool {
    RESERVED_USERNAMES
        .iter()
        .any(|reserved| username.eq_ignore_ascii_case(reserved))
}

/// Reject a username nobody could type at login again, blank, too long, or with spaces around
/// it or control characters in it, and the reserved ones, with a single, shared validation
/// error so the paths that take one cannot drift.
///
/// # Errors
///
/// [`ApiError::Validation`] if the username is of no use or reserved.
pub(crate) fn validate_username(username: &str) -> ApiResult<()> {
    if username.is_empty()
        || username.trim() != username
        || username.chars().any(char::is_control)
        || username.chars().count() > MAX_USERNAME_CHARS
    {
        return Err(ApiError::coded(
            StatusCode::UNPROCESSABLE_ENTITY,
            codes::USER_USERNAME_INVALID,
            [("max", MAX_USERNAME_CHARS.to_string())],
            format!(
                "a username has 1 to {MAX_USERNAME_CHARS} characters, with no space at either end"
            ),
        ));
    }
    if reserved_username(username) {
        return Err(ApiError::coded(
            StatusCode::UNPROCESSABLE_ENTITY,
            codes::USER_USERNAME_RESERVED,
            [("username", username.to_owned())],
            format!("username '{username}' is reserved"),
        ));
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
        return Err(ApiError::coded(
            StatusCode::UNPROCESSABLE_ENTITY,
            codes::USER_PASSWORD_TOO_SHORT,
            [("min", MIN_PASSWORD_LEN.to_string())],
            format!("password must be at least {MIN_PASSWORD_LEN} characters"),
        ));
    }
    if password.len() > MAX_PASSWORD_BYTES {
        return Err(ApiError::coded(
            StatusCode::UNPROCESSABLE_ENTITY,
            codes::USER_PASSWORD_TOO_LONG,
            [("max", MAX_PASSWORD_BYTES.to_string())],
            format!("password must not exceed {MAX_PASSWORD_BYTES} bytes"),
        ));
    }
    Ok(())
}

/// A fixed bcrypt hash used to equalize login timing on the "no such user" path,
/// so a missing account costs the same bcrypt verify as a real one and cannot be
/// distinguished by response latency (username enumeration). Computed once.
#[expect(
    clippy::expect_used,
    reason = "unreachable: bcrypt::hash fails only on an out-of-range cost, and DEFAULT_COST is in range by construction. A LazyLock initialiser has no Result to return."
)]
static DUMMY_HASH: LazyLock<String> = LazyLock::new(|| {
    bcrypt::hash("timing-equalizer-not-a-real-password", bcrypt::DEFAULT_COST)
        .expect("hash dummy password")
});

// --- password hashing ------------------------------------------------------

/// Hash a plaintext password with bcrypt at the default cost.
///
/// Run on the blocking pool: at the default cost one hash is a few hundred
/// milliseconds of CPU, which on a runtime worker would hold up every request
/// and stream scheduled beside it.
///
/// # Errors
///
/// Returns [`ApiError::Internal`] if hashing fails (e.g. the password exceeds
/// bcrypt's 72-byte input limit).
pub(crate) async fn hash_password(plaintext: &str) -> ApiResult<String> {
    let plaintext = plaintext.to_owned();
    tokio::task::spawn_blocking(move || bcrypt::hash(plaintext, bcrypt::DEFAULT_COST))
        .await
        .map_err(|e| ApiError::Internal(format!("password hashing failed: {e}")))?
        .map_err(|e| ApiError::Internal(format!("password hashing failed: {e}")))
}

/// Verify a plaintext password against a stored bcrypt hash, on the blocking
/// pool as [`hash_password`] is. A malformed stored hash verifies as `false`
/// rather than erroring, so a corrupt row cannot be used to authenticate.
async fn verify_password(plaintext: &str, hash: &str) -> bool {
    let (plaintext, hash) = (plaintext.to_owned(), hash.to_owned());
    tokio::task::spawn_blocking(move || bcrypt::verify(plaintext, &hash).unwrap_or(false))
        .await
        .unwrap_or(false)
}

// --- JWT -------------------------------------------------------------------

/// Mint a signed token of `token_type` for `user_id`/`role`.
fn encode_token(
    config: &AuthConfig,
    user_id: Uuid,
    role: &str,
    token_type: TokenType,
) -> ApiResult<String> {
    let now = Utc::now().timestamp();
    let ttl = match token_type {
        TokenType::Access | TokenType::FleetAccess => config.access_ttl_secs,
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
    // The issuer's own tokens always carry `iat`, so a token without it is not one of them.
    let claims = TokenVerifier::from_secret(&config.secret)
        .requiring_iat()
        .decode(token)
        .map_err(|e| ApiError::Unauthorized(format!("invalid token: {e}")))?;

    if claims.token_type != expected {
        return Err(ApiError::Unauthorized("wrong token type".to_owned()));
    }
    Ok(claims)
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

/// The console languages a person can choose; must match the console's own list.
pub const LANGUAGES: [&str; 3] = ["ko", "en", "zh"];

#[derive(Debug, Deserialize)]
struct LanguageRequest {
    language: String,
}

#[derive(Debug, Serialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: String,
    /// The token the console sends to the fleet and the order simulator, with the
    /// access token's lifetime.
    fleet_token: String,
    token_type: &'static str,
    /// Access-token lifetime in seconds.
    expires_in: i64,
    /// Authenticated user's id — carried here so the client needs no follow-up
    /// `/auth/me` round-trip after login.
    user_id: Uuid,
    /// Authenticated user's role, same rationale as `user_id`.
    role: String,
    /// The language the user reads the console in, so it opens in it. Absent when never
    /// chosen (the console opens in Korean) and on a refresh, which leaves it alone.
    #[serde(skip_serializing_if = "Option::is_none")]
    language: Option<String>,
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
    language: Option<String>,
}

/// Unauthenticated `/auth/*` routes — the only endpoints reachable without a
/// token: obtaining one (`login`), rotating one (`refresh`) and asking for an account
/// ([`crate::entities::signups`]).
pub fn public_routes() -> Router<AppState> {
    Router::new()
        .route("/auth/login", post(login))
        .route("/auth/refresh", post(refresh))
        .route("/auth/signup", post(crate::entities::signups::sign_up))
}

/// Authenticated `/auth/*` routes — mounted behind [`require_auth`].
pub fn protected_routes() -> Router<AppState> {
    Router::new()
        .route("/auth/logout", post(logout))
        .route("/auth/me", get(me))
        .route("/auth/me/language", put(set_language))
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

/// Authorize a user-management action, closing the "any authenticated user
/// grants itself admin" escalation.
///
/// # Errors
///
/// [`ApiError::Forbidden`] if the caller ranks below [`MIN_ADMINISTRATOR`].
pub(crate) fn require_user_admin(user: &AuthUser) -> ApiResult<()> {
    require_min_role(
        user,
        MIN_ADMINISTRATOR,
        codes::PERMISSION_USER_MANAGEMENT,
        "user management requires the Administrator role or above",
    )
}

/// Authorize handing out `role`, or touching an account that holds it: the
/// target rung must sit at or below the actor's own. An Administrator can neither
/// mint a Developer nor edit one; a Developer reaches every rung. `code` and
/// `what` name the attempt ("assigning" / "editing an account holding") so the
/// 403 says which side of the rule was hit.
pub(crate) fn require_role_within_reach(
    user: &AuthUser,
    role: &str,
    code: &str,
    what: &str,
) -> ApiResult<()> {
    if role_at_least(&user.role, role) {
        Ok(())
    } else {
        Err(ApiError::coded(
            StatusCode::FORBIDDEN,
            code,
            [],
            format!("{what} the {role} role requires that role or above"),
        ))
    }
}

/// Authorize a promotion or manual gate record: switching which solution is live
/// takes [`MIN_ADMINISTRATOR`] or above.
///
/// The phrase "Administrator only" names a *rung*, not a single role — a
/// `role == "Administrator"` comparison here would lock Developer out.
///
/// # Errors
///
/// [`ApiError::Forbidden`] if the caller ranks below [`MIN_ADMINISTRATOR`].
pub(crate) fn require_administrator(user: &AuthUser) -> ApiResult<()> {
    require_min_role(
        user,
        MIN_ADMINISTRATOR,
        codes::PERMISSION_PROMOTION,
        "promotion requires the Administrator role or above",
    )
}

/// Authorize installing, updating or reclaiming software on a host:
/// [`MIN_ADMINISTRATOR`] or above. See ADR-046.
///
/// The split this guard marks is between two risks — **registering a release
/// into the catalog** runs nothing (and is Developer's alone, see
/// [`require_package_register`]), while **putting it on a host** changes what is
/// running in the field.
///
/// # Errors
///
/// [`ApiError::Forbidden`] if the caller ranks below [`MIN_ADMINISTRATOR`].
pub(crate) fn require_sw_install(user: &AuthUser) -> ApiResult<()> {
    require_min_role(
        user,
        MIN_ADMINISTRATOR,
        codes::PERMISSION_SOFTWARE_INSTALL,
        "installing or updating software on a host requires the Administrator role or above",
    )
}

/// Authorize putting a package or release into the catalog: [`MIN_DEVELOPER`] —
/// the one tier an Administrator does not reach.
///
/// # Errors
///
/// [`ApiError::Forbidden`] for every role but Developer.
pub(crate) fn require_package_register(user: &AuthUser) -> ApiResult<()> {
    require_min_role(
        user,
        MIN_DEVELOPER,
        codes::PERMISSION_SOFTWARE_REGISTER,
        "registering a software package requires the Developer role",
    )
}

/// Authorize a **force-stop** of a host process: [`MIN_DEVELOPER`] — the same
/// top rung as [`require_package_register`], mirroring the client
/// `solution:forceStop` permission.
///
/// Force-stop is stricter than [`require_sw_install`] (Administrator) on purpose:
/// graceful stop asks the lower axis for a safety verdict and honors a refusal,
/// while force-stop **bypasses that query** — it kills a process that has stopped
/// answering, so no one judges *"was this a robot mid-task?"* first. That is a
/// developer's call, not an operator's reflex.
///
/// # Errors
///
/// [`ApiError::Forbidden`] for every role but Developer.
pub(crate) fn require_force_stop(user: &AuthUser) -> ApiResult<()> {
    require_min_role(
        user,
        MIN_DEVELOPER,
        codes::PERMISSION_FORCE_STOP,
        "force-stopping a host process requires the Developer role",
    )
}

/// Authorize a master-data / solution-definition write: the server mirror of the
/// client `solution:write` permission.
///
/// # Errors
///
/// [`ApiError::Forbidden`] if the caller ranks below [`MIN_ADMINISTRATOR`].
pub(crate) fn require_solution_write(user: &AuthUser) -> ApiResult<()> {
    require_min_role(
        user,
        MIN_ADMINISTRATOR,
        codes::PERMISSION_MASTER_WRITE,
        "writing master data requires the Administrator role or above",
    )
}

/// Authorize a solution operation (start/stop): the server mirror of the client
/// `solution:operate` permission.
///
/// # Errors
///
/// [`ApiError::Forbidden`] if the caller ranks below [`MIN_MANAGER`].
/// Settling a solution stop the fleet never confirmed (PROP-003 D5): the one
/// step that records `Stopped` without the fleet's word, so Administrator and
/// above.
pub(crate) fn require_stop_confirm(user: &AuthUser) -> ApiResult<()> {
    require_min_role(
        user,
        MIN_ADMINISTRATOR,
        codes::PERMISSION_CONFIRM_STOP,
        "confirming a stop without the fleet requires the Administrator role or above",
    )
}

pub(crate) fn require_solution_operate(user: &AuthUser) -> ApiResult<()> {
    require_min_role(
        user,
        MIN_MANAGER,
        codes::PERMISSION_SOLUTION_OPERATE,
        "operating a solution requires the Manager role or above",
    )
}

/// Authorize an operational override: turning an object off on a live site is an
/// operating action, so it sits at the same rung as start/stop rather than at the
/// solution-write tier that edits designs. See ADR-068.
///
/// Its own wrapper rather than a reuse of [`require_solution_operate`] because
/// the refusal is what the operator reads — "operating a solution" would not
/// tell them why a switch on the map is refused.
///
/// # Errors
///
/// [`ApiError::Forbidden`] if the caller ranks below [`MIN_MANAGER`].
pub(crate) fn require_override_write(user: &AuthUser) -> ApiResult<()> {
    require_min_role(
        user,
        MIN_MANAGER,
        codes::PERMISSION_OVERRIDE_WRITE,
        "turning an object on or off on a live solution requires the Manager role or above",
    )
}

/// Middleware gating every mutating method on the master-data routers behind
/// the solution-write tier, so the write handlers don't each repeat the check.
/// Reads the [`AuthUser`] stashed by [`require_auth`], which must therefore be
/// layered outside this middleware. GET/HEAD/OPTIONS pass through — reads are
/// open to every authenticated role (`ui_spec` §7.1).
///
/// # Errors
///
/// [`ApiError::Forbidden`] on a mutation from a role below
/// [`MIN_ADMINISTRATOR`].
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

/// Layer form of [`require_package_register`], for the catalog mutations.
///
/// It has to be a layer rather than a line in the handler: `create` takes a
/// `Multipart`, and **extractors run before the handler body** — so a
/// handler-level check would let a rejected caller upload the whole package
/// first, and would answer 400 on a malformed body where the contract says 403.
///
/// # Errors
///
/// [`ApiError::Forbidden`] for every role but Developer.
pub(crate) async fn require_package_register_layer(
    request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let user = request
        .extensions()
        .get::<AuthUser>()
        .ok_or_else(|| ApiError::Unauthorized("missing authenticated user".to_owned()))?;
    require_package_register(user)?;
    Ok(next.run(request).await)
}

/// Middleware gating **every** method — reads included — on the simulation
/// domain routers at [`MIN_ADMINISTRATOR`]: the simulation surface gates reads
/// and control at one rung. This is why those routers sit outside the
/// [`require_master_write`] group, whose GET pass-through would open reads to
/// every authenticated role.
///
/// # Errors
///
/// [`ApiError::Forbidden`] when the caller ranks below [`MIN_ADMINISTRATOR`].
pub(crate) async fn require_simulation_domain(
    request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let user = request
        .extensions()
        .get::<AuthUser>()
        .ok_or_else(|| ApiError::Unauthorized("missing authenticated user".to_owned()))?;
    require_min_role(
        user,
        MIN_ADMINISTRATOR,
        codes::PERMISSION_SIMULATION,
        "the simulation domain requires the Administrator role or above",
    )?;
    Ok(next.run(request).await)
}

/// Best-effort client IP for audit records: the rightmost `X-Forwarded-For` hop
/// that is not itself a trusted proxy, honored only when the connecting peer is
/// inside [`AuthConfig::trusted_proxies`], so an untrusted peer cannot spoof the
/// audit trail by sending the header.
///
/// Falls back to the socket peer address stamped by
/// `into_make_service_with_connect_info`; `None` in test harnesses that drive
/// the router without a connection (there the header is honored — no peer
/// exists to distrust). Forensic context only, not a security control.
///
/// Each hop must parse as a real `IpAddr`: arbitrary header text would otherwise
/// flow into `audit_log.ip_address VARCHAR(45)`, and an oversized value would
/// abort the audited transaction — turning every audited mutation into a
/// header-triggerable 500.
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
            // `PeerAddr` is implemented for both the plaintext and the TLS listener.
            // Reading `SocketAddr` instead would come back empty once TLS is on, and the
            // audit trail would silently lose the client IP (ADR-041).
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
/// matching and recording: a dual-stack listener (`[::]`) hands IPv4 peers over
/// as IPv4-mapped IPv6 (`::ffff:10.0.0.5`), which would never match an IPv4 CIDR
/// entry and silently disable the whole feature.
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
/// the access token (SOL-USR-002, own profile). Requires a valid Bearer token.
async fn me(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<serde_json::Value>> {
    let language: Option<String> = sqlx::query_scalar("SELECT language FROM users WHERE id = $1")
        .bind(user.user_id)
        .fetch_optional(&state.pool)
        .await?
        .flatten();
    Ok(Json(serde_json::json!({
        "user_id": user.user_id,
        "role": user.role,
        "language": language,
    })))
}

/// `PUT /api/v1/auth/me/language` — the caller's own console language, kept on their
/// record so the next sign-in opens in it. Any role; only one's own record.
async fn set_language(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<LanguageRequest>,
) -> ApiResult<StatusCode> {
    if !LANGUAGES.contains(&body.language.as_str()) {
        return Err(ApiError::Validation(format!(
            "language must be one of {}",
            LANGUAGES.join(" / ")
        )));
    }
    sqlx::query("UPDATE users SET language = $2, updated_at = now() WHERE id = $1")
        .bind(user.user_id)
        .bind(&body.language)
        .execute(&state.pool)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Build the access + refresh token pair, and the fleet's token, for an
/// authenticated user.
fn issue_tokens(config: &AuthConfig, user_id: Uuid, role: &str) -> ApiResult<TokenResponse> {
    Ok(TokenResponse {
        access_token: encode_token(config, user_id, role, TokenType::Access)?,
        refresh_token: encode_token(config, user_id, role, TokenType::Refresh)?,
        fleet_token: encode_token(config, user_id, role, TokenType::FleetAccess)?,
        token_type: "Bearer",
        expires_in: config.access_ttl_secs,
        user_id,
        role: role.to_owned(),
        language: None,
    })
}

/// Counts a failed login of account `id`, and locks it once there were as many as the policy
/// allows.
///
/// # Errors
///
/// 423 when it locks the account; a database error.
async fn count_failure(pool: &PgPool, auth: &AuthConfig, id: Uuid, ip: &ClientIp) -> ApiResult<()> {
    // Atomically increment the failure counter (RETURNING the new value) so
    // concurrent wrong-password attempts cannot race past the threshold via
    // lost updates.
    let failures: i32 = sqlx::query_scalar(
        "UPDATE users SET failed_login_count = failed_login_count + 1, updated_at = now()
         WHERE id = $1
         RETURNING failed_login_count",
    )
    .bind(id)
    .fetch_one(pool)
    .await?;

    // A failed attempt against a real account is part of that account's
    // history (the login lane of the user history view). An unknown username has
    // no account to attribute it to and is not recorded.
    let policy = auth_in_force(pool, auth).await?;
    let locked = failures >= policy.max_failed_logins;
    crate::entities::audit::record(
        pool,
        id,
        "auth.login_failed",
        "user",
        id,
        serde_json::json!({
            "reason": if locked { "locked" } else { "invalid_password" },
            "failures": failures,
        }),
        ip.0.as_deref(),
    )
    .await?;

    if locked {
        // Threshold reached — lock and reset the counter for the next window.
        let until = Utc::now() + chrono::Duration::seconds(policy.lock_duration_secs);
        sqlx::query(
            "UPDATE users SET failed_login_count = 0, locked_until = $2, updated_at = now()
             WHERE id = $1",
        )
        .bind(id)
        .bind(until)
        .execute(pool)
        .await?;
        return Err(ApiError::coded(
            StatusCode::LOCKED,
            codes::ACCOUNT_LOCKED_AFTER_FAILURES,
            [],
            "too many failed attempts; account locked",
        ));
    }
    Ok(())
}

/// `POST /api/v1/auth/login` — verify credentials, apply the lock policy, and
/// issue a token pair.
async fn login(
    State(state): State<AppState>,
    ip: ClientIp,
    Json(body): Json<LoginRequest>,
) -> ApiResult<Json<TokenResponse>> {
    // Generic error for "no such user" and "wrong password" alike, so login
    // cannot be used to enumerate usernames.
    let invalid = || {
        ApiError::coded(
            StatusCode::UNAUTHORIZED,
            codes::AUTH_INVALID_CREDENTIALS,
            [],
            "invalid username or password",
        )
    };

    let Some(row) = sqlx::query_as::<_, AuthRow>(
        "SELECT id, password_hash, role, state, locked_until, language
         FROM users WHERE username = $1",
    )
    .bind(&body.username)
    .fetch_optional(&state.pool)
    .await?
    else {
        // No such user: still run one bcrypt verify against a dummy hash so the
        // response time matches a real account, defeating username enumeration.
        verify_password(&body.password, &DUMMY_HASH).await;
        return Err(invalid());
    };

    if row.state == "Deleted" {
        verify_password(&body.password, &DUMMY_HASH).await;
        return Err(invalid());
    }

    // Still within an active lock window (BR-SOL-06).
    if row.locked_until.is_some_and(|until| until > Utc::now()) {
        return Err(ApiError::coded(
            StatusCode::LOCKED,
            codes::ACCOUNT_LOCKED,
            [],
            "account temporarily locked; try again later",
        ));
    }

    if !verify_password(&body.password, &row.password_hash).await {
        count_failure(&state.pool, &state.auth, row.id, &ip).await?;
        return Err(invalid());
    }

    // Said only to one who knows the password, as whether the account exists is told to no one
    // else.
    if row.state != STATE_ACTIVE {
        return Err(ApiError::coded(
            StatusCode::FORBIDDEN,
            codes::AUTH_AWAITING_ACTIVATION,
            [],
            "the account waits for an administrator to activate it",
        ));
    }

    // Success — clear any failure state.
    sqlx::query(
        "UPDATE users SET failed_login_count = 0, locked_until = NULL, updated_at = now()
         WHERE id = $1",
    )
    .bind(row.id)
    .execute(&state.pool)
    .await?;
    crate::entities::audit::record(
        &state.pool,
        row.id,
        "auth.login",
        "user",
        row.id,
        serde_json::json!({ "role": row.role }),
        ip.0.as_deref(),
    )
    .await?;

    let config = auth_in_force(&state.pool, &state.auth).await?;
    let mut tokens = issue_tokens(&config, row.id, &row.role)?;
    tokens.language = row.language;
    Ok(Json(tokens))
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
        .ok_or_else(|| {
            ApiError::coded(
                StatusCode::UNAUTHORIZED,
                codes::AUTH_USER_GONE,
                [],
                "user no longer exists",
            )
        })?;
    if account_state != STATE_ACTIVE {
        return Err(ApiError::coded(
            StatusCode::UNAUTHORIZED,
            codes::AUTH_ACCOUNT_DISABLED,
            [],
            "account is disabled",
        ));
    }
    // A locked account must not be able to mint fresh tokens via refresh
    // (BR-SOL-06) — the lock has to cover token rotation, not just the password.
    if locked_until.is_some_and(|until| until > Utc::now()) {
        return Err(ApiError::coded(
            StatusCode::LOCKED,
            codes::ACCOUNT_LOCKED,
            [],
            "account temporarily locked; try again later",
        ));
    }

    let config = auth_in_force(&state.pool, &state.auth).await?;
    Ok(Json(issue_tokens(&config, claims.sub, &role)?))
}

/// `POST /api/v1/auth/logout` — stateless: the client discards its tokens.
/// Server-side revocation is not built yet (see module docs).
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

    /// An unparseable hop stops the walk (header text must never reach
    /// `audit_log.ip_address`), falling back to the peer.
    #[test]
    fn garbage_forwarded_for_falls_back_to_peer() {
        let trusted = nets(&["10.0.0.0/8"]);
        let got = resolve_client_ip(Some(ip("10.0.0.1")), Some("evil<script>"), &trusted);
        assert_eq!(got, Some("10.0.0.1".to_owned()));
    }

    /// A dual-stack listener hands IPv4 peers over as IPv4-mapped IPv6 —
    /// matching and recording must canonicalize, or an IPv4 CIDR entry never
    /// matches and the feature silently no-ops.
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

    #[tokio::test]
    async fn password_hash_round_trips() {
        let hash = hash_password("hunter2").await.expect("hash");
        assert!(verify_password("hunter2", &hash).await);
        assert!(!verify_password("wrong", &hash).await);
    }

    #[tokio::test]
    async fn malformed_hash_verifies_false() {
        assert!(!verify_password("anything", "not-a-bcrypt-hash").await);
    }

    /// Two logins hashing at once leave a one-worker runtime free to run a timer
    /// beside them: the hashing is not on the worker.
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn hashing_leaves_the_runtime_free() {
        let hash = hash_password("hunter2").await.expect("hash");
        let started = std::time::Instant::now();
        let (_, _, woke) = tokio::join!(
            tokio::spawn({
                let hash = hash.clone();
                async move { verify_password("hunter2", &hash).await }
            }),
            tokio::spawn(async move { verify_password("hunter2", &hash).await }),
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                started.elapsed()
            }),
        );
        let woke = woke.expect("timer task");
        assert!(woke < std::time::Duration::from_millis(100), "{woke:?}");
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

    /// The fleet's token travels to addresses master data names; it must open
    /// nothing on Solution's own API.
    #[test]
    fn the_fleet_token_is_not_an_access_token() {
        let cfg = AuthConfig::for_tests();
        let token = encode_token(&cfg, Uuid::new_v4(), "Developer", TokenType::FleetAccess)
            .expect("encode");
        assert!(decode_token(&cfg, &token, TokenType::Access).is_err());
        let claims = decode_token(&cfg, &token, TokenType::FleetAccess).expect("decode");
        assert_eq!(claims.token_type, TokenType::FleetAccess);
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
