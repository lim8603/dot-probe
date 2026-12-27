//! REST surface for remote operations on installs: observe, control, force-stop and install.
//!
//! The agent's control RPCs exist on their own; this module is where the screen calls them
//! (ADR-046: a person clicks).
//!
//! # Which agent is spoken to
//!
//! The agent of the install's host, as `agent_client::resolve` finds it.
//!
//! # State is written from observation, not from the request
//!
//! `Control` can be refused (the agent asks `QuerySafety` first). So a successful call never
//! writes `Running` to the ledger: operate, observe again, then record the result. What the
//! screen shows is always what runs now, not what someone asked for.
//!
//! # One writer for observed software state
//!
//! The `GetStatus` answer is reshaped into a health frame and handed to
//! [`apply_answer`](crate::agent_reporting::apply_answer), the same statement the health stream
//! uses; two copies would drift as soon as only one was fixed. This module itself writes only
//! the agent row's own liveness and the `Unreachable` marking of a host that did not answer.

use std::collections::HashMap;
use std::time::Duration;

use axum::extract::{Path, State};
use axum::response::Response;
use axum::routing::post;
use axum::{Json, Router};
use probe_proto::agent as pb;
use serde::Deserialize;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::agent_client::{ControlClient, Target, connect, resolve};
use crate::app::AppState;
use crate::error::{ApiError, ApiResult, Refusal};
use crate::fleet_pair_guard::{self, Action, Heard, Word};
use crate::message_codes as codes;
use crate::page::json_with_etag;

/// How long sending an install's options may take, connection included. The message is small;
/// an agent that takes longer gets the options from its next report, and a save never waits on
/// an agent that takes the call and does not answer.
const CONFIGURE_BOUND: Duration = Duration::from_secs(5);

/// How long an agent may stay silent on a stage or install before the call is given up. The
/// agent goes on with what it was told; only the listening stops. Far past a slow step, so
/// that a program stuck on one host does not hold up the installs behind it for good.
const STREAM_QUIET_LIMIT: Duration = Duration::from_mins(15);

/// Operations the screen may send. The vocabulary is closed: with free strings, a typo would
/// become a request that silently does nothing.
const VERBS: [&str; 3] = ["Start", "Stop", "Restart"];

