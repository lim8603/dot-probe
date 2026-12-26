//! Agent discovery: a candidate is not a ledger row (ADR-047).
//!
//! Nothing guarantees that whatever answered a broadcast is our agent. An answer therefore
//! stands only as a candidate, and becomes an `sw_instances` row at the moment a person approves
//! it. That approval is the first barrier for the connection's identity: a signature proves what
//! is installed, not who is talking, so this gate is needed.
//!
//! # Why candidates are not stored in the database
//!
//! A candidate is an observation, not a fact. It changes with every scan, and a host that just
//! went down is absent from the next one. As a table, it would produce rows that are on the
//! ledger although nobody approved them, mixing observations into what the ledger must answer
//! ("what runs in which organization"). Candidates live in process memory; only approved ones
//! go to the table.
//!
//! # Why this module lives under `entities/`
//!
//! The `authz_sweep` inventory scans only the route declarations under `src/entities/`. Outside
//! it, a new mutating route would ship with no role classification and nobody would notice.
//!
//! The inventory scans source text, so it also picks up route notation inside comments. Prose
//! in this module avoids the method-call form for that reason.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use probe_proto::agent as pb;
use prost::Message as _;
use serde::{Deserialize, Serialize};
use tokio::net::UdpSocket;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::{AuthUser, require_sw_install};
use crate::error::{ApiError, ApiResult};
use crate::message_codes as codes;

/// Env var: the UDP port agents listen on for discovery queries. Its default, [`DEFAULT_PORT`],
/// must match the agent's `DEFAULT_DISCOVERY_PORT`.
const ENV_PORT: &str = "PROBE_AGENT_DISCOVERY_PORT";
/// Env var: where to send the query, a comma-separated list. Defaults to the limited broadcast
/// address.
///
/// A list because a broadcast does not cross subnets (ADR-047). On routed sites the operator
/// names the targets; that is the third way in, beside mDNS and manual registration.
const ENV_TARGETS: &str = "PROBE_AGENT_DISCOVERY_TARGETS";
/// Env var: the window for collecting answers, in milliseconds.
const ENV_WINDOW_MS: &str = "PROBE_AGENT_DISCOVERY_WINDOW_MS";
/// `0` / `false` turns the mDNS browse off for sites that block multicast
/// (the UDP probe still runs). A scan request may override per call.
const ENV_MDNS: &str = "PROBE_AGENT_DISCOVERY_MDNS";

const DEFAULT_PORT: u16 = 27411;
const DEFAULT_TARGETS: &str = "255.255.255.255";
const DEFAULT_WINDOW_MS: u64 = 700;
/// Shortest and longest window a request may ask for, in milliseconds. The request stays
/// open for the whole window.
const WINDOW_RANGE_MS: std::ops::RangeInclusive<u64> = 100..=30_000;
/// Same value as the agent's `MAX_DATAGRAM_BYTES`.
const MAX_DATAGRAM_BYTES: usize = 1200;
/// How long to wait when asking for the state right after approval. When the agent cannot be
/// reached the row still stands, only as `Unreachable`: approval is a person's decision and the
/// network does not cancel it.
const STATUS_TIMEOUT: Duration = Duration::from_secs(3);

/// One host that answered a scan.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct AgentCandidate {
    /// Identifier persisted on the host; the same across restarts.
    pub agent_id: String,
    pub host_name: String,
    /// Where the answer came from: observed by us, not claimed by the agent.
    pub host_address: String,
    pub control_port: u16,
    pub agent_version: String,
    pub os: String,
    pub protocol_version: u32,
    pub discovered_at: DateTime<Utc>,
    /// Whether the host is already on the ledger, so an operator does not approve one machine
    /// twice.
    pub already_registered: bool,
    /// Which discovery paths saw the host: `"udp"`, `"mdns"`, or both.
    ///
    /// One host can answer on both paths at once, so a single-valued `sw_instances.source` would
    /// have to pick one arbitrarily. The ledger records `Discovered` and the paths stay on the
    /// candidate. That is where the diagnostic value is: seen only over mDNS means broadcast is
    /// blocked, and the reverse means multicast is blocked.
    pub via: Vec<String>,
    /// Other addresses that answered with the same `agent_id`. Empty is normal.
    ///
    /// Sites commonly build several machines by cloning one fully set-up disk. `agent_id` is the
    /// `<root>/agent-id` file, so it travels with the clone; within one batch, answers from
    /// different addresses with the same id are the evidence.
    ///
    /// The addresses are trustworthy because they are observed: the datagram's source, not a value
    /// the agent claims. That is why the decision can rest on them.
    ///
    /// Decided only within the UDP batch. mDNS may advertise one host under several addresses (one
    /// per interface), so using the address as a key there would make a normal single host look
    /// cloned.
    pub clone_addresses: Vec<String>,
    /// The server the host says it is enrolled with; `None` when none, or seen over mDNS only
    /// (the record there is fixed at the agent's start).
    pub owner_server_id: Option<String>,
    pub owner_server_name: Option<String>,
    /// Enrolled with a server other than this one. Approving needs `take_over`; the agent
    /// refuses otherwise (ADR-047 Amendment 2).
    pub owned_elsewhere: bool,
}

/// Service type advertised over mDNS. Must equal `probe_agent_server::discovery::SERVICE_TYPE`.
const SERVICE_TYPE: &str = "_probe-agent._tcp.local.";

/// mDNS TXT keys: a copy of the agent's `discovery::txt`.
///
/// Copied to avoid a runtime dependency between server crates. The unit test
/// `the_mdns_contract_matches_the_agents` reads the agent crate as a dev-dependency and asserts
/// the values match, so the copy stays but cannot diverge.
mod txt {
    pub const AGENT_ID: &str = "id";
    pub const HOST_NAME: &str = "host";
    pub const AGENT_VERSION: &str = "ver";
    pub const OS: &str = "os";
    pub const PROTOCOL_VERSION: &str = "proto";
}

/// Discovery path names, carried in a candidate's `via`.
const VIA_UDP: &str = "udp";
const VIA_MDNS: &str = "mdns";

/// The last scan's result. Lives only in process memory.
#[derive(Debug, Default)]
pub struct CandidateStore {
    seen: RwLock<HashMap<String, AgentCandidate>>,
}

impl CandidateStore {
    /// An empty store.
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn replace(&self, found: Vec<AgentCandidate>) {
        // Recover the guard rather than panicking: this is an in-memory cache of discovered agents,
        // and a lock poisoned by one panicking request would otherwise take discovery down for the
        // rest of the process's life, every later call panicking on the same poison.
        let mut seen = self.seen.write().unwrap_or_else(PoisonError::into_inner);
        seen.clear();
        for c in found {
            seen.insert(c.agent_id.clone(), c);
        }
    }

    fn list(&self) -> Vec<AgentCandidate> {
        let seen = self.seen.read().unwrap_or_else(PoisonError::into_inner);
        let mut out: Vec<_> = seen.values().cloned().collect();
        out.sort_by(|a, b| a.host_name.cmp(&b.host_name));
        out
    }

