//! `AgentReportingService` — the agent talks and **the Solution listens**.
//!
//! # A port of its own
//!
//! This is an inbound gRPC surface next to the axum HTTP API, and it stands on
//! **a different port from axum**: sharing one port would make the
//! `insecure-plaintext` boundary mean two things on that port (ADR-041).
//!
//! # What a frame updates
//!
//! - `last_seen_at` — **every row of that host.** An agent that is talking means
//!   the host is reachable now, which holds for every installation on it.
//! - `state` — **only the rows the frame names.** The rest stay `Unknown`:
//!   *"reachable, but nothing known about this installation"* is the real state.
//!
//! **`agent_id` decides which host it is** (ADR-030), not the name. Matching by
//! name would update someone else's rows when two hosts share an OS name, and
//! when the ledger and the frame carry different names it would **update nothing
//! and pass silently.**
//!
//! **Nothing absent from the ledger is created.** A package the ledger does not
//! know yields no row — discovery is not trust, and entering the ledger is an
//! approval (ADR-047 §3). It is logged instead.

use futures_util::StreamExt as _;
use probe_proto::agent as pb;
use probe_proto::agent::agent_reporting_service_server::AgentReportingService;
use sqlx::PgPool;
use tonic::{Request, Response, Status, Streaming};

use crate::fleet_pair_guard::{self, Heard};
use crate::message_codes as codes;

/// Default address of the inbound surface. Clear of axum (8080), Fleet (21061)
/// and order-sim (21081), in the same 27xxx group as the agent's control port
/// (27412).
pub const DEFAULT_REPORTING_ADDR: &str = "0.0.0.0:27420";

/// Receiving end of the health stream.
pub struct AgentReporting {
    pool: PgPool,
}

impl AgentReporting {
    /// Opens the surface over the pool that writes the ledger.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// Maps the proto state enum onto the ledger's string. **An unknown value maps
/// to `Unknown`** — an agent that knows a newer state will one day talk to a
/// Solution that does not, and recording "unknown" beats breaking the `CHECK`
/// constraint and dropping the stream.
fn state_label(state: i32) -> &'static str {
    match pb::SoftwareState::try_from(state) {
        Ok(pb::SoftwareState::SoftwareRunning) => "Running",
        Ok(pb::SoftwareState::SoftwareStopped) => "Stopped",
        Ok(pb::SoftwareState::SoftwareUnresponsive) => "Unresponsive",
        Ok(pb::SoftwareState::SoftwareUnreachable) => "Unreachable",
        Ok(pb::SoftwareState::SoftwareCrashLoop) => "CrashLoop",
        _ => "Unknown",
    }
}

/// Applies one frame to the ledger and returns the number of rows whose state
/// it set.
///
/// # Errors
///
/// A database error. **One failed frame does not end the stream** — the caller
/// logs the reason and keeps receiving.
pub async fn apply_frame(pool: &PgPool, frame: &pb::HealthReport) -> Result<u64, sqlx::Error> {
    apply(pool, frame, Heard::in_report).await
}

/// Applies what an agent answers when it is asked, shaped as its report. Unlike a report it
/// cannot be from before what this server knows already.
pub(crate) async fn apply_answer(
    pool: &PgPool,
    answer: &pb::HealthReport,
) -> Result<u64, sqlx::Error> {
    apply(pool, answer, Heard::in_answer).await
}

