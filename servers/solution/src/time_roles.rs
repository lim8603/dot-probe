//! Telling each host what to do for time, and syncing them all at once (ADR-080).
//!
//! The server's own host serves NTP and follows the site NTP (`clock.source = ntp`) or its own
//! clock (`self`); every other host the server keeps follows the server's host and nothing
//! else. A host whose clock the site's IT keeps (`clock_management = site_it`) is left alone.
//! The agents turn the role into chrony or w32time settings.

use futures_util::StreamExt as _;
use probe_proto::agent as pb;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::agent_client::connect_to;
use crate::entities::settings::clock_source;

/// Hosts told at once.
const PARALLEL: usize = 16;

/// What one host does for time, as stored in `sw_instances.time_role`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Role {
    pub serve: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub upstream: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub server: String,
}

/// One agent host as the role decision sees it.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Host {
    pub id: Uuid,
    pub host_name: String,
    pub host_address: String,
    pub solution_host: bool,
    pub clock_management: String,
    pub time_role: Option<serde_json::Value>,
    pub time_role_error: Option<String>,
    /// The token the agent handed this server; its commands carry it.
    pub owner_token: Option<String>,
}

/// Why a host has no time role, or why it failed a sync-all.
///
/// `code` is one of [`FAULT_CODES`], fixed so a screen can word it in its own
/// language; `detail` is the server's or the agent's own text, kept beside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeFault {
    pub code: &'static str,
    pub detail: String,
}

/// Every code a [`TimeFault`] carries.
pub const FAULT_CODES: [&str; 6] = [
    "server_host_unknown",
    "server_host_loopback",
    "agent_unreachable",
    "agent_owned_elsewhere",
    "agent_call_failed",
    "agent_refused",
];

impl TimeFault {
    fn new(code: &'static str, detail: impl Into<String>) -> Self {
        debug_assert!(FAULT_CODES.contains(&code), "{code}");
        Self {
            code,
            detail: detail.into(),
        }
    }

    /// A command the agent did not run: another server owns the host, or the
    /// call failed on the way.
    fn from_status(status: &tonic::Status) -> Self {
        let code = if status.code() == tonic::Code::PermissionDenied {
            "agent_owned_elsewhere"
        } else {
            "agent_call_failed"
        };
        Self::new(code, status.message())
    }

    fn unreachable() -> Self {
        Self::new("agent_unreachable", "the agent cannot be reached")
    }
}

/// The role `host` should have, or why it has none.
///
/// # Errors
///
/// A fault when a follower cannot be pointed anywhere: the server's host is not known yet,
/// or only by a loopback address the others cannot reach.
pub fn role_for(
    host: &Host,
    source: &str,
    ntp_servers: &[String],
    server_host: Option<&str>,
) -> Result<Option<Role>, TimeFault> {
    if host.clock_management != "solution" {
        return Ok(None);
    }
    if host.solution_host {
        return Ok(Some(Role {
            serve: true,
            upstream: if source == "ntp" {
                ntp_servers.to_vec()
            } else {
                Vec::new()
            },
            server: String::new(),
        }));
    }
    let server = server_host.ok_or_else(|| {
        TimeFault::new(
            "server_host_unknown",
            "the server's own host is not known yet: approve the agent on this server's machine",
        )
    })?;
    if server
        .parse::<std::net::IpAddr>()
        .is_ok_and(|ip| ip.is_loopback())
    {
        return Err(TimeFault::new(
            "server_host_loopback",
            format!(
                "the server's host is known only as {server}, which other hosts cannot reach: \
                 approve its agent from a scan over the site network"
            ),
        ));
    }
    Ok(Some(Role {
        serve: false,
        upstream: Vec::new(),
        server: server.to_owned(),
    }))
}