    fn get(&self, agent_id: &str) -> Option<AgentCandidate> {
        self.seen
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(agent_id)
            .cloned()
    }
}

/// `/agent-discovery` routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/agent-discovery/scan", post(scan))
        .route("/agent-discovery/candidates", get(list))
        .route(
            "/agent-discovery/candidates/{agent_id}/approve",
            post(approve),
        )
        .route(
            "/agent-discovery/candidates/{agent_id}/rebind",
            post(rebind),
        )
        .route(
            "/agent-discovery/candidates/{agent_id}/host-info",
            post(host_info),
        )
}

fn env_or<T: std::str::FromStr>(name: &str, fallback: T) -> T {
    std::env::var(name)
        .ok()
        .and_then(|raw| raw.parse().ok())
        .unwrap_or(fallback)
}

/// Scan request. Empty fields fall back to the environment defaults.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct ScanRequest {
    /// IPv4 addresses to send the query to, each a host or the broadcast address of a subnet.
    /// Neither a host name nor a subnet in CIDR form is accepted. A broadcast to
    /// 255.255.255.255 does not cross subnets (ADR-047), so on routed sites the operator lists
    /// the addresses in the other subnets here.
    pub targets: Option<Vec<String>>,
    /// Window for collecting answers, in milliseconds, from 100 to 30000. The request stays open
    /// that long.
    pub window_ms: Option<u64>,
    /// Port the agents listen on for the query. Empty uses the environment default; accepted per
    /// request for sites where the agent had to run on another port.
    pub port: Option<u16>,
    /// Whether to run the mDNS browse. Empty uses the environment default
    /// (`PROBE_AGENT_DISCOVERY_MDNS`, on by default). Sites that block multicast turn it off and
    /// use the UDP probe only; joining multicast prompts the host firewall, so calls aimed only at
    /// loopback (tests) turn it off as well.
    pub mdns: Option<bool>,
}

/// Resolves the target list from the request and the environment. A malformed address is
/// returned right away: skipping it silently would leave the operator unable to tell "nobody is
/// there" from "I mistyped the address".
fn resolve_targets(req: &ScanRequest) -> ApiResult<Vec<IpAddr>> {
    let raw: Vec<String> = match &req.targets {
        Some(list) if !list.is_empty() => list.clone(),
        _ => std::env::var(ENV_TARGETS)
            .unwrap_or_else(|_| DEFAULT_TARGETS.to_owned())
            .split(',')
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect(),
    };
    if raw.is_empty() {
        return Err(ApiError::coded(
            StatusCode::UNPROCESSABLE_ENTITY,
            codes::AGENT_NO_SCAN_TARGET,
            [("env", ENV_TARGETS.to_owned())],
            format!("no discovery target: pass `targets` or set {ENV_TARGETS}"),
        ));
    }
    raw.iter()
        .map(|t| {
            t.parse::<Ipv4Addr>().map(IpAddr::from).map_err(|_| {
                ApiError::coded(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    codes::AGENT_SCAN_TARGET_INVALID,
                    [("target", t.clone())],
                    format!("`{t}` is not an IPv4 address"),
                )
            })
        })
        .collect()
}

/// Sends the query to the targets and collects answers until the window closes.
///
/// An unknown protocol version is not dropped silently: a host that is invisible and a host
/// that could not be read are different events for the operator, so it stands as a candidate
/// with its version shown.
async fn probe_subnet(
    targets: &[IpAddr],
    window: Duration,
    port: u16,
) -> Result<Vec<AgentCandidate>, String> {
    // Loopback targets get a loopback socket: a wildcard bind is what makes the host firewall ask
    // about this binary, and every test build is a new binary (the hash in its name), which would
    // mean one prompt per rebuild.
    let bind_ip: IpAddr = if targets.iter().all(IpAddr::is_loopback) {
        IpAddr::from([127, 0, 0, 1])
    } else {
        IpAddr::from([0, 0, 0, 0])
    };
    let socket = UdpSocket::bind(SocketAddr::new(bind_ip, 0))
        .await
        .map_err(|e| format!("cannot open a discovery socket: {e}"))?;
    socket
        .set_broadcast(true)
        .map_err(|e| format!("cannot enable broadcast: {e}"))?;

    // Marker for this round. Late answers from an earlier round would otherwise keep a host that
    // is already gone as a candidate.
    let nonce = Uuid::new_v4().to_string();
    let payload = pb::AgentProbe {
        protocol_version: 1,
        nonce: nonce.clone(),
    }
    .encode_to_vec();

    let mut sent = 0_usize;
    for ip in targets {
        match socket.send_to(&payload, SocketAddr::new(*ip, port)).await {
            Ok(_) => sent += 1,
            // One blocked target does not fail the whole scan: the others can still answer, and the
            // operator sees "this many are there" rather than "nobody".
            Err(e) => tracing::warn!(target = %ip, error = %e, "discovery probe failed"),
        }
    }
    if sent == 0 {
        return Err("every discovery target refused the probe".to_owned());
    }

    // The key is `(id, address)` on purpose. Keyed by `agent_id` alone, the later of two cloned
    // machines would silently overwrite the earlier one, and the operator would never see that
    // there are two.
    let mut found: HashMap<(String, String), AgentCandidate> = HashMap::new();
    let mut buf = vec![0_u8; MAX_DATAGRAM_BYTES];
    let deadline = tokio::time::Instant::now() + window;
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            break;
        }
        let Ok(Ok((len, from))) = tokio::time::timeout(remaining, socket.recv_from(&mut buf)).await
        else {
            break;
        };
        let Ok(reply) = pb::AgentAnnouncement::decode(&buf[..len]) else {
            continue;
        };
        if reply.nonce != nonce || reply.agent_id.is_empty() {
            continue;
        }
        let port = u16::try_from(reply.control_port).unwrap_or(0);
        let address = from.ip().to_string();
        let owner_server_id = Some(reply.owner_server_id).filter(|s| !s.is_empty());
        let owner_server_name = owner_server_id.as_ref().map(|_| reply.owner_server_name);
        found.insert(
            (reply.agent_id.clone(), address.clone()),
            AgentCandidate {
                agent_id: reply.agent_id,
                host_name: reply.host_name,
                host_address: address,
                control_port: port,
                agent_version: reply.agent_version,
                os: reply.os,
                protocol_version: reply.protocol_version,
                discovered_at: Utc::now(),
                already_registered: false,
                via: vec![VIA_UDP.to_owned()],
                clone_addresses: Vec::new(),
                owner_server_id,
                owner_server_name,
                owned_elsewhere: false,
            },
        );
    }
    Ok(fold_clones(found.into_values().collect()))
}