/// Records that the agent cannot be reached, on every row of its host.
///
/// When the agent does not answer, nothing is known about the installs on it. Leaving the old
/// state would have the screen say "running" with no way to confirm it.
async fn mark_unreachable(pool: &sqlx::PgPool, agent_id: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE sw_instances si
            SET state = 'Unreachable', updated_at = now()
           FROM sw_instances ag
          WHERE ag.agent_id = $1
            AND (si.id = ag.id OR si.agent_instance_id = ag.id)",
    )
    .bind(agent_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// Asks the agent for its status and writes the answer to the ledger.
async fn observe(pool: &sqlx::PgPool, target: &Target) -> Result<(), sqlx::Error> {
    let Some(mut client) = connect(target).await else {
        return mark_unreachable(pool, &target.agent_id).await;
    };

    let Ok(status) = client
        .get_status(pb::GetStatusRequest { envelope: None })
        .await
    else {
        return mark_unreachable(pool, &target.agent_id).await;
    };
    let status = status.into_inner();

    crate::agent_reporting::apply_answer(
        pool,
        &pb::HealthReport {
            envelope: None,
            agent_id: target.agent_id.clone(),
            host_name: target.agent_host_name.clone(),
            host: None,
            managed: status.managed,
            agent_uptime_secs: status.uptime_secs,
        },
    )
    .await?;

    // The agent is not in its own report: `managed` lists what the agent supervises, which leaves
    // the agent out. Answering at all is the evidence that it runs.
    sqlx::query(
        "UPDATE sw_instances
            SET state = 'Running', last_seen_at = now(), updated_at = now()
          WHERE agent_id = $1",
    )
    .bind(&target.agent_id)
    .execute(pool)
    .await?;

    Ok(())
}

/// Returns the install's current row after an operation, so the screen refreshes in one round trip.
async fn current(state: &AppState, id: Uuid) -> ApiResult<Response> {
    let row = sqlx::query_as::<_, super::sw_instances::SwInstance>(
        "SELECT * FROM sw_instances_list WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or(ApiError::NotFound)?;
    Ok(json_with_etag(row.updated_at, row))
}

/// The restart options an install can hold.
pub(crate) const RESTART_POLICIES: [&str; 3] = ["off", "on_failure", "on_failure_rollback"];

/// The restart option the screen sends.
#[derive(Debug, Deserialize, ToSchema)]
pub struct RestartOptionRequest {
    /// `off`, `on_failure` or `on_failure_rollback`.
    pub restart_policy: String,
}

/// The wire value of a ledger restart option.
pub(crate) fn restart_policy_to_proto(raw: &str) -> pb::RestartPolicy {
    match raw {
        "off" => pb::RestartPolicy::RestartOff,
        "on_failure_rollback" => pb::RestartPolicy::RestartOnFailureRollback,
        _ => pb::RestartPolicy::RestartOnFailure,
    }
}

/// Sends what the ledger owns about an install to its host agent — the restart option, the
/// install's id, which the agent hands the program at its start, and the effective start
/// options; false when the agent did not take it within [`CONFIGURE_BOUND`].
pub(crate) async fn send_options(
    target: &Target,
    options: &super::sw_autostart::InstallOptions,
) -> bool {
    tokio::time::timeout(CONFIGURE_BOUND, configure(target, options))
        .await
        .unwrap_or(false)
}

async fn configure(target: &Target, options: &super::sw_autostart::InstallOptions) -> bool {
    let Some(mut client) = connect(target).await else {
        return false;
    };
    let autostart = options.autostart;
    client
        .configure(pb::ConfigureCommand {
            envelope: None,
            package_name: target.package_name.clone(),
            restart_policy: restart_policy_to_proto(&options.restart_policy) as i32,
            sw_instance_id: target.instance_id.to_string(),
            autostart: Some(pb::AutostartOptions {
                enabled: autostart.enabled,
                start_delay_secs: autostart.start_delay_secs,
                start_order: autostart.start_order,
                after_agent_restart: autostart.after_agent_restart,
                ask_first: options.ask_first,
            }),
        })
        .await
        .is_ok_and(|ack| ack.into_inner().accepted)
}

/// `PUT /sw-instances/{id}/restart-option`: what the host agent does when this install dies on
/// its own. Saved first and sent at once; an agent that does not answer now gets
/// it when its next report shows the old option.
#[utoipa::path(
    put, path = "/api/v1/sw-instances/{id}/restart-option",
    params(("id" = Uuid, Path, description = "Install id")),
    request_body = RestartOptionRequest,
    responses(
        (status = 200, description = "The install with its new option"),
        (status = 400, description = "Not one of the three options"),
        (status = 404, description = "No such install"),
        (status = 409, description = "The install is not tied to a host agent"),
    ),
    tag = "sw-instances"
)]
async fn set_restart_option(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    user: crate::auth::AuthUser,
    Json(body): Json<RestartOptionRequest>,
) -> ApiResult<Response> {
    crate::auth::require_sw_install(&user)?;
    if !RESTART_POLICIES.contains(&body.restart_policy.as_str()) {
        return Err(ApiError::BadRequest(format!(
            "restart_policy must be one of {RESTART_POLICIES:?}"
        )));
    }
    // Refuses an install no host agent manages before anything is saved (409).
    resolve(&state.pool, id).await?;
    sqlx::query("UPDATE sw_instances SET restart_policy = $1, updated_at = now() WHERE id = $2")
        .bind(&body.restart_policy)
        .bind(id)
        .execute(&state.pool)
        .await?;
    if !super::sw_autostart::push_install(&state.pool, id).await {
        tracing::warn!(instance = %id, "restart option saved; the host agent gets it on its next report");
    }
    current(&state, id).await
}

/// Operation the screen sends.
#[derive(Debug, Deserialize, ToSchema)]
pub struct ControlRequest {
    /// `Start`, `Stop` or `Restart`.
    pub verb: String,
    /// With `Start`: the fleets, by install, that the caller has seen stopped at their hosts,
    /// where no agent answers for them or where the fleet started is to go on in their place.
    /// Each is one a 409 `fleet_pair.other_unknown` or `fleet_pair.takes_over` named in
    /// `other_install` with `confirmable` = `true`. It is put on record with the caller's name,
    /// and does not count against an agent that says the fleet runs.
    #[serde(default)]
    pub confirmed_stopped: Vec<Uuid>,
}

fn verb_of(raw: &str) -> ApiResult<pb::ControlVerb> {
    match raw {
        "Start" => Ok(pb::ControlVerb::ControlStart),
        "Stop" => Ok(pb::ControlVerb::ControlStop),
        "Restart" => Ok(pb::ControlVerb::ControlRestart),
        _ => Err(ApiError::Validation(format!(
            "verb must be one of {}",
            VERBS.join(" / ")
        ))),
    }
}