async fn apply(
    pool: &PgPool,
    frame: &pb::HealthReport,
    heard: fn(&pb::ManagedSoftware) -> Option<Heard>,
) -> Result<u64, sqlx::Error> {
    // (1) Contact — every row of this host.
    //
    // **The key is `agent_id`** (ADR-030). Matching by name breaks two ways: two
    // hosts with the same OS name update each other's rows, and a ledger and frame
    // that carry different names **update nothing, silently.**
    //
    // "Every row of this host" = the agent row itself + the installations that
    // point at that agent.
    sqlx::query(
        "UPDATE sw_instances si
            SET last_seen_at = now(), updated_at = now()
           FROM sw_instances ag
          WHERE ag.agent_id = $1
            AND (si.id = ag.id OR si.agent_instance_id = ag.id)",
    )
    .bind(&frame.agent_id)
    .execute(pool)
    .await?;

    // (2) State — only what the frame names. A release is found by (family name,
    // version): the frame does not know `artifact_id` (the agent speaks in its own
    // ledger's name and version; the uuid is a Solution-side concept).
    //
    // ⚠ **This join has three tiers**: an installation points at an artifact (an OS
    // build), the release carries the version, and the family (`sw_packages`)
    // carries the name. A join that skips a tier references columns that no longer
    // exist and fails on every frame, and since a failure only becomes a log line,
    // it would do so quietly.
    let mut applied = 0;
    for managed in &frame.managed {
        let mut rows: Vec<uuid::Uuid> = sqlx::query_scalar(
            "UPDATE sw_instances si
                SET state = $1, last_seen_at = now(), updated_at = now()
               FROM sw_instances ag,
                    sw_release_artifacts a
                    JOIN sw_releases r ON r.id = a.release_id
                    JOIN sw_packages p ON p.id = r.package_id
              WHERE si.artifact_id = a.id
                AND ag.agent_id = $2
                AND (si.id = ag.id OR si.agent_instance_id = ag.id)
                AND p.name = $3
                AND r.version = $4
             RETURNING si.id",
        )
        .bind(state_label(managed.state))
        .bind(&frame.agent_id)
        .bind(&managed.package_name)
        .bind(&managed.version)
        .fetch_all(pool)
        .await?;

        // The same family at another version: the agent moved it (an install, or a rollback
        // it did on its own after a crash loop). The row follows to that release's build
        // for the same OS.
        if rows.is_empty() {
            rows = sqlx::query_scalar(
                "UPDATE sw_instances si
                    SET artifact_id = na.id, state = $1, last_seen_at = now(), updated_at = now()
                   FROM sw_instances ag,
                        sw_release_artifacts ca
                        JOIN sw_releases cr ON cr.id = ca.release_id
                        JOIN sw_packages p ON p.id = cr.package_id,
                        sw_release_artifacts na
                        JOIN sw_releases nr ON nr.id = na.release_id
                  WHERE si.artifact_id = ca.id
                    AND ag.agent_id = $2
                    AND (si.id = ag.id OR si.agent_instance_id = ag.id)
                    AND p.name = $3
                    AND nr.package_id = p.id
                    AND nr.version = $4
                    AND na.os = ca.os
                 RETURNING si.id",
            )
            .bind(state_label(managed.state))
            .bind(&frame.agent_id)
            .bind(&managed.package_name)
            .bind(&managed.version)
            .fetch_all(pool)
            .await?;
        }
        if rows.is_empty() {
            rows = add_reported_install(pool, frame, managed).await?;
        }
        if let Some(heard) = heard(managed) {
            for install in &rows {
                fleet_pair_guard::note(pool, *install, heard).await?;
            }
        }

        if rows.is_empty() {
            // Not a signed catalog build for this host's OS, or another build of a family
            // the host already has a row for. Left out, but not silently: someone has a
            // release to publish or a row to look at.
            tracing::info!(
                host = %frame.host_name,
                package = %managed.package_name,
                version = %managed.version,
                "agent reports software that is not in the ledger and is no catalog build for this host"
            );
        }
        applied += rows.len() as u64;
    }

    // (3) Does the fingerprint still match — **asked without a round trip.**
    //
    // The frame carries no specs, only their hash. Equal to the ledger's value
    // means the cached `host_info` still describes the machine; different means
    // **the hardware changed** (RAM added, disk replaced, OS upgraded).
    //
    // ⚠ **It is not re-fetched here.** The match score is dominated by MAC overlap
    // (70 points), so a stale spec still points a rebinding proposal at the right
    // row — nothing urgent. And reaching out to the control surface from the health
    // path would make one tick go three ways. For now it only logs; a person
    // re-fetches with the fingerprint lookup on the screen.
    if let Some(host) = &frame.host
        && fingerprint_is_stale(pool, &frame.agent_id, &host.host_info_revision).await?
    {
        tracing::info!(
            agent_id = %frame.agent_id,
            host = %frame.host_name,
            reported = %host.host_info_revision,
            "host specs changed since we last looked — the stored fingerprint is stale"
        );
    }

    Ok(applied)
}