/// The address part of `host:port`, brackets taken off an IPv6 literal.
pub(crate) fn address_only(host_address: &str) -> &str {
    let host = host_address
        .rsplit_once(':')
        .filter(|(h, p)| !h.is_empty() && p.parse::<u16>().is_ok() && !h.ends_with(':'))
        .map_or(host_address, |(h, _)| h);
    host.trim_start_matches('[').trim_end_matches(']')
}

/// Every agent host the server keeps, with what the role decision needs.
async fn hosts(pool: &PgPool) -> Result<Vec<Host>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, host_name, host_address, solution_host, clock_management,
                time_role, time_role_error, agent_owner_token AS owner_token
           FROM sw_instances
          WHERE agent_id IS NOT NULL AND host_address IS NOT NULL",
    )
    .fetch_all(pool)
    .await
}

/// Sends `role` and returns the agent's reply; `Err` = could not ask.
async fn send_role(
    address: &str,
    token: Option<&str>,
    role: &Role,
) -> Result<pb::TimeReply, TimeFault> {
    let mut client = connect_to(address, token)
        .await
        .ok_or_else(TimeFault::unreachable)?;
    client
        .set_time_role(pb::TimeRoleRequest {
            envelope: None,
            serve: role.serve,
            upstream: role.upstream.clone(),
            server: role.server.clone(),
        })
        .await
        .map(tonic::Response::into_inner)
        .map_err(|e| TimeFault::from_status(&e))
}

async fn record_role(
    pool: &PgPool,
    id: Uuid,
    role: Option<&Role>,
    fault: Option<&TimeFault>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE sw_instances
            SET time_role = COALESCE($2, time_role), time_role_error = $3,
                time_role_error_code = $4
          WHERE id = $1",
    )
    .bind(id)
    .bind(role.map(|r| serde_json::to_value(r).unwrap_or_default()))
    .bind(fault.map(|f| f.detail.as_str()))
    .bind(fault.map(|f| f.code))
    .execute(pool)
    .await?;
    Ok(())
}

/// Brings every kept host to its role; `force` sends even to hosts that already took it.
/// Returns what each host came to: `(id, fault)` with `None` = the role stands.
///
/// # Errors
///
/// Database errors only.
pub async fn push_roles(
    pool: &PgPool,
    force: bool,
) -> Result<Vec<(Uuid, Option<TimeFault>)>, sqlx::Error> {
    push_roles_to(pool, force, None).await
}

/// [`push_roles`] for the hosts in `only`, every kept host when `None`.
async fn push_roles_to(
    pool: &PgPool,
    force: bool,
    only: Option<&[Uuid]>,
) -> Result<Vec<(Uuid, Option<TimeFault>)>, sqlx::Error> {
    let (source, ntp_servers) = clock_source(pool).await?;
    let all = hosts(pool).await?;
    let server_host = all
        .iter()
        .find(|h| h.solution_host)
        .map(|h| address_only(&h.host_address).to_owned());

    let mut work = Vec::new();
    let mut outcomes = Vec::new();
    for host in all
        .into_iter()
        .filter(|h| only.is_none_or(|ids| ids.contains(&h.id)))
    {
        match role_for(&host, &source, &ntp_servers, server_host.as_deref()) {
            // No role to take, so no fault left from taking one.
            Ok(None) if host.time_role_error.is_some() => {
                record_role(pool, host.id, None, None).await?;
            }
            Ok(None) => {}
            Err(fault) => {
                if host.time_role_error.as_deref() != Some(fault.detail.as_str()) {
                    tracing::warn!(host = %host.host_name, reason = %fault.detail, "cannot point this host's time service");
                }
                record_role(pool, host.id, None, Some(&fault)).await?;
                outcomes.push((host.id, Some(fault)));
            }
            Ok(Some(role)) => {
                let taken = host
                    .time_role
                    .as_ref()
                    .and_then(|v| serde_json::from_value::<Role>(v.clone()).ok());
                if force || taken.as_ref() != Some(&role) || host.time_role_error.is_some() {
                    work.push((host, role));
                } else {
                    outcomes.push((host.id, None));
                }
            }
        }
    }

    let replies: Vec<_> = futures_util::stream::iter(work)
        .map(|(host, role)| async move {
            let reply = send_role(&host.host_address, host.owner_token.as_deref(), &role).await;
            (host, role, reply)
        })
        .buffer_unordered(PARALLEL)
        .collect()
        .await;
    for (host, role, reply) in replies {
        let fault = match reply {
            Ok(r) if r.ok => None,
            Ok(r) => Some(TimeFault::new("agent_refused", r.reason)),
            Err(e) => Some(e),
        };
        if let Some(f) = &fault
            && host.time_role_error.as_deref() != Some(f.detail.as_str())
        {
            tracing::warn!(host = %host.host_name, error = %f.detail, "the host did not take its time role");
        }
        record_role(
            pool,
            host.id,
            fault.is_none().then_some(&role),
            fault.as_ref(),
        )
        .await?;
        outcomes.push((host.id, fault));
    }
    Ok(outcomes)
}