/// What the screen picks: a family and a version. The OS is not picked.
///
/// If the screen computed the artifact id, the rule "installation is decided by the host OS
/// alone" would live in the screen, be copied by the next caller, and drift once only one copy
/// was fixed.
#[derive(Debug, Deserialize, ToSchema)]
pub struct InstallRequest {
    /// Family to install.
    pub package_id: Uuid,
    /// Version of that family.
    pub version: String,
    /// The fleets, by install, that the caller has seen stopped at their hosts, as with
    /// `ControlRequest`. Taken only for one that is no longer a pair with the fleet installed.
    #[serde(default)]
    pub confirmed_stopped: Vec<Uuid>,
}

/// Picks the one build for `(family, version, host OS)`.
///
/// A missing build is a fact, not a defect: the version was not built for this OS. The error
/// names the OS so the operator knows which build to upload.
async fn resolve_artifact(pool: &sqlx::PgPool, body: &InstallRequest, os: &str) -> ApiResult<Uuid> {
    let found: Option<(Uuid,)> = sqlx::query_as(
        "SELECT a.id
           FROM sw_release_artifacts a
           JOIN sw_releases r ON r.id = a.release_id
          WHERE r.package_id = $1 AND r.version = $2 AND a.os = $3",
    )
    .bind(body.package_id)
    .bind(&body.version)
    .bind(os)
    .fetch_optional(pool)
    .await?;

    found.map(|(id,)| id).ok_or_else(|| {
        ApiError::coded(
            axum::http::StatusCode::CONFLICT,
            codes::SW_INSTANCE_NO_BUILD_FOR_OS,
            [("version", body.version.clone()), ("os", os.to_owned())],
            format!(
                "version {} has no {os} build — installing is decided by the host OS alone",
                body.version
            ),
        )
    })
}

/// Reads a stream up to the first frame `fail` finds a failure in, or to its end.
///
/// Both phases fail in the same shape, so the caller supplies only how to read a frame.
/// Answers that failure, or `None` for a stream that ended without one.
///
/// # Errors
///
/// The stream broke off, or stayed silent past [`STREAM_QUIET_LIMIT`].
async fn drain<T>(
    mut stream: tonic::Streaming<T>,
    phase: &str,
    mut fail: impl FnMut(&T) -> Option<ApiError>,
) -> ApiResult<Option<ApiError>> {
    loop {
        let next = tokio::time::timeout(STREAM_QUIET_LIMIT, stream.message())
            .await
            .map_err(|_| quiet(phase))?
            .map_err(|e| {
                let code = if phase == "staging" {
                    codes::SW_INSTANCE_STAGING_BROKE_OFF
                } else {
                    codes::SW_INSTANCE_INSTALL_BROKE_OFF
                };
                let reason = grpc_reason(&e);
                agent_refused(
                    code,
                    reason.clone(),
                    format!("the host agent broke off during {phase} ({reason})"),
                )
            })?;
        let Some(frame) = next else { return Ok(None) };
        if let Some(error) = fail(&frame) {
            return Ok(Some(error));
        }
    }
}

/// The error an agent silent past [`STREAM_QUIET_LIMIT`] stands for.
fn quiet(phase: &str) -> ApiError {
    let code = if phase == "staging" {
        codes::SW_INSTANCE_STAGING_SILENT
    } else {
        codes::SW_INSTANCE_INSTALL_SILENT
    };
    ApiError::coded(
        axum::http::StatusCode::CONFLICT,
        code,
        [],
        format!("the host agent went silent during {phase}"),
    )
}

/// What the agent's call answered: its status code and sentence. The `Status`
/// itself is not formatted: its `Display` dumps transport details and buries the
/// one sentence the operator reads.
fn grpc_reason(status: &tonic::Status) -> String {
    format!("{:?}: {}", status.code(), status.message())
}

/// A 409 whose words are the agent's: `reason` inside the sentence of `code`.
fn agent_refused(code: &str, reason: String, message: String) -> ApiError {
    ApiError::coded(
        axum::http::StatusCode::CONFLICT,
        code,
        [("reason", reason)],
        message,
    )
}

/// Why [`stage_and_install`] did not see an install through.
pub(crate) enum InstallBreak {
    /// Nothing is left under way: `Install` was never sent, or the agent's last frame says the
    /// install failed.
    Ended(ApiError),
    /// `Install` was sent and the agent never said how it ended: it may still be at it.
    Unheard(ApiError),
}

impl From<InstallBreak> for ApiError {
    fn from(broke: InstallBreak) -> Self {
        match broke {
            InstallBreak::Ended(error) | InstallBreak::Unheard(error) => error,
        }
    }
}