/// Folds the addresses that answered with one `agent_id` into one candidate, keeping the facts.
///
/// Folded because ledger matching, the store and approval all key on `agent_id`. One row per
/// clone would raise "which one do I approve", and the answer is neither: the machines have to
/// be separated first. So one line saying "this id answered from three addresses" is the honest
/// form.
///
/// The surviving candidate is the first address in ascending order. An arbitrary pick would
/// change the representative on every scan and make the screen flicker.
fn fold_clones(mut all: Vec<AgentCandidate>) -> Vec<AgentCandidate> {
    all.sort_by(|a, b| {
        a.agent_id
            .cmp(&b.agent_id)
            .then_with(|| a.host_address.cmp(&b.host_address))
    });

    let mut out: Vec<AgentCandidate> = Vec::new();
    for candidate in all {
        match out.last_mut() {
            Some(kept) if kept.agent_id == candidate.agent_id => {
                // Same address, same machine: a host may answer twice within one window
                // (retransmission). The caller already folds by `(id, address)`, but this does not
                // rely on it: what is counted here becomes the warning, and a normal site seeing
                // "cloned" on every scan is the worst failure.
                if kept.host_address != candidate.host_address
                    && !kept.clone_addresses.contains(&candidate.host_address)
                {
                    kept.clone_addresses.push(candidate.host_address);
                }
            }
            _ => out.push(candidate),
        }
    }
    out
}

/// The second path: browses `_probe-agent._tcp`.
///
/// A failure does not fail the scan. Sites that block multicast are common, and there the UDP
/// path answers. Two paths exist to cover each other's blind spots, so stopping everything when
/// one of them dies would defeat the design.
async fn browse_mdns(window: Duration) -> Vec<AgentCandidate> {
    let daemon = match mdns_sd::ServiceDaemon::new() {
        Ok(d) => d,
        Err(e) => {
            tracing::warn!(error = %e, "mDNS unavailable — the UDP path still ran");
            return Vec::new();
        }
    };
    let Ok(events) = daemon.browse(SERVICE_TYPE) else {
        let _ = daemon.shutdown();
        return Vec::new();
    };

    let mut found: HashMap<String, AgentCandidate> = HashMap::new();
    let deadline = tokio::time::Instant::now() + window;
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            break;
        }
        let Ok(Ok(event)) = tokio::time::timeout(remaining, events.recv_async()).await else {
            break;
        };
        let mdns_sd::ServiceEvent::ServiceResolved(info) = event else {
            continue;
        };
        let props = info.get_properties();
        let get = |key: &str| {
            props
                .get_property_val_str(key)
                .unwrap_or_default()
                .to_owned()
        };
        let agent_id = get(txt::AGENT_ID);
        if agent_id.is_empty() {
            // Uses our service type without our TXT record; it cannot stand as a candidate.
            tracing::debug!(
                name = info.get_fullname(),
                "mDNS answer without an agent id"
            );
            continue;
        }
        // The address is observed here as well; the TXT record claims no address.
        let address = info
            .get_addresses()
            .iter()
            .next()
            .map_or_else(|| "unknown".to_owned(), ToString::to_string);
        found.insert(
            agent_id.clone(),
            AgentCandidate {
                agent_id,
                host_name: get(txt::HOST_NAME),
                host_address: address,
                control_port: info.get_port(),
                agent_version: get(txt::AGENT_VERSION),
                os: get(txt::OS),
                protocol_version: get(txt::PROTOCOL_VERSION).parse().unwrap_or(0),
                discovered_at: Utc::now(),
                already_registered: false,
                via: vec![VIA_MDNS.to_owned()],
                clone_addresses: Vec::new(),
                owner_server_id: None,
                owner_server_name: None,
                owned_elsewhere: false,
            },
        );
    }
    let _ = daemon.shutdown();
    found.into_values().collect()
}

/// Merges the two paths' results. One host can answer on both, so `via` is the union and the
/// other fields keep the UDP answer: we queried for it, so its timing is certain.
fn merge(udp: Vec<AgentCandidate>, mdns: Vec<AgentCandidate>) -> Vec<AgentCandidate> {
    let mut by_id: HashMap<String, AgentCandidate> = HashMap::new();
    for c in udp {
        by_id.insert(c.agent_id.clone(), c);
    }
    for c in mdns {
        match by_id.get_mut(&c.agent_id) {
            Some(existing) => {
                if !existing.via.contains(&VIA_MDNS.to_owned()) {
                    existing.via.push(VIA_MDNS.to_owned());
                }
            }
            None => {
                by_id.insert(c.agent_id.clone(), c);
            }
        }
    }
    by_id.into_values().collect()
}

/// Marks the hosts already on the ledger.
///
/// The key is `agent_id`, not the name, for two reasons. Approval can rename a host, so the
/// ledger name and the OS host name a candidate announces diverge; matching by name would miss
/// the machine and let it be approved twice. And a person renaming the PC would break name
/// matching anyway. `agent_id` persists on the host and survives restarts
/// (`AgentAnnouncement`).
async fn mark_registered(state: &AppState, found: &mut [AgentCandidate]) -> ApiResult<()> {
    let (server_id, _) = crate::entities::settings::server_identity(&state.pool).await?;
    for c in found.iter_mut() {
        c.owned_elsewhere = c.owner_server_id.as_ref().is_some_and(|o| *o != server_id);
        let exists: Option<Uuid> =
            sqlx::query_scalar("SELECT id FROM sw_instances WHERE agent_id = $1 LIMIT 1")
                .bind(&c.agent_id)
                .fetch_optional(&state.pool)
                .await?;
        c.already_registered = exists.is_some();
    }
    Ok(())
}

/// Scans for agents over UDP (and mDNS unless turned off) and replaces the candidate list.
///
/// Answers only the hosts that answered this round, each marked with whether it is already on
/// the ledger. Requires the Administrator role or above. Returns 422 when a target is not an
/// IPv4 address or the window is out of range, and 500 when no discovery target accepted the
/// query.
#[utoipa::path(
    post, path = "/api/v1/agent-discovery/scan", tag = "agent-discovery",
    responses((status = 200, description = "Hosts that answered this round", body = [AgentCandidate]))
)]
async fn scan(
    State(state): State<AppState>,
    Json(req): Json<ScanRequest>,
) -> ApiResult<Json<Vec<AgentCandidate>>> {
    let targets = resolve_targets(&req)?;
    if req
        .window_ms
        .is_some_and(|ms| !WINDOW_RANGE_MS.contains(&ms))
    {
        return Err(ApiError::Validation(format!(
            "window_ms must be between {} and {}",
            WINDOW_RANGE_MS.start(),
            WINDOW_RANGE_MS.end()
        )));
    }
    let window = Duration::from_millis(
        req.window_ms
            .unwrap_or_else(|| env_or(ENV_WINDOW_MS, DEFAULT_WINDOW_MS)),
    );
    let port = req.port.unwrap_or_else(|| env_or(ENV_PORT, DEFAULT_PORT));
    let with_mdns = req.mdns.unwrap_or_else(|| env_or(ENV_MDNS, true));
    // Runs both paths together inside the same window. Run one after the other, the window would
    // double and the operator would wait twice per scan.
    let (udp, mdns) = tokio::join!(probe_subnet(&targets, window, port), async {
        if with_mdns {
            browse_mdns(window).await
        } else {
            Vec::new()
        }
    });
    let mut found = merge(udp.map_err(ApiError::Internal)?, mdns);
    mark_registered(&state, &mut found).await?;
    state.agents.replace(found.clone());
    Ok(Json(state.agents.list()))
}