/// Reads every kept host's time service state onto its row.
///
/// # Errors
///
/// Database errors only.
pub async fn read_states(pool: &PgPool) -> Result<(), sqlx::Error> {
    let kept: Vec<(Uuid, String, String, bool, Option<String>)> = sqlx::query_as(
        "SELECT id, host_name, host_address, solution_host, agent_owner_token FROM sw_instances
          WHERE agent_id IS NOT NULL AND host_address IS NOT NULL
            AND clock_management = 'solution'",
    )
    .fetch_all(pool)
    .await?;
    let (source, _) = clock_source(pool).await?;
    let states: Vec<_> = futures_util::stream::iter(kept)
        .map(|(id, host, address, server, token)| async move {
            let reply = match connect_to(&address, token.as_deref()).await {
                Some(mut c) => c
                    .get_time_status(pb::GetTimeStatusRequest { envelope: None })
                    .await
                    .ok()
                    .map(tonic::Response::into_inner),
                None => None,
            };
            (id, host, server, reply)
        })
        .buffer_unordered(PARALLEL)
        .collect()
        .await;
    for (id, host, server, reply) in states {
        let Some(service) = reply.and_then(|r| r.status) else {
            continue;
        };
        let was: Option<bool> = sqlx::query_scalar(
            "UPDATE sw_instances s
                SET time_synced = $2, time_source = $3, time_checked_at = now()
               FROM (SELECT time_synced FROM sw_instances WHERE id = $1) before
              WHERE s.id = $1
          RETURNING before.time_synced",
        )
        .bind(id)
        .bind(service.synced)
        .bind(&service.source)
        .fetch_one(pool)
        .await?;
        // The server's host following the site NTP and losing it is the one that matters:
        // every other host follows it.
        if server && source == "ntp" && !service.synced && was != Some(false) {
            tracing::error!(%host, source = %service.source, "the server's host has lost the site NTP; the hosts it keeps drift with it");
        }
    }
    Ok(())
}

/// One host's part in a sync-all.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct SyncResult {
    pub instance_id: Uuid,
    pub host_name: String,
    /// The role stands and the service answered after the resync.
    pub ok: bool,
    /// Why not, in the tool's or the agent's words.
    pub reason: String,
    /// Why not, as one of the time fault codes; `null` when it went through,
    /// and on results recorded before the codes.
    pub reason_code: Option<String>,
    pub synced: Option<bool>,
    pub source: Option<String>,
    /// How far off the service still says it is, when it says.
    pub offset_ms: Option<f64>,
}

/// A sync-all and what each host came to.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct SyncRun {
    pub id: Uuid,
    pub requested_by: Option<Uuid>,
    pub started_at: chrono::DateTime<chrono::Utc>,
    pub finished_at: Option<chrono::DateTime<chrono::Utc>>,
    pub results: Vec<SyncResult>,
}