/// Runs both phases, download then install, to put one artifact on the agent.
///
/// A person's click (REST) and a control-plane signal go through this one function; two copies
/// would drift when a protocol field changes. The two paths differ only in the safety basis:
/// whether a person just looked at the machine (`HumanAtSite`) or the control plane parked it
/// somewhere safe and holds its task assignment (`FleetPrepared`). The caller therefore supplies
/// that value and the overrides.
///
/// `Stage` only transfers bytes and does not install (it runs even while a robot works). Only
/// `Install` requires the safety condition (ADR-048), and `safety_basis` says who established
/// the control-plane part of it. Progress is not forwarded. An install counts only once the
/// agent's frame says it completed, and does from then on, even when the stream breaks after it.
///
/// The host keeps the values it has for the program.
///
/// # Errors
///
/// [`InstallBreak`], which also says whether the agent may still be installing.
pub(crate) async fn stage_and_install(
    client: &mut ControlClient,
    artifact_id: Uuid,
    safety_basis: pb::SafetyBasis,
) -> Result<(), InstallBreak> {
    stage(client, artifact_id).await?;
    install_staged(client, artifact_id, safety_basis, HashMap::new()).await
}

/// The first phase of [`stage_and_install`].
async fn stage(client: &mut ControlClient, artifact_id: Uuid) -> Result<(), InstallBreak> {
    // Download. Hash, signature and name are left empty: the stream carries them from the
    // ledger, and if the command filled them the agent would compare the two and refuse any
    // mismatch.
    let stage = client.stage(pb::StageCommand {
        envelope: None,
        release_id: artifact_id.to_string(),
        package_hash: String::new(),
        signature: String::new(),
        package_name: String::new(),
        version: String::new(),
    });
    let staging = tokio::time::timeout(STREAM_QUIET_LIMIT, stage)
        .await
        .map_err(|_| InstallBreak::Ended(quiet("staging")))?
        .map_err(|e| {
            let reason = grpc_reason(&e);
            InstallBreak::Ended(agent_refused(
                codes::SW_INSTANCE_STAGE_REFUSED,
                reason.clone(),
                format!("the host agent refused to stage ({reason})"),
            ))
        })?
        .into_inner();
    let failed = drain(staging, "staging", |p: &pb::TransferProgress| {
        (!p.error_message.is_empty()).then(|| {
            agent_refused(
                codes::SW_INSTANCE_STAGING_FAILED,
                p.error_message.clone(),
                format!("staging failed: {}", p.error_message),
            )
        })
    })
    .await
    .map_err(InstallBreak::Ended)?;
    failed.map_or(Ok(()), |error| Err(InstallBreak::Ended(error)))
}

/// The second phase of [`stage_and_install`]; `overrides` are laid over the values the host has
/// for the program.
async fn install_staged(
    client: &mut ControlClient,
    artifact_id: Uuid,
    safety_basis: pb::SafetyBasis,
    overrides: HashMap<String, String>,
) -> Result<(), InstallBreak> {
    // The manifest is left empty: the authoritative one is `probe-manifest.json` inside
    // the artifact, and the agent refuses a command whose manifest disagrees with it (ADR-048).
    // An error from here on does not say the agent is not installing: a refusal and a link lost
    // after the command arrived look alike.
    let install = client.install(pb::InstallCommand {
        envelope: None,
        release_id: artifact_id.to_string(),
        manifest: None,
        instance_config: std::collections::HashMap::default(),
        safety_basis: safety_basis as i32,
        instance_overrides: overrides,
    });
    let installing = tokio::time::timeout(STREAM_QUIET_LIMIT, install)
        .await
        .map_err(|_| InstallBreak::Unheard(quiet("installing")))?
        .map_err(|e| {
            let reason = grpc_reason(&e);
            InstallBreak::Unheard(agent_refused(
                codes::SW_INSTANCE_INSTALL_REFUSED,
                reason.clone(),
                format!("the host agent refused to install ({reason})"),
            ))
        })?
        .into_inner();
    let mut completed = false;
    let failed = drain(installing, "installing", |p: &pb::InstallProgress| {
        completed |= p.state == pb::InstallState::InstallCompleted as i32;
        install_failure(p)
    })
    .await;
    match failed {
        Ok(Some(error)) => Err(InstallBreak::Ended(error)),
        _ if completed => Ok(()),
        Err(error) => Err(InstallBreak::Unheard(error)),
        Ok(None) => Err(InstallBreak::Unheard(ApiError::coded(
            axum::http::StatusCode::CONFLICT,
            codes::SW_INSTANCE_INSTALL_UNCONFIRMED,
            [],
            "the host agent ended the install without saying how it went",
        ))),
    }
}