/// Returns the last scan's candidates, sorted by host name. Empty until the first scan.
#[utoipa::path(
    get, path = "/api/v1/agent-discovery/candidates", tag = "agent-discovery",
    responses((status = 200, description = "The last scan's candidates", body = [AgentCandidate]))
)]
async fn list(State(state): State<AppState>) -> Json<Vec<AgentCandidate>> {
    Json(state.agents.list())
}

/// Approval request: a person attaches which release and which organization.
#[derive(Debug, Deserialize, ToSchema)]
pub struct ApproveCandidate {
    /// The `probe-agent` release installed on this host. `probe-agent` is a package too, so it
    /// must already be in the catalog (ADR-046).
    ///
    /// The OS build is not chosen: the candidate brought its OS in the discovery answer, so the
    /// ledger picks the build for `(release, that OS)`.
    pub release_id: Uuid,
    /// Owner organization (ADR-030). May be empty right after discovery. Set once per host; the
    /// other installs on that host inherit it.
    pub organization_id: Option<Uuid>,

    /// Name recorded on the ledger. Empty uses the OS host name the agent announced; the screen
    /// pre-fills that value and a person may edit it.
    ///
    /// The OS host name is not unique. Sites commonly build several machines by cloning one fully
    /// set-up disk, and then every machine announces the same name. So the name is not a value that
    /// never needs editing but one a person has to tell apart, and this is the only place to do it
    /// (the agent is a background service installed through winget or apt, with no prompt at
    /// install time).
    ///
    /// Editing it does not break the ledger: matching keys on `agent_id`, not the name.
    pub host_name: Option<String>,

    /// What this host is: `Server`, `Robot` or `Equipment`.
    pub host_kind: Option<String>,

    /// With kind `Robot`, which robot. Leave empty when not known yet: the kind can be set now and
    /// the binding added later.
    pub robot_instance_id: Option<Uuid>,
    /// With kind `Equipment`, which equipment.
    pub equipment_id: Option<Uuid>,

    /// Move a host enrolled with another server to this one. Without it such a host is
    /// refused with 409 naming its server: a person has to choose to take it.
    #[serde(default)]
    pub take_over: bool,
}

/// Approves a candidate: puts the host's agent on the ledger as a `Discovered` row.
///
/// Requires the Administrator role or above. The build is picked from the release for the OS
/// the candidate announced, and the state is set from a status query made right away
/// (`Running` or `Unreachable`). Refused with 404 when the candidate is not in the last scan,
/// 409 when it answered from more than one address (cloned identity) or its id is already on
/// the ledger, and 422 when the release has no build for the host's OS or the kind and binding
/// disagree.
#[utoipa::path(
    post, path = "/api/v1/agent-discovery/candidates/{agent_id}/approve",
    tag = "agent-discovery",
    responses((status = 201, description = "The host is now on the ledger"))
)]
async fn approve(
    State(state): State<AppState>,
    user: AuthUser,
    Path(agent_id): Path<String>,
    Json(body): Json<ApproveCandidate>,
) -> ApiResult<(StatusCode, Json<serde_json::Value>)> {
    // Entering the ledger is an Administrator-level door (ADR-047).
    require_sw_install(&user)?;

    let candidate = state
        .agents
        .get(&agent_id)
        .ok_or_else(|| ApiError::NotFound)?;

    // Cloned candidates are not approved.
    //
    // When one `agent_id` answered from several addresses, the machines were cloned from one disk.
    // Approving one would put a single row on the ledger under that id, and from the next scan the
    // others would show as `already_registered`: several machines hidden behind one line. Health
    // and operations all key on that id, so from then on nobody would know which machine is being
    // spoken to.
    //
    // Stopping here is better. The fix needs no new code: keep one machine, delete
    // `<root>/agent-id` on the others and restart them; the agent creates a new id on start
    // (`load_or_create_id`).
    if !candidate.clone_addresses.is_empty() {
        let mut addresses = vec![candidate.host_address.clone()];
        addresses.extend(candidate.clone_addresses.iter().cloned());
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::AGENT_CLONED,
            [
                ("agent", agent_id.clone()),
                ("count", addresses.len().to_string()),
                ("addresses", addresses.join(", ")),
            ],
            format!(
                "agent id {agent_id} answered from {} addresses ({}) — these hosts were cloned \
                 from one disk image and share an identity. Delete `<root>/agent-id` on all but \
                 one and restart the agent there; it issues a fresh id on the next start.",
                addresses.len(),
                addresses.join(", "),
            ),
        ));
    }

    // The OS build is not chosen by a person: the candidate already sent its OS in the discovery
    // answer (`AgentAnnouncement.os`). The person picks the release, and the ledger picks the build
    // for this host from it. Without one the approval is refused: recording something that cannot
    // be installed would hide that fact until install time.
    let artifact_id: Uuid =
        sqlx::query_scalar("SELECT id FROM sw_release_artifacts WHERE release_id = $1 AND os = $2")
            .bind(body.release_id)
            .bind(&candidate.os)
            .fetch_optional(&state.pool)
            .await?
            .ok_or_else(|| {
                ApiError::coded(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    codes::AGENT_NO_BUILD_FOR_OS,
                    [("os", candidate.os.clone())],
                    format!(
                        "release {} has no build for this host's OS ('{}')",
                        body.release_id, candidate.os
                    ),
                )
            })?;

    // The agent's announced name is the default; the person may override it. See
    // `ApproveCandidate::host_name` for why the name has to be editable.
    let host_name = body
        .host_name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(&candidate.host_name);
    check_kind(&body)?;

    // Ask right before recording: nothing unobserved is recorded as `Running`.
    let observed = observe_state(&candidate).await;

    // The row, the enrollment and its token land together. Everything that can refuse the
    // approval is checked above, before the agent is told anything: the agent hands its token
    // once, so a refusal after enrolling would leave a host enrolled here with no row holding
    // the token. The row goes in first so that a second approval of the same id waits on the
    // unique index and is refused without reaching the agent; a host held elsewhere rolls it
    // back.
    let mut tx = state.pool.begin().await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances
           (artifact_id, organization_id, host_name, host_address, host_kind, agent_id,
            robot_instance_id, equipment_id, source, state, installed_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'Discovered', $9, now())
         RETURNING id",
    )
    .bind(artifact_id)
    .bind(body.organization_id)
    .bind(host_name)
    .bind(format!(
        "{}:{}",
        candidate.host_address, candidate.control_port
    ))
    .bind(&body.host_kind)
    // A second approval of the same id is refused by the partial unique index (409). If the
    // screen's hint were the only barrier, two people clicking at once would break it.
    .bind(&candidate.agent_id)
    .bind(body.robot_instance_id)
    .bind(body.equipment_id)
    .bind(observed)
    .fetch_one(&mut *tx)
    .await?;

    let enrolled = enroll_or_refuse(&state, &candidate, body.take_over).await?;
    if let Some(outcome) = &enrolled {
        crate::enrollment::record(&mut tx, id, outcome).await?;
    }
    tx.commit().await?;

    // Approval is the first place the fingerprint is recorded. A failure does not undo the
    // approval: the network does not reverse a person's decision (the same rule as
    // `observe_state`), and the fingerprint is filled in again on the next lookup.
    match pull_host_info(&candidate).await {
        Ok(info) => {
            if let Err(e) = remember_host_info(&state.pool, &candidate.agent_id, &info).await {
                tracing::warn!(agent = %candidate.agent_id, error = %e, "could not record the host fingerprint");
            }
        }
        Err(e) => {
            tracing::warn!(agent = %candidate.agent_id, error = ?e, "the host did not describe itself at approval");
        }
    }

    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({
            "id": id,
            "host_name": host_name,
            "state": observed,
            "source": "Discovered",
        })),
    ))
}