/// Sends every kept host (or those in `only`) its role again and resyncs it now; the server's
/// host first, so the others step to a settled reference. Records the run.
///
/// # Errors
///
/// Database errors only.
pub async fn sync_all(
    pool: &PgPool,
    requested_by: Option<Uuid>,
    only: Option<&[Uuid]>,
) -> Result<SyncRun, sqlx::Error> {
    let run: Uuid =
        sqlx::query_scalar("INSERT INTO clock_sync_runs (requested_by) VALUES ($1) RETURNING id")
            .bind(requested_by)
            .fetch_one(pool)
            .await?;
    let roles = push_roles_to(pool, true, only).await?;
    let mut results: Vec<(Uuid, Result<pb::TimeReply, TimeFault>)> = Vec::new();
    for (id, fault) in &roles {
        if let Some(f) = fault {
            results.push((*id, Err(f.clone())));
        }
    }
    let ready: Vec<Uuid> = roles
        .iter()
        .filter(|(_, fault)| fault.is_none())
        .map(|(id, _)| *id)
        .collect();
    for server in [true, false] {
        // Read again before each group: a host handed to the site's IT while the
        // server's host resynced is only measured from then on (ADR-080).
        let group: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
            "SELECT id, host_address, agent_owner_token
               FROM sw_instances
              WHERE id = ANY($1) AND solution_host = $2 AND clock_management = 'solution'",
        )
        .bind(&ready)
        .bind(server)
        .fetch_all(pool)
        .await?;
        let replies: Vec<_> =
            futures_util::stream::iter(group)
                .map(|(id, address, token)| async move {
                    (id, resync(&address, token.as_deref()).await)
                })
                .buffer_unordered(PARALLEL)
                .collect()
                .await;
        results.extend(replies);
    }

    for (id, reply) in &results {
        let (ok, reason, code, status) = match reply {
            Ok(r) => (
                r.ok,
                r.reason.clone(),
                refused(r).map(|f| f.code),
                r.status.clone(),
            ),
            Err(f) => (false, f.detail.clone(), Some(f.code), None),
        };
        sqlx::query(
            "INSERT INTO clock_sync_results
                    (run_id, instance_id, ok, reason, reason_code, synced, source, offset_ms)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(run)
        .bind(id)
        .bind(ok)
        .bind(&reason)
        .bind(code)
        .bind(status.as_ref().map(|s| s.synced))
        .bind(status.as_ref().map(|s| s.source.clone()))
        .bind(status.as_ref().and_then(|s| s.offset_ms))
        .execute(pool)
        .await?;
    }
    sqlx::query("UPDATE clock_sync_runs SET finished_at = now() WHERE id = $1")
        .bind(run)
        .execute(pool)
        .await?;
    run_by_id(pool, run).await?.ok_or(sqlx::Error::RowNotFound)
}

/// The fault in a reply the agent answered but did not carry out: its time
/// service refused or did not settle. `None` when it went through.
pub(crate) fn refused(reply: &pb::TimeReply) -> Option<TimeFault> {
    (!reply.ok).then(|| TimeFault::new("agent_refused", reply.reason.clone()))
}

pub(crate) async fn resync(address: &str, token: Option<&str>) -> Result<pb::TimeReply, TimeFault> {
    let mut client = connect_to(address, token)
        .await
        .ok_or_else(TimeFault::unreachable)?;
    client
        .resync_time(pb::ResyncTimeRequest { envelope: None })
        .await
        .map(tonic::Response::into_inner)
        .map_err(|e| TimeFault::from_status(&e))
}

/// The most recent sync-all with its results, `None` before the first.
///
/// # Errors
///
/// Database errors only.
pub async fn latest_run(pool: &PgPool) -> Result<Option<SyncRun>, sqlx::Error> {
    let latest: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM clock_sync_runs ORDER BY started_at DESC LIMIT 1")
            .fetch_optional(pool)
            .await?;
    match latest {
        Some(id) => run_by_id(pool, id).await,
        None => Ok(None),
    }
}