/// Adds the row for software an approved agent runs that the ledger lacks — an install
/// from the console, or one a person made at the site.
///
/// What the agent runs is the ledger's truth. The approval gate is for hosts (ADR-047):
/// only an agent already in the ledger adds rows, and only for a catalog build of the
/// reported family and version for the agent's own OS, so nothing unsigned gets a row. A
/// family the host already has a row for is not added twice. The row takes its host from the
/// agent row, inherits its organization, and keeps the restart option the agent runs with.
async fn add_reported_install(
    pool: &PgPool,
    frame: &pb::HealthReport,
    managed: &pb::ManagedSoftware,
) -> Result<Vec<uuid::Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO sw_instances
            (artifact_id, host_name, host_address, host_kind, robot_instance_id, equipment_id,
             agent_instance_id, source, state, installed_at, last_seen_at, restart_policy)
         SELECT a.id, ag.host_name, ag.host_address, ag.host_kind, ag.robot_instance_id,
                ag.equipment_id, ag.id, 'Discovered', $1, now(), now(), $5
           FROM sw_instances ag
           JOIN sw_release_artifacts agent_build ON agent_build.id = ag.artifact_id
           JOIN sw_packages p ON p.name = $3
           JOIN sw_releases r ON r.package_id = p.id AND r.version = $4
           JOIN sw_release_artifacts a ON a.release_id = r.id AND a.os = agent_build.os
          WHERE ag.agent_id = $2
            AND NOT EXISTS (
                SELECT 1
                  FROM sw_instances si
                  JOIN sw_release_artifacts sa ON sa.id = si.artifact_id
                  JOIN sw_releases sr ON sr.id = sa.release_id
                 WHERE si.agent_instance_id = ag.id AND sr.package_id = p.id)
         ON CONFLICT DO NOTHING
         RETURNING id",
    )
    .bind(state_label(managed.state))
    .bind(&frame.agent_id)
    .bind(&managed.package_name)
    .bind(&managed.version)
    .bind(restart_policy_label(managed.restart_policy))
    .fetch_all(pool)
    .await
}

/// The ledger value of a restart option on the wire; an unstated one is the default.
fn restart_policy_label(raw: i32) -> &'static str {
    match pb::RestartPolicy::try_from(raw) {
        Ok(pb::RestartPolicy::RestartOff) => "off",
        Ok(pb::RestartPolicy::RestartOnFailureRollback) => "on_failure_rollback",
        _ => "on_failure",
    }
}

/// Whether the fingerprint in the ledger disagrees with the machine this frame
/// describes.
///
/// **An empty revision means "unknown", not "changed"** — on either side. A frame
/// from an agent that could not describe itself (`platform()` failed) must not
/// cast doubt on a sound cache, and an empty ledger value means **a host that
/// was never asked yet**, not a stale one (the screen's fingerprint lookup
/// already says so).
///
/// # Errors
///
/// A database error.
pub async fn fingerprint_is_stale(
    pool: &PgPool,
    agent_id: &str,
    reported: &str,
) -> Result<bool, sqlx::Error> {
    if reported.is_empty() {
        return Ok(false);
    }

    // Only the supervisor row carries a fingerprint (the migration's `CHECK`), and
    // `agent_id` identifies that row uniquely.
    let stored: Option<Option<String>> =
        sqlx::query_scalar("SELECT host_info_revision FROM sw_instances WHERE agent_id = $1")
            .bind(agent_id)
            .fetch_optional(pool)
            .await?;

    Ok(matches!(stored, Some(Some(stored)) if stored != reported))
}