/// Kind and binding guard each other. The CHECK constraint is the last line, but rejecting here
/// tells the approver what disagrees instead of a constraint name.
fn check_kind(body: &ApproveCandidate) -> ApiResult<()> {
    if let Some(kind) = &body.host_kind
        && !crate::entities::sw_instances::HOST_KINDS.contains(&kind.as_str())
    {
        return Err(ApiError::Validation(format!(
            "host_kind must be one of {}",
            crate::entities::sw_instances::HOST_KINDS.join(" / ")
        )));
    }
    let kind = body.host_kind.as_deref();
    if body.robot_instance_id.is_some() && kind != Some("Robot") {
        return Err(ApiError::Validation(
            "robot_instance_id requires host_kind = Robot".to_owned(),
        ));
    }
    if body.equipment_id.is_some() && kind != Some("Equipment") {
        return Err(ApiError::Validation(
            "equipment_id requires host_kind = Equipment".to_owned(),
        ));
    }
    Ok(())
}

/// Enrolls the candidate with this server once its approval has passed every check.
///
/// A host another server holds is refused with its name unless the approver chose to take it
/// over. Unreachable is `None` and does not stop approval (the network does not cancel a
/// person's decision); the next round enrolls it.
async fn enroll_or_refuse(
    state: &AppState,
    candidate: &AgentCandidate,
    take_over: bool,
) -> ApiResult<Option<crate::enrollment::Outcome>> {
    let (server_id, server_name) = crate::entities::settings::server_identity(&state.pool).await?;
    let address = format!("{}:{}", candidate.host_address, candidate.control_port);
    let target = crate::enrollment::Target {
        address: &address,
        agent_id: &candidate.agent_id,
        token: None,
    };
    let enrolled = crate::enrollment::enroll(target, &server_id, &server_name, take_over).await;
    if let Some(crate::enrollment::Outcome::HeldBy {
        server_id: holder, ..
    }) = &enrolled
        && *holder == server_id
    {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::AGENT_ENROLLED_HERE_BEFORE,
            [],
            "this host is enrolled with this server by an earlier approval whose ledger row is \
             gone. Approve with take_over to enroll it again.",
        ));
    }
    if let Some(crate::enrollment::Outcome::HeldBy { server_name, .. }) = &enrolled {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::AGENT_ENROLLED_ELSEWHERE,
            [("server", server_name.clone())],
            format!(
                "this host is enrolled with another server ('{server_name}'). Approve with \
                 take_over to move it here; that server can no longer command it."
            ),
        ));
    }
    Ok(enrolled)
}

/// Connects to the control surface to see whether the agent is alive. `Unreachable` when it
/// cannot be reached: approval is a person's decision and the network does not cancel it.
async fn observe_state(candidate: &AgentCandidate) -> &'static str {
    // The scheme comes from the environment's TLS material, the same rule as the connection in
    // `sw_operations`; otherwise turning mTLS on would break only one of them.
    let addr = format!("{}:{}", candidate.host_address, candidate.control_port);
    let Ok(endpoint) = probe_tls::grpc::endpoint_for(&addr) else {
        return "Unknown";
    };
    let Ok(channel) = probe_tls::grpc::connect(&endpoint.connect_timeout(STATUS_TIMEOUT)).await
    else {
        return "Unreachable";
    };
    let mut client = pb::agent_control_service_client::AgentControlServiceClient::new(channel);
    match client
        .get_status(pb::GetStatusRequest { envelope: None })
        .await
    {
        Ok(_) => "Running",
        Err(e) => {
            tracing::warn!(host = %candidate.host_name, error = %e, "agent did not answer GetStatus");
            "Unreachable"
        }
    }
}

/// Identity and specification of a candidate host: `HostInfo` in the shape the screen reads.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct CandidateHostInfo {
    pub os: String,
    /// Not decoration: an `x86_64` build installed on an `aarch64` host installs fine and only
    /// fails to start. Showing it before approval is the point.
    pub arch: String,
    pub os_version: String,
    pub os_name: String,
    /// The name the host calls itself. Not unique (cloned disks).
    pub host_name: String,
    pub cpu_model: String,
    pub core_count: u32,
    pub memory_total_bytes: u64,
    pub disk_total_bytes: u64,
    /// Sorted MAC addresses: the material for recognizing a host that lost its identity.
    pub mac_addresses: Vec<String>,
    /// Short hash of the values above.
    pub revision: String,
}

/// One supervisor row the ledger remembers: the left side of the comparison.
#[derive(Debug, Clone, sqlx::FromRow)]
struct KnownHost {
    id: Uuid,
    host_name: String,
    host_info: serde_json::Value,
}

/// "This candidate may be that row", with the evidence.
#[derive(Debug, Serialize, ToSchema)]
pub struct HostMatch {
    /// Ledger row id; the screen uses it directly as the rebind target.
    pub instance_id: Uuid,
    pub host_name: String,
    /// 0 to 100. The score only ranks; it does not decide. A person makes the link.
    pub score: u32,
    /// What matched to produce this score; the evidence a person reads to decide.
    pub reasons: Vec<String>,
}