/// `id, requested_by, started_at, finished_at` of a run.
type RunRow = (
    Uuid,
    Option<Uuid>,
    chrono::DateTime<chrono::Utc>,
    Option<chrono::DateTime<chrono::Utc>>,
);

/// One sync-all with its results.
async fn run_by_id(pool: &PgPool, id: Uuid) -> Result<Option<SyncRun>, sqlx::Error> {
    let run: Option<RunRow> = sqlx::query_as(
        "SELECT id, requested_by, started_at, finished_at FROM clock_sync_runs WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    let Some((id, requested_by, started_at, finished_at)) = run else {
        return Ok(None);
    };
    let results = sqlx::query_as::<_, SyncResult>(
        "SELECT r.instance_id, si.host_name, r.ok, r.reason, r.reason_code,
                r.synced, r.source, r.offset_ms
           FROM clock_sync_results r JOIN sw_instances si ON si.id = r.instance_id
          WHERE r.run_id = $1
          ORDER BY r.ok, si.host_name",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;
    Ok(Some(SyncRun {
        id,
        requested_by,
        started_at,
        finished_at,
        results,
    }))
}

#[cfg(test)]
mod tests {
    use super::{Host, Role, address_only, refused, role_for};
    use probe_proto::agent as pb;
    use uuid::Uuid;

    #[test]
    fn a_reply_the_agent_did_not_carry_out_is_a_refusal() {
        let reply = |ok: bool| pb::TimeReply {
            envelope: None,
            ok,
            reason: if ok {
                String::new()
            } else {
                "chronyc failed".to_owned()
            },
            status: None,
        };
        assert_eq!(refused(&reply(true)), None);
        let fault = refused(&reply(false)).expect("a refusal");
        assert_eq!(fault.code, "agent_refused");
        assert_eq!(fault.detail, "chronyc failed");
    }

    fn host(server: bool, management: &str) -> Host {
        Host {
            id: Uuid::nil(),
            host_name: "h".to_owned(),
            host_address: "10.0.0.9:27410".to_owned(),
            solution_host: server,
            clock_management: management.to_owned(),
            time_role: None,
            time_role_error: None,
            owner_token: None,
        }
    }

    #[test]
    fn the_server_host_serves_and_follows_the_site_ntp_only_when_told_to() {
        let ntp = vec!["ntp1".to_owned()];
        let r = role_for(&host(true, "solution"), "ntp", &ntp, None)
            .unwrap()
            .unwrap();
        assert_eq!(
            r,
            Role {
                serve: true,
                upstream: ntp.clone(),
                server: String::new()
            }
        );
        let own = role_for(&host(true, "solution"), "self", &ntp, None)
            .unwrap()
            .unwrap();
        assert!(own.serve && own.upstream.is_empty(), "self = its own clock");
    }

    #[test]
    fn the_others_follow_the_server_host_and_site_it_is_left_alone() {
        let r = role_for(&host(false, "solution"), "ntp", &[], Some("10.0.0.2"))
            .unwrap()
            .unwrap();
        assert_eq!(
            r,
            Role {
                serve: false,
                upstream: vec![],
                server: "10.0.0.2".to_owned()
            }
        );
        assert_eq!(
            role_for(&host(false, "site_it"), "ntp", &[], Some("10.0.0.2")).unwrap(),
            None
        );
        assert!(
            role_for(&host(false, "solution"), "ntp", &[], None).is_err(),
            "no server host yet"
        );
        assert!(
            role_for(&host(false, "solution"), "ntp", &[], Some("127.0.0.1")).is_err(),
            "loopback is not reachable"
        );
    }

    #[test]
    fn the_port_comes_off_an_address() {
        assert_eq!(address_only("10.0.0.2:27410"), "10.0.0.2");
        assert_eq!(address_only("[fe80::1]:27410"), "fe80::1");
        assert_eq!(address_only("host.site:27410"), "host.site");
        assert_eq!(address_only("10.0.0.2"), "10.0.0.2");
    }
}