#[tonic::async_trait]
impl AgentReportingService for AgentReporting {
    async fn report_health(
        &self,
        request: Request<Streaming<pb::HealthReport>>,
    ) -> Result<Response<pb::HealthAck>, Status> {
        let mut stream = request.into_inner();
        let mut accepted_frames = 0u64;

        while let Some(frame) = stream.next().await {
            let frame = frame?;
            if frame.host_name.trim().is_empty() {
                return Err(Status::invalid_argument("host_name is required"));
            }

            if let Some(host) = &frame.host
                && !host.degraded_reason.is_empty()
            {
                // Unreadable indicators are not a dead host. A frame arriving at all rules
                // the latter out, so the reason is only logged as a warning.
                tracing::warn!(
                    host = %frame.host_name,
                    reason = %host.degraded_reason,
                    "agent reports degraded host indicators"
                );
            }

            match apply_frame(&self.pool, &frame).await {
                Ok(_) => {
                    accepted_frames += 1;
                    if drift_check_due(&frame) {
                        resend_drifted_options(&self.pool, &frame);
                    }
                    if frame.managed.iter().any(|m| m.awaits_start) && start_due(&frame.agent_id) {
                        let pool = self.pool.clone();
                        tokio::spawn(async move { start_awaiting(&pool, &frame).await });
                    }
                }
                // **The stream is not closed.** Closing the connection on one frame's DB
                // error would send the agent into a reconnect storm, and the whole host would
                // vanish from view meanwhile.
                Err(e) => tracing::error!(
                    host = %frame.host_name,
                    error = %e,
                    "could not apply a health frame"
                ),
            }
        }

        Ok(Response::new(pb::HealthAck {
            envelope: None,
            accepted_frames,
        }))
    }
}

/// Installs on this host where the agent reports holding another restart option, other start
/// options, or not this install's id: `(install id, the ledger's restart option)`. An option the
/// agent leaves out is drift, as a missing id is: an agent always reports them.
///
/// # Errors
///
/// Any database error.
pub async fn option_drift(
    pool: &PgPool,
    frame: &pb::HealthReport,
) -> Result<Vec<(uuid::Uuid, String)>, sqlx::Error> {
    let rows = installs_of(pool, &frame.agent_id).await?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let reported = frame.managed.iter().find(|m| m.package_name == row.name)?;
            let restart = reported.restart_policy
                != crate::entities::sw_operations::restart_policy_to_proto(&row.restart_policy)
                    as i32;
            let other_id = !reported
                .sw_instance_id
                .eq_ignore_ascii_case(&row.id.to_string());
            let autostart = reported.autostart.as_ref() != Some(&row.autostart());
            (restart || other_id || autostart).then_some((row.id, row.restart_policy))
        })
        .collect())
}

/// The installs on the host of agent `agent_id`, each with its effective start options.
async fn installs_of(pool: &PgPool, agent_id: &str) -> Result<Vec<InstallRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT si.id, p.name, si.restart_policy, fleet_knows_a_pair(si.id) AS ask_first,
                COALESCE(si.autostart_enabled, p.autostart_enabled) AS autostart_enabled,
                COALESCE(si.autostart_delay_secs, p.autostart_delay_secs) AS autostart_delay_secs,
                COALESCE(si.autostart_order, p.autostart_order) AS autostart_order,
                COALESCE(si.autostart_after_agent_restart, p.autostart_after_agent_restart)
                    AS autostart_after_agent_restart
           FROM sw_instances si
           JOIN sw_instances ag ON ag.id = COALESCE(si.agent_instance_id, si.id)
           JOIN sw_release_artifacts a ON a.id = si.artifact_id
           JOIN sw_releases r ON r.id = a.release_id
           JOIN sw_packages p ON p.id = r.package_id
          WHERE ag.agent_id = $1",
    )
    .bind(agent_id)
    .fetch_all(pool)
    .await
}