/// Compares a candidate with one ledger row. Pure: reads neither the database nor the clock.
///
/// # What is trusted, and how much
///
/// A shared MAC dominates. A hardware address comes with the machine, so one match is enough
/// to say "a machine seen before". The specification (CPU, cores, memory, disk) is identical
/// across a site that bought many units of one model and tells nothing apart on its own, so it
/// only supports a MAC match and never proposes by itself.
///
/// The name is deliberately ignored. Machines made from a cloned disk all share a name, and the
/// approver may have edited it; matching moved from the name to `agent_id` for that reason.
fn score_match(candidate: &CandidateHostInfo, known: &serde_json::Value) -> (u32, Vec<String>) {
    let mut score = 0;
    let mut reasons = Vec::new();

    let known_macs: Vec<&str> = known
        .get("mac_addresses")
        .and_then(serde_json::Value::as_array)
        .map(|a| a.iter().filter_map(serde_json::Value::as_str).collect())
        .unwrap_or_default();
    let shared = candidate
        .mac_addresses
        .iter()
        .filter(|mac| known_macs.contains(&mac.as_str()))
        .count();
    if shared > 0 {
        score += 70;
        reasons.push(format!("mac:{shared}"));
    }

    let same_str = |key: &str, value: &str| -> bool {
        !value.is_empty() && known.get(key).and_then(serde_json::Value::as_str) == Some(value)
    };
    let same_u64 = |key: &str, value: u64| -> bool {
        value != 0 && known.get(key).and_then(serde_json::Value::as_u64) == Some(value)
    };

    if same_str("cpu_model", &candidate.cpu_model) {
        score += 10;
        reasons.push("cpu".to_owned());
    }
    if same_u64("core_count", u64::from(candidate.core_count)) {
        score += 5;
        reasons.push("cores".to_owned());
    }
    if same_u64("memory_total_bytes", candidate.memory_total_bytes) {
        score += 10;
        reasons.push("memory".to_owned());
    }
    if same_u64("disk_total_bytes", candidate.disk_total_bytes) {
        score += 5;
        reasons.push("disk".to_owned());
    }

    // A different OS means a different machine: rebinding refuses it as well, so it is dropped at
    // the proposal stage. A person is not shown what cannot be picked.
    if !same_str("os", &candidate.os) {
        return (0, Vec::new());
    }

    // No proposal from the specification alone. At a site with ten units of one model that score
    // would land on ten rows equally, and the list would become noise instead of an answer.
    if shared == 0 {
        return (0, Vec::new());
    }

    (score.min(100), reasons)
}

/// Compares a candidate with the ledger's supervisor rows and builds the list of proposals.
///
/// A row already registered under that identity is excluded: that is a fact rather than a
/// proposal, and the screen reports it through `already_registered`.
async fn propose_matches(
    pool: &sqlx::PgPool,
    candidate: &CandidateHostInfo,
    exclude_agent_id: &str,
) -> ApiResult<Vec<HostMatch>> {
    let known: Vec<KnownHost> = sqlx::query_as(
        "SELECT id, host_name, host_info
           FROM sw_instances
          WHERE host_info IS NOT NULL AND agent_id IS NOT NULL AND agent_id <> $1",
    )
    .bind(exclude_agent_id)
    .fetch_all(pool)
    .await?;

    let mut matches: Vec<HostMatch> = known
        .into_iter()
        .filter_map(|row| {
            let (score, reasons) = score_match(candidate, &row.host_info);
            (score > 0).then_some(HostMatch {
                instance_id: row.id,
                host_name: row.host_name,
                score,
                reasons,
            })
        })
        .collect();
    // Highest first; ties by name, because a shifting order makes the same screen look different
    // twice.
    matches.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.host_name.cmp(&b.host_name))
    });
    Ok(matches)
}

/// Records the fingerprint on the ledger: only on the supervisor row, and only for registered
/// hosts.
///
/// A candidate is not on the ledger (ADR-047), so a host not yet approved has nowhere to record
/// it. That is correct: the fingerprint remembers a machine we know, and there is no reason to
/// remember an unknown one in advance.
async fn remember_host_info(
    pool: &sqlx::PgPool,
    agent_id: &str,
    info: &CandidateHostInfo,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE sw_instances
            SET host_info = $1, host_info_revision = $2, host_info_seen_at = now(),
                updated_at = now()
          WHERE agent_id = $3",
    )
    .bind(serde_json::to_value(info).unwrap_or(serde_json::Value::Null))
    .bind(&info.revision)
    .bind(agent_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// `POST /agent-discovery/candidates/{agent_id}/host-info`: describes a candidate host.
///
/// Asks the agent for its specification (OS, architecture, CPU, memory, disk, MAC addresses),
/// records it on the ledger when the host is already registered, and returns it together with
/// the ledger rows it resembles. Requires the Administrator role or above.
///
/// # Why here rather than in the scan answer
///
/// The discovery answer is an unauthenticated broadcast that anyone can hear. Carrying hardware
/// specification and NIC lists there would broadcast reconnaissance data. This call instead
/// goes over the authenticated control surface that `observe_state` already connects to before
/// approval (ADR-041).
///
/// # Why the scan does not pull it for every host
///
/// At a 200-robot site one scan would become 200 round trips. The moment a person picks one
/// candidate is the moment to ask, and then it is one round trip.
///
/// It is `POST` because, although it looks like a read, it opens a connection to an outside
/// host; it must not be cached or prefetched.
#[utoipa::path(
    post, path = "/api/v1/agent-discovery/candidates/{agent_id}/host-info",
    tag = "agent-discovery",
    responses(
        (status = 200, description = "What kind of machine this host is", body = CandidateHostReport),
        (status = 404, description = "no such candidate"),
        (status = 409, description = "the host did not answer"),
    )
)]
async fn host_info(
    State(state): State<AppState>,
    user: AuthUser,
    Path(agent_id): Path<String>,
) -> ApiResult<Json<CandidateHostReport>> {
    // The person deciding on approval reads this, so it uses the same gate as approval.
    require_sw_install(&user)?;
    let candidate = state.agents.get(&agent_id).ok_or(ApiError::NotFound)?;
    let info = pull_host_info(&candidate).await?;

    // For a known machine, refresh what the ledger remembers: a re-approval or a new lookup is
    // the fingerprint refresh.
    remember_host_info(&state.pool, &agent_id, &info).await?;

    let matches = propose_matches(&state.pool, &info, &agent_id).await?;
    Ok(Json(CandidateHostReport { info, matches }))
}

/// The fingerprint and the ledger rows it resembles; the screen gets both in one round trip.
#[derive(Debug, Serialize, ToSchema)]
pub struct CandidateHostReport {
    pub info: CandidateHostInfo,
    /// Highest score first. Empty is normal: a machine never seen before, or no ledger host has a
    /// recorded fingerprint yet.
    pub matches: Vec<HostMatch>,
}