/// The error a failed install frame stands for. A safety refusal the software gave a code for
/// answers 409 with that code, so the console can word it; any other failure is the agent's
/// sentence.
fn install_failure(p: &pb::InstallProgress) -> Option<ApiError> {
    if p.state != pb::InstallState::InstallFailed as i32 {
        return None;
    }
    let message = if p.message.is_empty() {
        "installing failed: the agent did not say why".to_owned()
    } else {
        format!("installing failed: {}", p.message)
    };
    Some(if p.reason_code.is_empty() && p.message.is_empty() {
        ApiError::coded(
            axum::http::StatusCode::CONFLICT,
            codes::SW_INSTANCE_INSTALL_FAILED_UNEXPLAINED,
            [],
            message,
        )
    } else if p.reason_code.is_empty() {
        agent_refused(
            codes::SW_INSTANCE_INSTALL_FAILED,
            p.message.clone(),
            message,
        )
    } else {
        ApiError::Refused(Box::new(Refusal {
            status: axum::http::StatusCode::CONFLICT,
            message,
            code: p.reason_code.clone(),
            params: p.reason_params.clone().into_iter().collect(),
            retry_after_secs: p.retry_after_secs,
        }))
    })
}

/// Carries an operation out to its end even when the caller goes away: what it holds and has
/// yet to note on the ledger must not end with the connection.
async fn seen_through<T: Send + 'static>(
    operation: impl Future<Output = ApiResult<T>> + Send + 'static,
) -> ApiResult<T> {
    tokio::spawn(operation)
        .await
        .map_err(|e| ApiError::Internal(format!("the operation broke off: {e}")))?
}

/// Remote operation routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/sw-instances/{id}/observe", post(observe_one))
        .route("/sw-instances/{id}/control", post(control_one))
        .route(
            "/sw-instances/{id}/restart-option",
            axum::routing::put(set_restart_option),
        )
        .route("/sw-instances/{id}/force-stop", post(force_stop_one))
        .route("/sw-instances/{id}/install", post(install_one))
}

/// `POST /sw-instances/{id}/observe`: asks the host agent for the current state and records it.
///
/// A query, not an operation, so it stays available while the host is unreachable; it is how an
/// `Unreachable` row gets back to an observed state. Requires the Administrator role or above.
#[utoipa::path(
    post, path = "/api/v1/sw-instances/{id}/observe",
    params(("id" = Uuid, Path, description = "Install id")),
    responses(
        (status = 200, description = "The install after observation"),
        (status = 404, description = "No such install"),
        (status = 409, description = "The install is not tied to a host agent"),
    ),
    tag = "sw-instances"
)]
async fn observe_one(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    user: crate::auth::AuthUser,
) -> ApiResult<Response> {
    // A query should need less than an operation, but for now this uses the install gate; lower it
    // together with the role model.
    crate::auth::require_sw_install(&user)?;
    let target = resolve(&state.pool, id).await?;
    observe(&state.pool, &target).await?;
    current(&state, id).await
}

/// `POST /sw-instances/{id}/control`: start, stop or restart.
///
/// A refusal is not an error of this server: when the agent refuses (for example for safety),
/// its reason is returned as 409 so the screen can say "requested and refused". On success the
/// host is observed again and the re-read row is returned. Requires the Administrator role or
/// above. A fleet of a redundant pair is not started on settings on which it would drive the
/// robots beside the pair's other fleet, until that one is stopped.
#[utoipa::path(
    post, path = "/api/v1/sw-instances/{id}/control",
    params(("id" = Uuid, Path, description = "Install id")),
    request_body = ControlRequest,
    responses(
        (status = 200, description = "The install, observed again after the operation"),
        (status = 404, description = "No such install"),
        (status = 409, description = "No host agent, the agent refused or did not answer, or the other fleet of its pair must be stopped first"),
        (status = 422, description = "Unknown verb"),
    ),
    tag = "sw-instances"
)]
async fn control_one(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    user: crate::auth::AuthUser,
    ip: crate::auth::ClientIp,
    Json(body): Json<ControlRequest>,
) -> ApiResult<Response> {
    crate::auth::require_sw_install(&user)?;
    let verb = verb_of(&body.verb)?;
    let word = Word {
        user: user.user_id,
        ip: ip.0,
        stopped: body.confirmed_stopped,
    };
    seen_through(control(state, id, verb, word)).await
}