/// One install of the reporting host, with its effective start options.
#[derive(sqlx::FromRow)]
struct InstallRow {
    id: uuid::Uuid,
    name: String,
    restart_policy: String,
    autostart_enabled: bool,
    autostart_delay_secs: i32,
    autostart_order: i32,
    autostart_after_agent_restart: bool,
    /// It is or was one of a redundant pair: its agent leaves the start after a boot to
    /// this server.
    ask_first: bool,
}

impl InstallRow {
    fn autostart(&self) -> pb::AutostartOptions {
        pb::AutostartOptions {
            enabled: self.autostart_enabled,
            start_delay_secs: u32::try_from(self.autostart_delay_secs).unwrap_or(0),
            start_order: u32::try_from(self.autostart_order).unwrap_or(0),
            after_agent_restart: self.autostart_after_agent_restart,
            ask_first: self.ask_first,
        }
    }
}

/// Least time between two resends to one install: an agent too old to keep the id reports it
/// missing on every frame.
const RESEND_EVERY: std::time::Duration = std::time::Duration::from_mins(1);

/// When each install's options were last sent again.
static RESENT: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<uuid::Uuid, std::time::Instant>>,
> = std::sync::LazyLock::new(Default::default);

/// Whether install `id` is due a resend now, noting it as sent when it is.
fn resend_due(id: uuid::Uuid) -> bool {
    let now = std::time::Instant::now();
    let mut sent = RESENT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if sent
        .get(&id)
        .is_some_and(|at| now.duration_since(*at) < RESEND_EVERY)
    {
        return false;
    }
    sent.insert(id, now);
    true
}

/// The options each agent last reported, and when they were last checked
/// against the ledger.
static DRIFT_CHECKED: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<String, (u64, std::time::Instant)>>,
> = std::sync::LazyLock::new(Default::default);

/// Whether `frame`'s options are due a check against the ledger: when the agent
/// reports others than it last did, and otherwise once a minute, which finds a
/// ledger change the agent missed. A frame comes every few seconds per host, and
/// the check is a join across five tables.
fn drift_check_due(frame: &pb::HealthReport) -> bool {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for managed in &frame.managed {
        managed.package_name.hash(&mut hasher);
        managed.restart_policy.hash(&mut hasher);
        managed.sw_instance_id.hash(&mut hasher);
        format!("{:?}", managed.autostart).hash(&mut hasher);
    }
    let digest = hasher.finish();
    let now = std::time::Instant::now();
    let mut checked = DRIFT_CHECKED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if checked
        .get(&frame.agent_id)
        .is_some_and(|(seen, at)| *seen == digest && now.duration_since(*at) < RESEND_EVERY)
    {
        return false;
    }
    checked.insert(frame.agent_id.clone(), (digest, now));
    true
}

/// Sends the ledger's options again where the agent holds others — after an install, an agent
/// restart or a change it missed. Off the report stream: a slow agent must not hold the frames
/// up.
fn resend_drifted_options(pool: &PgPool, frame: &pb::HealthReport) {
    let pool = pool.clone();
    let frame = frame.clone();
    tokio::spawn(async move {
        let drift = match option_drift(&pool, &frame).await {
            Ok(drift) => drift,
            Err(e) => {
                tracing::warn!(error = %e, "install option drift not checked");
                return;
            }
        };
        for (id, policy) in drift {
            if !resend_due(id) {
                continue;
            }
            let sent = crate::entities::sw_autostart::push_install(&pool, id).await;
            tracing::info!(instance = %id, %policy, sent, "install options sent again to the host agent");
        }
    });
}

/// Least time between two tries to start what one agent left to this server. Until the other
/// fleet of the pair is stopped or heard of again, every frame asks.
const START_EVERY: std::time::Duration = std::time::Duration::from_secs(10);

/// When each agent's waiting programs were last tried.
static START_TRIED: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<String, std::time::Instant>>,
> = std::sync::LazyLock::new(Default::default);