/// Asks the agent what kind of machine it is.
async fn pull_host_info(candidate: &AgentCandidate) -> ApiResult<CandidateHostInfo> {
    // The scheme comes from the environment's TLS material (`endpoint_for`), as for the agent
    // connection.
    let addr = format!("{}:{}", candidate.host_address, candidate.control_port);
    let endpoint = probe_tls::grpc::endpoint_for(&addr).map_err(|e| {
        ApiError::coded(
            StatusCode::CONFLICT,
            codes::AGENT_UNADDRESSABLE,
            [("address", addr.clone()), ("reason", e.to_string())],
            format!("cannot address {addr}: {e}"),
        )
    })?;
    let channel = probe_tls::grpc::connect(&endpoint.connect_timeout(STATUS_TIMEOUT))
        .await
        .map_err(|_| {
            ApiError::coded(
                StatusCode::CONFLICT,
                codes::AGENT_UNREACHABLE,
                [("address", addr.clone())],
                format!("the host at {addr} did not answer — it may have gone away since the scan"),
            )
        })?;

    let info = pb::agent_control_service_client::AgentControlServiceClient::new(channel)
        .get_host_info(pb::GetHostInfoRequest { envelope: None })
        .await
        // Do not pass `Status` through whole: its `Display` dumps transport details and buries the
        // one sentence the operator reads.
        .map_err(|e| {
            let reason = format!("{:?}: {}", e.code(), e.message());
            ApiError::coded(
                StatusCode::CONFLICT,
                codes::AGENT_DESCRIBE_REFUSED,
                [("reason", reason.clone())],
                format!("the host refused to describe itself ({reason})"),
            )
        })?
        .into_inner();

    Ok(CandidateHostInfo {
        os: info.os,
        arch: info.arch,
        os_version: info.os_version,
        os_name: info.os_name,
        host_name: info.host_name,
        cpu_model: info.cpu_model,
        core_count: info.core_count,
        memory_total_bytes: info.memory_total_bytes,
        disk_total_bytes: info.disk_total_bytes,
        mac_addresses: info.mac_addresses,
        revision: info.revision,
    })
}

/// Rebind request: "this candidate is that ledger row".
#[derive(Debug, Deserialize, ToSchema)]
pub struct RebindCandidate {
    /// The supervisor row to take the new identity. It must be a row that carries an `agent_id`.
    pub instance_id: Uuid,
}

/// `POST /agent-discovery/candidates/{agent_id}/rebind`: reattaches a host whose identity
/// changed to its old ledger row.
///
/// Requires the Administrator role or above. Refused with 409 when the candidate is cloned, when
/// its id is already on the ledger, when the row is not a host agent, or when the row's build OS
/// differs from the host's.
///
/// # Why it is needed
///
/// `agent_id` is the `<root>/agent-id` file, so it is lost when the disk is replaced or the file
/// is lost, and the agent creates a new id on the next start. The ledger then does not know the
/// same machine, and the old row suffers all of the following:
///
/// - Unreachable for good: health and operations all look rows up by `agent_id`.
/// - Its installs point at the old row through `agent_instance_id`, so their operations die too.
/// - A fresh approval does not move those installs; it is only a new row.
/// - The old row cannot be deleted either: the foreign key is `RESTRICT`.
///
/// So the answer is not a perfect identifier but letting a person reconnect the two when they
/// diverge.
///
/// # What moves
///
/// The `agent_id` and the observed address. Organization, kind and bindings stay: they are
/// properties of the host, and what changed is only the file that held the identity. The
/// installs point at this row through `agent_instance_id`, so they come back without being
/// touched.
#[utoipa::path(
    post, path = "/api/v1/agent-discovery/candidates/{agent_id}/rebind",
    tag = "agent-discovery",
    request_body = RebindCandidate,
    responses(
        (status = 200, description = "The ledger row now answers to this identity"),
        (status = 404, description = "no such candidate, or no such instance"),
        (status = 409, description = "cloned or already registered, not a host agent row, or a different OS"),
    )
)]
async fn rebind(
    State(state): State<AppState>,
    user: AuthUser,
    Path(agent_id): Path<String>,
    Json(body): Json<RebindCandidate>,
) -> ApiResult<Json<serde_json::Value>> {
    // This changes a ledger identity: the same gate as approval (ADR-047).
    require_sw_install(&user)?;

    let candidate = state.agents.get(&agent_id).ok_or(ApiError::NotFound)?;

    // A cloned candidate is not bound: nobody would know which machine it was bound to.
    if !candidate.clone_addresses.is_empty() {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::AGENT_CLONED_IDENTITY,
            [("agent", agent_id.clone())],
            format!(
                "agent id {agent_id} answered from more than one address — resolve the cloned \
                 identities before binding it to a ledger row"
            ),
        ));
    }

    // An identity already on the ledger is not bound again. One id on two rows would leave the
    // health frames to pick a row arbitrarily.
    let taken: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM sw_instances WHERE agent_id = $1 LIMIT 1")
            .bind(&candidate.agent_id)
            .fetch_optional(&state.pool)
            .await?;
    if let Some(existing) = taken {
        return Err(if existing == body.instance_id {
            ApiError::coded(
                StatusCode::CONFLICT,
                codes::AGENT_ALREADY_THIS_ROW,
                [],
                "this row already answers to that identity — nothing to rebind",
            )
        } else {
            ApiError::coded(
                StatusCode::CONFLICT,
                codes::AGENT_IDENTITY_TAKEN,
                [("agent", agent_id.clone())],
                format!("agent id {agent_id} is already bound to instance {existing}"),
            )
        });
    }

    // The target must be a supervisor row. An inheriting install has no `agent_id` to bind, and
    // pretending it could would quietly do nothing.
    let target: Option<(Option<String>, String, String)> = sqlx::query_as(
        "SELECT si.agent_id, si.host_name, a.os
           FROM sw_instances si
           JOIN sw_release_artifacts a ON a.id = si.artifact_id
          WHERE si.id = $1",
    )
    .bind(body.instance_id)
    .fetch_optional(&state.pool)
    .await?;
    let (row_agent_id, host_name, row_os) = target.ok_or(ApiError::NotFound)?;
    if row_agent_id.is_none() {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::AGENT_ROW_NOT_HOST_AGENT,
            [],
            "that row is not a host agent — only the supervisor row carries an identity to rebind",
        ));
    }

    // A different OS means a different machine: a host that only lost its identity file keeps its
    // OS. Without this check an operator could revive the wrong row, and the ledger would live on
    // with the installed build and the actual host out of step.
    if row_os != candidate.os {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::AGENT_OTHER_OS,
            [("row_os", row_os.clone()), ("os", candidate.os.clone())],
            format!(
                "the row runs a {row_os} build but this host reports {} — that is a different \
                 machine, not a lost identity",
                candidate.os
            ),
        ));
    }

    // Ask after binding: nothing unobserved is recorded as `Running`.
    let observed = observe_state(&candidate).await;

    sqlx::query(
        "UPDATE sw_instances
            SET agent_id = $1, host_address = $2, state = $3, updated_at = now(),
                enrolled_at = NULL, solution_host = false, held_by_server = NULL
          WHERE id = $4",
    )
    .bind(&candidate.agent_id)
    .bind(format!(
        "{}:{}",
        candidate.host_address, candidate.control_port
    ))
    .bind(observed)
    .bind(body.instance_id)
    .execute(&state.pool)
    .await?;

    // Replace the fingerprint with the bound machine's. Keeping the old one would compare against
    // a memory already wrong the next time the identity is lost; a replaced disk may have changed
    // the specification too.
    match pull_host_info(&candidate).await {
        Ok(info) => {
            if let Err(e) = remember_host_info(&state.pool, &candidate.agent_id, &info).await {
                tracing::warn!(agent = %candidate.agent_id, error = %e, "could not refresh the host fingerprint after rebinding");
            }
        }
        Err(e) => {
            tracing::warn!(agent = %candidate.agent_id, error = ?e, "the host did not describe itself after rebinding");
        }
    }

    Ok(Json(serde_json::json!({
        "id": body.instance_id,
        "host_name": host_name,
        "agent_id": candidate.agent_id,
        "state": observed,
    })))
}