async fn control(
    state: AppState,
    id: Uuid,
    verb: pb::ControlVerb,
    word: Word,
) -> ApiResult<Response> {
    let target = resolve(&state.pool, id).await?;

    let Some(mut client) = connect(&target).await else {
        mark_unreachable(&state.pool, &target.agent_id).await?;
        return Err(ApiError::coded(
            axum::http::StatusCode::CONFLICT,
            codes::SW_INSTANCE_NOTHING_REQUESTED,
            [("address", target.agent_address.clone())],
            format!(
                "the host agent at {} did not answer — nothing was requested",
                target.agent_address
            ),
        ));
    };

    let _passage = match verb {
        pb::ControlVerb::ControlStop => None,
        pb::ControlVerb::ControlRestart => {
            Some(fleet_pair_guard::start(&state.pool, id, Action::Restart, &word).await?)
        }
        _ => Some(fleet_pair_guard::start(&state.pool, id, Action::Start, &word).await?),
    };

    ask_agent(&mut client, &target, verb).await?;
    if verb == pb::ControlVerb::ControlStop {
        fleet_pair_guard::note(&state.pool, id, Heard::PutDown).await?;
    }

    // A request being accepted is not the state having changed; ask again and record that.
    observe(&state.pool, &target).await?;
    current(&state, target.instance_id).await
}

/// Starts fleet `id` for its host agent, which left that to this server after the host booted;
/// refused where the pair's other fleet may drive the robots or is to go first. `waited` = it
/// has waited long enough for that one. See ADR-081.
///
/// # Errors
///
/// 409 when it may not run now, or its agent did not answer or refused; an error when it waits
/// no longer; a database error.
pub(crate) async fn start_after_boot(pool: &sqlx::PgPool, id: Uuid, waited: bool) -> ApiResult<()> {
    let target = resolve(pool, id).await?;
    let Some(mut client) = connect(&target).await else {
        return Err(ApiError::coded(
            axum::http::StatusCode::CONFLICT,
            codes::SW_INSTANCE_NOTHING_REQUESTED,
            [("address", target.agent_address.clone())],
            format!(
                "the host agent at {} did not answer — nothing was requested",
                target.agent_address
            ),
        ));
    };
    let action = Action::Boot { waited };
    let _passage = fleet_pair_guard::start(pool, id, action, &Word::default()).await?;
    ask_agent(&mut client, &target, pb::ControlVerb::ControlStart).await?;
    observe(pool, &target).await?;
    Ok(())
}

/// Ends the wait of fleet `id` for a start after its host booted: its agent holds it as stopped
/// from then on, and only a person starts it. Nothing is done to one that no longer waits.
///
/// # Errors
///
/// Its agent did not answer or refused; a database error.
pub(crate) async fn give_up_start_after_boot(pool: &sqlx::PgPool, id: Uuid) -> ApiResult<()> {
    let target = resolve(pool, id).await?;
    // Held against a person's start: a stop that came after it would take the running fleet down.
    let Some(_claim) = fleet_pair_guard::while_it_awaits_its_start(pool, id).await else {
        return Ok(());
    };
    if let Some(mut client) = connect(&target).await {
        ask_agent(&mut client, &target, pb::ControlVerb::ControlStop).await?;
    }
    Ok(())
}

/// Asks the host agent for `verb` on the target's program; an error unless it accepted.
async fn ask_agent(
    client: &mut ControlClient,
    target: &Target,
    verb: pb::ControlVerb,
) -> ApiResult<()> {
    let ack = client
        .control(pb::ControlCommand {
            envelope: None,
            package_name: target.package_name.clone(),
            verb: verb as i32,
        })
        .await
        // Do not format the `Status` itself: its `Display` includes `details: []` and
        // `MetadataMap { headers: {…} }`, burying the one sentence the operator needs. The reason
        // is `message()`, with the code beside it.
        .map_err(|e| {
            let reason = grpc_reason(&e);
            agent_refused(
                codes::SW_INSTANCE_CALL_REFUSED,
                reason.clone(),
                format!("the host agent refused the call ({reason})"),
            )
        })?
        .into_inner();

    if !ack.accepted {
        // The agent knows why it refused (busy, safety condition unmet). Pass it through; rewording
        // it would lose what the operator has to wait for.
        let message = if ack.error_message.is_empty() {
            "the software refused the request".to_owned()
        } else {
            ack.error_message.clone()
        };
        // Software that gave no code is worded here, around its own sentence.
        let (code, params) = if !ack.reason_code.is_empty() {
            (ack.reason_code, ack.reason_params.into_iter().collect())
        } else if ack.error_message.is_empty() {
            (
                codes::SW_INSTANCE_CONTROL_REFUSED_UNEXPLAINED.to_owned(),
                std::collections::BTreeMap::new(),
            )
        } else {
            (
                codes::SW_INSTANCE_CONTROL_REFUSED.to_owned(),
                [("reason".to_owned(), ack.error_message)].into(),
            )
        };
        return Err(ApiError::Refused(Box::new(Refusal {
            status: axum::http::StatusCode::CONFLICT,
            message,
            code,
            params,
            retry_after_secs: ack.retry_after_secs,
        })));
    }
    Ok(())
}

