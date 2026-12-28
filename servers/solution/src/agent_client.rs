//! The Solution's client of the agent control surface: which agent serves an install, and a
//! connection to it that carries this server's owner token.
//!
//! Kept out of the HTTP entity modules so that everything that talks to an agent answers "which
//! agent, and how do I reach it" the same way without depending on a route file.
//!
//! # Which agent is spoken to
//!
//! Operations target an install, but the one listening is the agent of that host. The link is
//! `agent_instance_id` (ADR-030), the same link the organization is inherited through, so a row
//! cut off from inheritance cannot be operated either, which is correct.
//!
//! | Row | Spoken to |
//! |---|---|
//! | The agent itself (`agent_id` set) | Its own address |
//! | Another install on that host | The address of the row `agent_instance_id` points at |
//! | A manual row tied to no agent | Nobody: refused with 409 |

use std::time::Duration;

use probe_proto::agent as pb;
use tonic::transport::Channel;
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};
use crate::message_codes as codes;
use axum::http::StatusCode;

/// Connect timeout for the agent control surface. A person is waiting on a button, so this is
/// not a place for a long wait.
const CONTROL_TIMEOUT: Duration = Duration::from_secs(3);

/// A host that vanished (power off, out of radio range) leaves a connection that never errors
/// by itself, and a stream on it would wait for good. An unanswered ping ends it. The answer
/// bound is generous so that a loaded host is not cut off.
const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(30);
const KEEPALIVE_TIMEOUT: Duration = Duration::from_mins(1);

/// One operation target: an install resolved together with the agent of its host.
///
/// `pub(crate)` so that every install trigger, a person's click or a control-plane signal,
/// answers "which agent do I talk to" with this one join.
pub(crate) struct Target {
    pub(crate) instance_id: Uuid,
    /// Family name of this install; `Control` selects its target by this name.
    pub(crate) package_name: String,
    /// `agent_id` of the agent row that listens. The key for writing the observation back.
    pub(crate) agent_id: String,
    /// Host name of that agent; the health frame carries it.
    pub(crate) agent_host_name: String,
    /// `ip:port`, as observed at approval.
    pub(crate) agent_address: String,
    /// The token the agent handed this server when it enrolled; every command carries it.
    pub(crate) agent_owner_token: Option<String>,
    /// OS of the host; strictly, the OS of the build the supervisor agent runs. This one value
    /// decides which artifact an install picks.
    pub(crate) agent_os: String,
    /// The machine this install is bound to. When either the robot or the equipment is set,
    /// force-stop is refused, because it has no control-plane safety check; this value is what that
    /// decision reads. Both `None` means the host is not a machine.
    pub(crate) robot_instance_id: Option<Uuid>,
    pub(crate) equipment_id: Option<Uuid>,
}

#[derive(sqlx::FromRow)]
struct TargetRow {
    instance_id: Uuid,
    package_name: String,
    agent_id: Option<String>,
    agent_host_name: String,
    agent_address: Option<String>,
    agent_owner_token: Option<String>,
    agent_os: String,
    robot_instance_id: Option<Uuid>,
    equipment_id: Option<Uuid>,
}

/// Resolves one install into an operation target.
///
/// One self-join covers all three cases. An agent row has an empty `agent_instance_id`, so
/// `COALESCE` picks its own id; an inheriting row joins its supervisor; a row tied to nothing
/// joins itself and is then caught below because its `agent_id` is empty.
///
/// # Errors
///
/// [`ApiError::NotFound`] when the install does not exist, and [`ApiError::Conflict`] when it is
/// not tied to a host agent.
pub(crate) async fn resolve(pool: &sqlx::PgPool, id: Uuid) -> ApiResult<Target> {
    let row: Option<TargetRow> = sqlx::query_as(
        "SELECT si.id                 AS instance_id,
                p.name                AS package_name,
                ag.agent_id           AS agent_id,
                ag.host_name          AS agent_host_name,
                ag.host_address       AS agent_address,
                ag.agent_owner_token  AS agent_owner_token,
                aga.os                AS agent_os,
                si.robot_instance_id  AS robot_instance_id,
                si.equipment_id       AS equipment_id
           FROM sw_instances si
           JOIN sw_release_artifacts a ON a.id = si.artifact_id
           JOIN sw_releases r ON r.id = a.release_id
           JOIN sw_packages p ON p.id = r.package_id
           JOIN sw_instances ag ON ag.id = COALESCE(si.agent_instance_id, si.id)
           JOIN sw_release_artifacts aga ON aga.id = ag.artifact_id
          WHERE si.id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;

    let row = row.ok_or(ApiError::NotFound)?;

    // A row tied to no agent cannot be operated. Remote operation exists only through an agent
    // (ADR-046), so this is a fact about the install, not a defect: manual rows from sites that
    // discovery broadcasts cannot reach are exactly this, and keeping them on the ledger is
    // correct.
    let (Some(agent_id), Some(agent_address)) = (row.agent_id, row.agent_address) else {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::SW_INSTANCE_NO_HOST_AGENT,
            [],
            "this instance is not tied to a host agent — remote operations exist only through one",
        ));
    };

    Ok(Target {
        instance_id: row.instance_id,
        package_name: row.package_name,
        agent_id,
        agent_host_name: row.agent_host_name,
        agent_address,
        agent_owner_token: row.agent_owner_token,
        agent_os: row.agent_os,
        robot_instance_id: row.robot_instance_id,
        equipment_id: row.equipment_id,
    })
}

pub(crate) type ControlClient = pb::agent_control_service_client::AgentControlServiceClient<
    tonic::service::interceptor::InterceptedService<Channel, OwnerToken>,
>;

/// Puts the token the agent handed this server on every call, so an agent enrolled with it
/// takes the command and one enrolled elsewhere refuses it (ADR-047 Amendment 2).
#[derive(Clone)]
pub(crate) struct OwnerToken(Option<tonic::metadata::MetadataValue<tonic::metadata::Ascii>>);

impl tonic::service::Interceptor for OwnerToken {
    fn call(
        &mut self,
        mut request: tonic::Request<()>,
    ) -> Result<tonic::Request<()>, tonic::Status> {
        if let Some(token) = &self.0 {
            request
                .metadata_mut()
                .insert("probe-owner-token", token.clone());
        }
        Ok(request)
    }
}

/// Connects to the agent control surface. `None` when it cannot, and the caller records that on
/// the ledger.
///
/// The scheme comes from `endpoint_for`, which picks `https` when the environment has TLS
/// material. The agent control surface requires a client certificate once mTLS is on, so a
/// hard-coded `http://` here would silently break only this connection.
pub(crate) async fn connect(target: &Target) -> Option<ControlClient> {
    connect_to(&target.agent_address, target.agent_owner_token.as_deref()).await
}

/// [`connect`] by address and owner token, for callers that walk every agent rather than one
/// install. `token` = `None` for calls any server may make (status, clock, enrollment).
pub(crate) async fn connect_to(address: &str, token: Option<&str>) -> Option<ControlClient> {
    let endpoint = probe_tls::grpc::endpoint_for(address)
        .ok()?
        .connect_timeout(CONTROL_TIMEOUT)
        .http2_keep_alive_interval(KEEPALIVE_INTERVAL)
        .keep_alive_timeout(KEEPALIVE_TIMEOUT);
    let channel = probe_tls::grpc::connect(&endpoint).await.ok()?;
    let header = token.and_then(|t| t.parse().ok());
    Some(ControlClient::new(
        tonic::service::interceptor::InterceptedService::new(channel, OwnerToken(header)),
    ))
}