/// Whether what agent `agent_id` left to this server is due a try now, noting it when it is.
fn start_due(agent_id: &str) -> bool {
    let now = std::time::Instant::now();
    let mut tried = START_TRIED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if tried
        .get(agent_id)
        .is_some_and(|at| now.duration_since(*at) < START_EVERY)
    {
        return false;
    }
    tried.insert(agent_id.to_owned(), now);
    true
}

/// How long after its agent's start a fleet still waits for a partner no agent answers for, or
/// one that ran last and is to go first: both hosts and this server may be coming up after one
/// power cut. Past it a start nobody asked for would come as a surprise to whoever works at that
/// partner.
const START_WAITS_FOR: std::time::Duration = std::time::Duration::from_mins(10);

/// Why each waiting program was last not started, so that a wait is logged once.
static START_HELD: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<uuid::Uuid, String>>,
> = std::sync::LazyLock::new(Default::default);

/// Starts the programs `frame`'s agent left to this server after its host booted, where the
/// ledger has them start on their own and they may run now. See ADR-081.
///
/// The wait of one whose partner runs is over, and so is that of one not to start on its own:
/// left waiting, it would start by itself hours later, when a person stops the partner or turns
/// the option on. Over too is the wait of one whose partner has the later records, which no time
/// changes. One whose partner cannot be asked waits [`START_WAITS_FOR`].
pub async fn start_awaiting(pool: &PgPool, frame: &pb::HealthReport) {
    let installs = match installs_of(pool, &frame.agent_id).await {
        Ok(installs) => installs,
        Err(e) => {
            tracing::warn!(error = %e, "programs waiting to be started not looked up");
            return;
        }
    };
    let waited = frame.agent_uptime_secs >= START_WAITS_FOR.as_secs();
    for install in installs {
        let waits = frame
            .managed
            .iter()
            .any(|m| m.awaits_start && m.package_name == install.name);
        if !waits {
            continue;
        }
        // By the ledger, not by what the agent holds: a change it has not heard of counts.
        let ended = if install.autostart_enabled {
            crate::entities::sw_operations::start_after_boot(pool, install.id, waited).await
        } else {
            Err(crate::error::ApiError::Validation(
                "it is not to start on its own".to_owned(),
            ))
        };
        let over = !install.autostart_enabled
            || matches!(&ended, Err(crate::error::ApiError::Refused(refusal))
                if refusal.code == codes::FLEET_PAIR_OTHER_RUNNING
                    || refusal.code == codes::FLEET_PAIR_OTHER_HELD_LAST
                    || refusal.code == codes::FLEET_PAIR_OTHER_UNKNOWN
                        && waited);
        if over
            && let Err(e) =
                crate::entities::sw_operations::give_up_start_after_boot(pool, install.id).await
        {
            tracing::warn!(instance = %install.id, error = %e, "its wait for a start goes on");
        }
        let mut held = START_HELD
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match ended {
            Ok(()) => {
                held.remove(&install.id);
                tracing::info!(
                    instance = %install.id, host = %frame.host_name, package = %install.name,
                    "started after its host booted"
                );
            }
            Err(e) => {
                let why = e.to_string();
                if held.get(&install.id) != Some(&why) {
                    tracing::warn!(
                        instance = %install.id, host = %frame.host_name, package = %install.name,
                        %why, "not started after its host booted"
                    );
                    held.insert(install.id, why);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_states_map_onto_the_ledger_vocabulary() {
        assert_eq!(
            state_label(pb::SoftwareState::SoftwareRunning as i32),
            "Running"
        );
        assert_eq!(
            state_label(pb::SoftwareState::SoftwareStopped as i32),
            "Stopped"
        );
        assert_eq!(
            state_label(pb::SoftwareState::SoftwareUnreachable as i32),
            "Unreachable"
        );
    }

    #[test]
    fn an_unknown_state_is_unknown_not_a_broken_stream() {
        // `sw_instances_state_check` accepts only a fixed set of states. Writing an
        // unknown value through would violate it and break the stream.
        assert_eq!(state_label(9_999), "Unknown");
        assert_eq!(
            state_label(pb::SoftwareState::Unspecified as i32),
            "Unknown"
        );
    }
}