/// `POST /sw-instances/{id}/force-stop`: kills the process without the agent's safety query.
///
/// Differs from a normal stop ([`control_one`]) in two ways.
///
/// It needs a higher role: Developer only (`require_force_stop`). Normal operations need
/// Administrator; this is the one operation that skips the safety query, so it sits at the top
/// of the ladder.
///
/// Installs bound to a robot or equipment are refused with 409. Killing a process tied to a
/// machine without a safety decision means nobody asks whether it was a robot mid-task; that
/// decision has to come from the control plane bringing the machine to a safe state. Only
/// host-level (unbound) processes can be force-stopped.
///
/// No request body: the path names the target and the endpoint is the verb. On success it
/// returns the re-observed row, like a normal operation (`Stopped` after a force-stop).
#[utoipa::path(
    post, path = "/api/v1/sw-instances/{id}/force-stop",
    params(("id" = Uuid, Path, description = "Install id")),
    responses(
        (status = 200, description = "The install, observed again after the force-stop"),
        (status = 403, description = "The caller is not a Developer"),
        (status = 404, description = "No such install"),
        (status = 409, description = "No host agent, bound to a machine, or the agent refused or did not answer"),
    ),
    tag = "sw-instances"
)]
async fn force_stop_one(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    user: crate::auth::AuthUser,
) -> ApiResult<Response> {
    crate::auth::require_force_stop(&user)?;
    let target = resolve(&state.pool, id).await?;

    // Safety boundary: an install bound to a robot or equipment is not force-stopped without a
    // control-plane safety check.
    if target.robot_instance_id.is_some() || target.equipment_id.is_some() {
        return Err(ApiError::coded(
            axum::http::StatusCode::CONFLICT,
            codes::SW_INSTANCE_FORCE_STOP_BOUND,
            [],
            "this instance is bound to a robot or equipment — force-stop needs a control-plane \
             safety check first (bring the machine to a safe state); host-level processes only",
        ));
    }

    let Some(mut client) = connect(&target).await else {
        mark_unreachable(&state.pool, &target.agent_id).await?;
        return Err(ApiError::coded(
            axum::http::StatusCode::CONFLICT,
            codes::SW_INSTANCE_NOTHING_STOPPED,
            [("address", target.agent_address.clone())],
            format!(
                "the host agent at {} did not answer — nothing was force-stopped",
                target.agent_address
            ),
        ));
    };

    let ack = client
        .control(pb::ControlCommand {
            envelope: None,
            package_name: target.package_name.clone(),
            verb: pb::ControlVerb::ControlForceStop as i32,
        })
        .await
        .map_err(|e| {
            let reason = grpc_reason(&e);
            agent_refused(
                codes::SW_INSTANCE_CALL_REFUSED,
                reason.clone(),
                format!("the host agent refused the call ({reason})"),
            )
        })?
        .into_inner();

    if !ack.accepted {
        return Err(if ack.error_message.is_empty() {
            ApiError::coded(
                axum::http::StatusCode::CONFLICT,
                codes::SW_INSTANCE_FORCE_STOP_FAILED_UNEXPLAINED,
                [],
                "the host agent could not force-stop the process",
            )
        } else {
            agent_refused(
                codes::SW_INSTANCE_FORCE_STOP_FAILED,
                ack.error_message.clone(),
                ack.error_message,
            )
        });
    }

    fleet_pair_guard::note(&state.pool, id, Heard::PutDown).await?;
    // Even after a force-stop, state is written from observation: the agent recorded the slot as
    // `Stopped`, and observing again carries that onto the ledger.
    observe(&state.pool, &target).await?;
    current(&state, target.instance_id).await
}