#[cfg(test)]
mod tests {
    use super::{
        CandidateHostInfo, SERVICE_TYPE, VIA_MDNS, VIA_UDP, fold_clones, merge, score_match, txt,
    };

    fn host(macs: &[&str], cpu: &str, memory: u64) -> CandidateHostInfo {
        CandidateHostInfo {
            os: "linux".to_owned(),
            arch: "x86_64".to_owned(),
            os_version: "6.8".to_owned(),
            os_name: "Debian".to_owned(),
            host_name: "any".to_owned(),
            cpu_model: cpu.to_owned(),
            core_count: 32,
            memory_total_bytes: memory,
            disk_total_bytes: 1_000,
            mac_addresses: macs.iter().map(|m| (*m).to_owned()).collect(),
            revision: "r1".to_owned(),
        }
    }

    fn remembered(info: &CandidateHostInfo) -> serde_json::Value {
        serde_json::to_value(info).expect("serialize")
    }

    #[test]
    fn a_shared_hardware_address_is_what_makes_a_match() {
        let candidate = host(&["aa:bb"], "Ryzen", 32);
        let same_machine = remembered(&host(&["aa:bb"], "Ryzen", 32));
        let (score, reasons) = score_match(&candidate, &same_machine);
        assert!(
            score >= 70,
            "a shared MAC alone must produce a proposal: {score}"
        );
        assert!(reasons.iter().any(|r| r.starts_with("mac:")));
    }

    /// At a site that bought ten units of one model, the specification is identical. Proposing on
    /// it would turn the list into noise, so without a shared MAC the score is 0.
    #[test]
    fn identical_specs_alone_never_propose() {
        let candidate = host(&["aa:bb"], "Ryzen", 32);
        let twin = remembered(&host(&["cc:dd"], "Ryzen", 32));
        let (score, reasons) = score_match(&candidate, &twin);
        assert_eq!(
            score, 0,
            "the specification alone cannot say it is the same machine"
        );
        assert!(reasons.is_empty());
    }

    /// Rebinding refuses a different OS anyway; what cannot be picked is not shown.
    #[test]
    fn a_different_os_is_dropped_before_it_is_offered() {
        let candidate = host(&["aa:bb"], "Ryzen", 32);
        let mut other = host(&["aa:bb"], "Ryzen", 32);
        other.os = "windows".to_owned();
        let (score, _) = score_match(&candidate, &remembered(&other));
        assert_eq!(score, 0);
    }

    /// A ledger row with no fingerprint (approved before fingerprints were recorded) must score 0.
    /// Counting an empty value as equal to an empty value would propose every row.
    #[test]
    fn a_row_with_no_remembered_fingerprint_matches_nothing() {
        let candidate = host(&["aa:bb"], "Ryzen", 32);
        let (score, _) = score_match(&candidate, &serde_json::json!({}));
        assert_eq!(score, 0);
    }
    use probe_agent_server::discovery as agent;

    /// The TXT keys and the service type are copied into this crate to avoid a runtime dependency
    /// between server crates; a silent divergence is what this test catches.
    #[test]
    fn the_mdns_contract_matches_the_agents() {
        assert_eq!(SERVICE_TYPE, agent::SERVICE_TYPE);
        assert_eq!(txt::AGENT_ID, agent::txt::AGENT_ID);
        assert_eq!(txt::HOST_NAME, agent::txt::HOST_NAME);
        assert_eq!(txt::AGENT_VERSION, agent::txt::AGENT_VERSION);
        assert_eq!(txt::OS, agent::txt::OS);
        assert_eq!(txt::PROTOCOL_VERSION, agent::txt::PROTOCOL_VERSION);
    }

    fn candidate(id: &str, via: &str) -> super::AgentCandidate {
        super::AgentCandidate {
            agent_id: id.to_owned(),
            host_name: format!("host-{id}"),
            host_address: "10.0.0.9".to_owned(),
            control_port: 47412,
            agent_version: "0.1.0".to_owned(),
            os: "linux".to_owned(),
            protocol_version: 1,
            discovered_at: chrono::Utc::now(),
            already_registered: false,
            via: vec![via.to_owned()],
            clone_addresses: Vec::new(),
            owner_server_id: None,
            owner_server_name: None,
            owned_elsewhere: false,
        }
    }

    #[test]
    fn a_host_seen_on_both_paths_is_one_candidate_with_both() {
        // The discovery path cannot be a single-valued `sw_instances.source`: one host answers on
        // both.
        let merged = merge(
            vec![candidate("a", VIA_UDP)],
            vec![candidate("a", VIA_MDNS)],
        );
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].via, vec![VIA_UDP, VIA_MDNS]);
    }

    fn at(id: &str, address: &str) -> super::AgentCandidate {
        super::AgentCandidate {
            host_address: address.to_owned(),
            ..candidate(id, VIA_UDP)
        }
    }

    #[test]
    fn one_id_answering_from_two_addresses_is_folded_and_flagged() {
        // Sites build machines by cloning disks, and `agent_id` is a file that is cloned along.
        // Without folding, the later answer silently overwrote the earlier one.
        let folded = fold_clones(vec![
            at("dup", "10.0.0.20"),
            at("dup", "10.0.0.11"),
            at("solo", "10.0.0.30"),
        ]);

        assert_eq!(folded.len(), 2, "one line per id");
        let dup = folded.iter().find(|c| c.agent_id == "dup").expect("dup");
        // The representative is the first address in ascending order; an arbitrary pick would
        // change it on every scan.
        assert_eq!(dup.host_address, "10.0.0.11");
        assert_eq!(dup.clone_addresses, vec!["10.0.0.20"]);

        let solo = folded.iter().find(|c| c.agent_id == "solo").expect("solo");
        assert!(
            solo.clone_addresses.is_empty(),
            "a normal host has an empty list; empty means \"not cloned\""
        );
    }

    #[test]
    fn the_same_address_answering_twice_is_not_a_clone() {
        // A host may answer twice within one window (retransmission). Same address, one machine;
        // counting it as a clone would show a normal site a warning on every scan.
        let folded = fold_clones(vec![at("same", "10.0.0.5"), at("same", "10.0.0.5")]);
        assert_eq!(folded.len(), 1);
        assert!(folded[0].clone_addresses.is_empty());
    }

    #[test]
    fn a_host_only_multicast_can_see_still_becomes_a_candidate() {
        // This combination is the diagnosis: seen only over mDNS means broadcast is blocked.
        let merged = merge(Vec::new(), vec![candidate("b", VIA_MDNS)]);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].via, vec![VIA_MDNS]);
    }

    #[test]
    fn merging_keeps_both_hosts_when_they_differ() {
        let merged = merge(
            vec![candidate("a", VIA_UDP)],
            vec![candidate("b", VIA_MDNS)],
        );
        assert_eq!(merged.len(), 2);
    }
}