/// `POST /sw-instances/{id}/install`: installs a family version on the host of this install.
///
/// `{id}` only addresses the host. The call means "install that on the host this install lives
/// on", and the one listening is always that host's agent (`resolve` covers the three cases in
/// one join). The build is picked by the host's OS. Requires the Administrator role or above.
///
/// # Both phases in one call
///
/// `Stage` only transfers bytes and does not install; it runs even while a robot works. Only
/// `Install` requires the safety condition (ADR-048). On the screen this is one click, so both
/// are chained here. Progress is not streamed; only the final result is returned.
///
/// # The safety basis is "a person was at the site"
///
/// The safety basis is `HumanAtSite`: the judge is the person who just looked at the machine,
/// not the control plane.
///
/// This is slow: an artifact can be up to 256 MiB and the transfer completes inside this request.
/// The agent refuses to install the version that is already current on that host, unless the
/// program is a fleet of a redundant pair with saved settings: it is then started again on
/// them, or left as it is when it runs on them already. Such a fleet is not installed on
/// settings on which it would drive the robots beside the pair's other fleet, until that one
/// is stopped.
#[utoipa::path(
    post, path = "/api/v1/sw-instances/{id}/install",
    params(("id" = Uuid, Path, description = "Id of an install on the target host")),
    request_body = InstallRequest,
    responses(
        (status = 200, description = "The install, observed again after installing"),
        (status = 404, description = "No such install"),
        (status = 409, description = "No host agent, no build for the host OS, the agent refused or did not answer, or the other fleet of the pair must be stopped first"),
    ),
    tag = "sw-instances"
)]
async fn install_one(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    user: crate::auth::AuthUser,
    ip: crate::auth::ClientIp,
    Json(body): Json<InstallRequest>,
) -> ApiResult<Response> {
    crate::auth::require_sw_install(&user)?;
    let word = Word {
        user: user.user_id,
        ip: ip.0,
        stopped: body.confirmed_stopped.clone(),
    };
    seen_through(install(state, id, body, word)).await
}

async fn install(
    state: AppState,
    id: Uuid,
    body: InstallRequest,
    word: Word,
) -> ApiResult<Response> {
    let target = resolve(&state.pool, id).await?;
    // The host decides the OS: the ledger holds that value, not the request.
    let artifact_id = resolve_artifact(&state.pool, &body, &target.agent_os).await?;

    let Some(mut client) = connect(&target).await else {
        mark_unreachable(&state.pool, &target.agent_id).await?;
        return Err(ApiError::coded(
            axum::http::StatusCode::CONFLICT,
            codes::SW_INSTANCE_NOTHING_INSTALLED,
            [("address", target.agent_address.clone())],
            format!(
                "the host agent at {} did not answer — nothing was installed",
                target.agent_address
            ),
        ));
    };

    // A fleet of a redundant pair takes the pair's saved settings with it.
    let passage =
        fleet_pair_guard::install(&state.pool, &target.agent_id, artifact_id, &word).await?;

    // Both phases are those of the signal-triggered installer. This path's safety basis is
    // `HumanAtSite`.
    let basis = pb::SafetyBasis::HumanAtSite;
    if let Some(passage) = passage {
        stage(&mut client, artifact_id).await?;
        passage.sending(&state.pool).await?;
        let values = passage.variables.clone();
        let ended = install_staged(&mut client, artifact_id, basis, values).await;
        passage.settle(&state.pool, &ended).await?;
        ended?;
    } else {
        stage_and_install(&mut client, artifact_id, basis).await?;
    }

    // No ledger row is written here. Health frames update only rows already on the ledger (a
    // report of software the ledger does not know is logged, not inserted), so observing again
    // refreshes the host's existing rows.
    observe(&state.pool, &target).await?;
    current(&state, target.instance_id).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failed(message: &str, code: &str) -> pb::InstallProgress {
        pb::InstallProgress {
            state: pb::InstallState::InstallFailed as i32,
            message: message.to_owned(),
            reason_code: code.to_owned(),
            reason_params: [("missions".to_owned(), "2".to_owned())].into(),
            retry_after_secs: 30,
            ..Default::default()
        }
    }

    #[test]
    fn a_coded_install_hold_answers_as_a_refusal_with_its_code() {
        let Some(ApiError::Refused(refusal)) = install_failure(&failed("held: busy", "fleet_busy"))
        else {
            panic!("a coded hold must be a refusal");
        };
        assert_eq!(refusal.code, "fleet_busy");
        assert_eq!(
            refusal.params.get("missions").map(String::as_str),
            Some("2")
        );
        assert_eq!(refusal.retry_after_secs, 30);
        assert!(
            refusal.message.contains("held: busy"),
            "{}",
            refusal.message
        );
    }

    #[test]
    fn other_install_frames_keep_the_sentence_or_pass() {
        assert!(matches!(
            install_failure(&failed("unpacking the release: bad zip", "")),
            Some(ApiError::Refused(refusal))
                if refusal.code == codes::SW_INSTANCE_INSTALL_FAILED
                    && refusal.message.contains("bad zip")
        ));
        let progress = pb::InstallProgress {
            state: pb::InstallState::InstallExtracting as i32,
            ..Default::default()
        };
        assert!(install_failure(&progress).is_none());
    }
}
