//! Coordinator that picks up update-ready signals and **actually installs**.
//!
//! The Fleet parks a robot somewhere safe and holds it, then signals the
//! Solution; the handler ([`crate::fleet_signal`]) records that in
//! `sw_update_signals`. This module picks the signal up and **runs `Stage` +
//! `Install` on that robot's host agent** — the same calls as the install a
//! person triggers through [`crate::entities::sw_operations`], with a different
//! safety basis. Once the install settles, it tells the Fleet how it ended.
//!
//! # Why a worker (not inline in the handler)
//!
//! The Fleet sends the signal **fire-and-forget** — it does not wait for an ack.
//! An install can move artifacts of up to 256 MiB and take minutes, so the
//! signal's ack must not wait on it. The handler therefore **only writes the
//! ledger**, and this worker picks up `pending` rows separately. The rows also
//! **survive a restart**: a process death does not forget an interrupted install
//! ([`confirm_installs`]).
//!
//! # The safety basis is "the Fleet prepared it"
//!
//! Unlike a first install (a person at the site, `HumanAtSite`), the safety here
//! was **established by the Fleet** — it sent the robot to its service point and
//! holds its task assignment. So the command carries
//! [`SafetyBasis::FleetPrepared`](probe_proto::agent::SafetyBasis), and the agent
//! reads silence from the lower axis as **not reached**, not as permission to
//! proceed. The agent already enforces that verdict (`install::admit`).
//!
//! # Deliberate boundaries
//!
//! - **Every outcome is owed to the Fleet until it answers.** The Fleet holds
//!   the robot until it hears how the update ended, so `installed`, `failed` and
//!   `cancelled` rows are sent again on every tick while `fleet_reported_at` is
//!   NULL. An unreachable Fleet costs a resend, never a robot held with nobody
//!   told. A Fleet that answers "nothing held" has heard it too: there is nothing
//!   left for it to settle.
//! - **A row leaves `installing` only once the agent is done.** The agent finishes
//!   an install whose caller is gone, and a `failed` row is one a person may
//!   cancel, which sends the robot back to work. So an install whose end this
//!   worker did not hear (a restart, a lost stream) stays `installing` while the
//!   agent it was sent to names work on the software. Once it names none, the
//!   update is installed if the agent runs the release, and failed if not. It is
//!   also failed when the agent has not answered for [`AGENT_SILENT_LIMIT`].
//! - **A failed install waits for a person.** The Fleet keeps the robot held with
//!   an alarm; a person installs again (the row goes back to `pending`) or
//!   cancels the update (`cancelled`), see [`crate::entities::sw_update_signals`].
//! - **The agent channel** is `agent_client::connect`: TLS and client
//!   certificates follow the environment's `probe_tls` client material, plaintext
//!   when none is configured.
//! - **A robot's first install** — if the robot does not run this software
//!   family yet, the signal is recorded as failed. A first install is decided by
//!   a person at the site.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use probe_proto::agent as pb;
use sqlx::PgPool;
use uuid::Uuid;

use crate::agent_client::Target;
use crate::entities::sw_operations::{self, InstallBreak};
use crate::error::ApiError;
use crate::fleet_client::{UpdateOutcome, deliver_update_outcome};
use crate::fleet_pair_guard;

/// How often `pending` signals are scanned. A robot parking for an update is a
/// rare event, so there is no reason to poll tightly — the next tick picks up
/// what the handler just wrote.
const POLL_INTERVAL: Duration = Duration::from_secs(5);

/// How long the host agent may go without answering about an install whose end
/// was not heard before the update is failed.
pub const AGENT_SILENT_LIMIT: Duration = Duration::from_mins(10);

/// How long one question to an agent may take, so that a host that takes the call
/// and never answers holds the worker only this long.
const AGENT_ASK_DEADLINE: Duration = Duration::from_secs(10);

/// The reason of an install a restart cut off, once its agent is done with it.
const INTERRUPTED: &str = "interrupted by a Solution restart mid-install";

/// The reason of an install whose agent stopped answering.
const END_UNKNOWN: &str = "no answer from the host agent, so whether the install ended is \
                           unknown — check the robot before cancelling";

/// The columns and the condition of the rows a [`Signal`] is read from when they
/// are already `installing`.
const INSTALLING: &str = "SELECT id, robot_serial, robot_instance_id, release_id, agent_id
                            FROM sw_update_signals
                           WHERE status = 'installing'";

/// What the worker remembers about installs whose end it has not heard.
///
/// Held in memory, so a restart counts an agent's silence afresh. The limit is on
/// silence this process has itself observed: counted from the ledger's
/// `attempted_at`, a long install would be failed at its first unanswered
/// question, and so would every open one after a downtime longer than the limit.
#[derive(Debug)]
pub struct InstallWatch {
    silent_limit: Duration,
    rows: HashMap<Uuid, Lost>,
}

/// One install whose end was not heard.
#[derive(Debug, Default)]
struct Lost {
    /// How the stream was lost; `None` for a row a restart left open.
    cause: Option<String>,
    /// Since when the agent has not answered; `None` while it does.
    silent_since: Option<Instant>,
}

impl InstallWatch {
    /// A watch that gives an agent up after `silent_limit` of silence.
    #[must_use]
    pub fn with_silent_limit(silent_limit: Duration) -> Self {
        Self {
            silent_limit,
            rows: HashMap::new(),
        }
    }
}

impl Default for InstallWatch {
    fn default() -> Self {
        Self::with_silent_limit(AGENT_SILENT_LIMIT)
    }
}

/// One signal to install or being installed — what, on which robot.
#[derive(sqlx::FromRow)]
struct Signal {
    id: Uuid,
    robot_serial: String,
    robot_instance_id: Uuid,
    /// The release the Fleet asked this robot to run: a `sw_releases.id` by
    /// contract. The artifact to install is picked by this value + the host OS.
    release_id: String,
    /// The host agent the install was sent to; `None` while nothing was sent.
    agent_id: Option<String>,
}

/// The signal install worker. Picks up `pending` signals and installs them for
/// as long as the process lives.
///
/// Every tick asks after the `installing` rows, then drains `pending` **until
/// none is left**, oldest first, asking again after each install. The outcomes
/// the Fleet has not answered for are resent beside that: an install takes
/// minutes, and a robot whose update ended is not to wait for another's.
pub async fn run(pool: PgPool) {
    tokio::join!(run_installs(&pool), run_reports(&pool));
}

async fn run_installs(pool: &PgPool) {
    let mut watch = InstallWatch::default();
    let mut ticker = tokio::time::interval(POLL_INTERVAL);
    loop {
        ticker.tick().await;
        // Nothing is being driven at either question, so each `installing` row is
        // one whose end was not heard: a driven row must not be judged by its
        // agent, which names no work while it is only staging.
        confirm_installs(pool, &mut watch).await;
        while install_one_pending(pool, &mut watch).await {
            confirm_installs(pool, &mut watch).await;
        }
    }
}

async fn run_reports(pool: &PgPool) {
    let mut ticker = tokio::time::interval(POLL_INTERVAL);
    loop {
        ticker.tick().await;
        report_unreported(pool).await;
    }
}

/// Claims the oldest pending signal and drives it; returns whether there was
/// one. One step of the worker's tick.
pub async fn install_one_pending(pool: &PgPool, watch: &mut InstallWatch) -> bool {
    drive_claimed(pool, claim_next(pool).await, watch).await
}

/// Claims and drives **this id's** signal if it is still pending. Unlike the
/// worker's "oldest first", it targets one signal — so a test can drive its own
/// signal without touching the pending rows of other suites sharing the ledger.
pub async fn install_signal(pool: &PgPool, id: Uuid, watch: &mut InstallWatch) -> bool {
    drive_claimed(pool, claim_by_id(pool, id).await, watch).await
}

/// Drives a claim result; returns whether there was a signal to drive.
async fn drive_claimed(
    pool: &PgPool,
    claimed: Result<Option<Signal>, sqlx::Error>,
    watch: &mut InstallWatch,
) -> bool {
    match claimed {
        Ok(Some(signal)) => {
            process(pool, signal, watch).await;
            true
        }
        Ok(None) => false,
        Err(err) => {
            tracing::error!(%err, "could not claim an update signal");
            false
        }
    }
}

/// Asks the host agents about every `installing` row and settles those whose agent
/// is done with them or has been silent too long. One step of the worker's tick.
///
/// A row that does not end as installed is not put back to `pending`: running an
/// install again without knowing how far the last one got is less safe than
/// **letting a person look and install again**. The failure is owed to the Fleet
/// like any other, so it raises the alarm that brings that person.
///
/// The questions go out together, so agents that do not answer cost one deadline.
pub async fn confirm_installs(pool: &PgPool, watch: &mut InstallWatch) {
    let open: Vec<Signal> = match sqlx::query_as(&format!("{INSTALLING} ORDER BY attempted_at"))
        .fetch_all(pool)
        .await
    {
        Ok(open) => open,
        Err(err) => {
            tracing::error!(%err, "could not read the installs in progress");
            return;
        }
    };
    let answers =
        futures_util::future::join_all(open.iter().map(|signal| ask_agent(pool, signal))).await;
    for (signal, answer) in open.iter().zip(answers) {
        judge(pool, signal, answer, watch).await;
    }
}

/// [`confirm_installs`] for **this id's** row only, if it is `installing`. Targets
/// one row the way [`install_signal`] does.
pub async fn confirm_install(pool: &PgPool, id: Uuid, watch: &mut InstallWatch) {
    let open: Option<Signal> = match sqlx::query_as(&format!("{INSTALLING} AND id = $1"))
        .bind(id)
        .fetch_optional(pool)
        .await
    {
        Ok(open) => open,
        Err(err) => {
            tracing::error!(%err, %id, "could not read an install in progress");
            return;
        }
    };
    if let Some(signal) = open {
        let answer = ask_agent(pool, &signal).await;
        judge(pool, &signal, answer, watch).await;
    }
}

/// What an agent says about the software a row installs.
enum Answer {
    /// The work it names on the software.
    Working(String),
    /// It names none and runs the release. A release started after a power loss cut its install
    /// short, never confirmed `Alive`, reads the same; its robot takes no work before it has
    /// rejoined the Fleet and completed the handover.
    Installed,
    /// It names none and does not run the release.
    Idle,
    /// No answer from the agent the install was sent to.
    Silent,
}

/// Asks the host agent this row's install was sent to what it is doing with the
/// software. Anything short of that agent's own answer is [`Answer::Silent`]. A
/// row with none was sent to nobody: no agent works on it.
async fn ask_agent(pool: &PgPool, signal: &Signal) -> Answer {
    let Some(agent_id) = &signal.agent_id else {
        return Answer::Idle;
    };
    let Ok(Some((address, package_name, version))) = asked_after(pool, signal, agent_id).await
    else {
        return Answer::Silent;
    };
    let asked = tokio::time::timeout(AGENT_ASK_DEADLINE, async {
        let mut client = crate::agent_client::connect_to(&address, None).await?;
        client
            .get_status(pb::GetStatusRequest { envelope: None })
            .await
            .ok()
    })
    .await;
    let Ok(Some(reply)) = asked else {
        return Answer::Silent;
    };
    let status = reply.into_inner();
    // The address may have passed to another host since the ledger learned it.
    if status
        .identity
        .is_none_or(|who| !who.agent_id.eq_ignore_ascii_case(agent_id))
    {
        return Answer::Silent;
    }
    let software = status
        .managed
        .into_iter()
        .find(|m| m.package_name == package_name);
    match software {
        Some(m) if !m.busy_with.is_empty() => Answer::Working(m.busy_with),
        Some(m) if m.version == version && m.state() == pb::SoftwareState::SoftwareRunning => {
            Answer::Installed
        }
        _ => Answer::Idle,
    }
}

/// The address the agent `agent_id` is reached at now, and the package and version
/// `signal`'s release is. `None` when the ledger no longer has either. The
/// release id is read as the install reads it ([`target_of`]).
async fn asked_after(
    pool: &PgPool,
    signal: &Signal,
    agent_id: &str,
) -> Result<Option<(String, String, String)>, sqlx::Error> {
    let Ok(release_id) = Uuid::parse_str(signal.release_id.trim()) else {
        return Ok(None);
    };
    sqlx::query_as(
        "SELECT ag.host_address, p.name, r.version
           FROM sw_instances ag, sw_releases r
           JOIN sw_packages p ON p.id = r.package_id
          WHERE ag.agent_id = $1 AND ag.host_address IS NOT NULL AND r.id = $2",
    )
    .bind(agent_id)
    .bind(release_id)
    .fetch_optional(pool)
    .await
}

/// Keeps a row whose end was not heard `installing` or settles it, by what its
/// agent said.
async fn judge(pool: &PgPool, signal: &Signal, answer: Answer, watch: &mut InstallWatch) {
    let limit = watch.silent_limit;
    let lost = watch.rows.entry(signal.id).or_default();
    let reason = match answer {
        Answer::Working(work) => {
            lost.silent_since = None;
            tracing::debug!(id = %signal.id, robot = %signal.robot_serial, %work, "the host agent is still at an update");
            return;
        }
        Answer::Installed => {
            tracing::info!(id = %signal.id, robot = %signal.robot_serial, "software update installed — the host agent runs the release");
            conclude(pool, signal.id, "installed", None, watch).await;
            return;
        }
        Answer::Idle => lost.cause.clone().unwrap_or_else(|| INTERRUPTED.to_owned()),
        Answer::Silent => {
            if lost.silent_since.get_or_insert_with(Instant::now).elapsed() < limit {
                return;
            }
            END_UNKNOWN.to_owned()
        }
    };
    tracing::warn!(id = %signal.id, robot = %signal.robot_serial, %reason, "software update failed");
    conclude(pool, signal.id, "failed", Some(&reason), watch).await;
}

/// Atomically claims the next `pending` signal and marks it `installing`.
///
/// `FOR UPDATE SKIP LOCKED` keeps two workers (or processes) from claiming the
/// same row. `None` = nothing to claim.
async fn claim_next(pool: &PgPool) -> Result<Option<Signal>, sqlx::Error> {
    sqlx::query_as(
        "UPDATE sw_update_signals
            SET status = 'installing', attempted_at = now(), agent_id = NULL
          WHERE id = (
              SELECT id FROM sw_update_signals
               WHERE status = 'pending'
               ORDER BY signaled_at
               LIMIT 1
               FOR UPDATE SKIP LOCKED
          )
        RETURNING id, robot_serial, robot_instance_id, release_id, agent_id",
    )
    .fetch_optional(pool)
    .await
}

/// Claims this id's signal as `installing` if it is still pending. `None` when
/// it is already in another state (a signal is driven at most once).
async fn claim_by_id(pool: &PgPool, id: Uuid) -> Result<Option<Signal>, sqlx::Error> {
    sqlx::query_as(
        "UPDATE sw_update_signals
            SET status = 'installing', attempted_at = now(), agent_id = NULL
          WHERE id = $1 AND status = 'pending'
        RETURNING id, robot_serial, robot_instance_id, release_id, agent_id",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

/// Drives one signal and, when the agent said how it ended, settles it.
async fn process(pool: &PgPool, mut signal: Signal, watch: &mut InstallWatch) {
    let id = signal.id;
    match drive(pool, &mut signal).await {
        Ok(()) => {
            tracing::info!(%id, robot = %signal.robot_serial, "software update installed");
            conclude(pool, id, "installed", None, watch).await;
        }
        Err(InstallBreak::Ended(error)) => {
            let reason = error.to_string();
            tracing::warn!(%id, robot = %signal.robot_serial, %reason, "software update failed");
            conclude(pool, id, "failed", Some(&reason), watch).await;
        }
        Err(InstallBreak::Unheard(error)) => {
            let cause = error.to_string();
            tracing::warn!(%id, robot = %signal.robot_serial, %cause, "did not hear how a software update's install ended — asking its host agent");
            watch.rows.entry(id).or_default().cause = Some(cause);
            let answer = ask_agent(pool, &signal).await;
            judge(pool, &signal, answer, watch).await;
        }
    }
}

/// Settles an `installing` row and tells the Fleet.
async fn conclude(
    pool: &PgPool,
    id: Uuid,
    status: &str,
    reason: Option<&str>,
    watch: &mut InstallWatch,
) {
    if let Err(err) = mark(pool, id, status, reason).await {
        tracing::error!(%err, %id, "an update install settled but its outcome could not be recorded");
        return;
    }
    watch.rows.remove(&id);
    // Told at once so the robot is not held a tick longer than it must be; a
    // Fleet that does not answer now hears it from the next tick.
    report_outcome(pool, id).await;
}

/// Records an `installing` row's outcome — `installed` without a reason, `failed`
/// with one — as owed to the Fleet.
async fn mark(
    pool: &PgPool,
    id: Uuid,
    status: &str,
    reason: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE sw_update_signals
            SET status = $2, failure_reason = $3, completed_at = now(),
                fleet_reported_at = NULL
          WHERE id = $1 AND status = 'installing'",
    )
    .bind(id)
    .bind(status)
    .bind(reason)
    .execute(pool)
    .await?;
    Ok(())
}

/// A settled outcome the Fleet has not answered for.
#[derive(sqlx::FromRow)]
struct Owed {
    id: Uuid,
    robot_serial: String,
    robot_instance_id: Uuid,
    release_id: String,
    status: String,
    failure_reason: Option<String>,
    completed_at: Option<DateTime<Utc>>,
    /// The fleet's hold this outcome ends.
    hold_ticket: Uuid,
}

/// The rows whose outcome is owed to the Fleet.
const OWED: &str = "FROM sw_update_signals
                    WHERE status IN ('installed', 'failed', 'cancelled')
                      AND fleet_reported_at IS NULL";

/// Sends every outcome the Fleet has not answered for, oldest first. Returns
/// how many the Fleet answered. One step of the worker's tick.
///
/// A send that fails is only logged: the row stays owed and the next tick sends
/// it again. Each row is read as its turn comes, for a send ahead of it may take
/// its whole deadline and the row be installed again meanwhile.
pub async fn report_unreported(pool: &PgPool) -> usize {
    let owed: Vec<Uuid> = match sqlx::query_scalar(&format!(
        "SELECT id {OWED} ORDER BY completed_at, signaled_at"
    ))
    .fetch_all(pool)
    .await
    {
        Ok(owed) => owed,
        Err(err) => {
            tracing::error!(%err, "could not read the update outcomes owed to the fleet");
            return 0;
        }
    };
    let mut heard = 0;
    for id in owed {
        if report_outcome(pool, id).await {
            heard += 1;
        }
    }
    heard
}

/// Sends **this id's** outcome if the Fleet has not answered for it yet; returns
/// whether the Fleet answered now. Targets one row the way [`install_signal`]
/// does, so a test can drive its own row without sending other suites' rows.
pub async fn report_outcome(pool: &PgPool, id: Uuid) -> bool {
    let owed: Option<Owed> = match sqlx::query_as(&format!(
        "SELECT id, robot_serial, robot_instance_id, release_id, status,
                failure_reason, completed_at, hold_ticket {OWED} AND id = $1"
    ))
    .bind(id)
    .fetch_optional(pool)
    .await
    {
        Ok(owed) => owed,
        Err(err) => {
            tracing::error!(%err, %id, "could not read an update outcome owed to the fleet");
            return false;
        }
    };
    match owed {
        Some(row) => deliver(pool, &row).await,
        None => false,
    }
}

/// Sends one owed outcome and, once a Fleet answered, records that it was heard.
///
/// The record is conditional on the row still being the outcome that was sent
/// (same status, same `completed_at`): a person may have installed again or
/// cancelled while the send was in flight, and that newer outcome stays owed.
async fn deliver(pool: &PgPool, row: &Owed) -> bool {
    let outcome = match row.status.as_str() {
        "installed" => UpdateOutcome::Installed,
        "failed" => UpdateOutcome::Failed(row.failure_reason.as_deref().unwrap_or_default()),
        "cancelled" => UpdateOutcome::Cancelled,
        _ => return false,
    };
    let taken = match deliver_update_outcome(
        pool,
        row.robot_instance_id,
        &row.release_id,
        row.hold_ticket,
        outcome,
    )
    .await
    {
        Ok(Some(taken)) => taken,
        Ok(None) => return false,
        Err(err) => {
            tracing::warn!(%err, id = %row.id, robot = %row.robot_serial, status = %row.status, "could not tell the fleet how a software update ended — sending again next tick");
            return false;
        }
    };
    if taken {
        tracing::info!(id = %row.id, robot = %row.robot_serial, status = %row.status, "fleet took a software update's outcome in");
    } else {
        tracing::info!(id = %row.id, robot = %row.robot_serial, status = %row.status, "fleet held nothing for a software update's outcome");
    }
    if let Err(err) = sqlx::query(
        "UPDATE sw_update_signals SET fleet_reported_at = now()
          WHERE id = $1 AND status = $2 AND completed_at IS NOT DISTINCT FROM $3
            AND fleet_reported_at IS NULL",
    )
    .bind(row.id)
    .bind(&row.status)
    .bind(row.completed_at)
    .execute(pool)
    .await
    {
        tracing::error!(%err, id = %row.id, "the fleet answered for an update outcome but it could not be recorded");
        return false;
    }
    true
}

/// A failure found before anything was asked of the agent.
fn nothing_sent(reason: String) -> InstallBreak {
    InstallBreak::Ended(ApiError::Conflict(reason))
}

/// What a signal resolves to.
struct Update {
    release_id: Uuid,
    /// The install it updates, with the host agent that serves it.
    target: Target,
}

/// Resolves a signal into its [`Update`]. `Err(reason)` = why there is none, for
/// the operator.
///
/// Resolution **reuses** the joins of [`sw_operations`] — whether a person clicks
/// or the Fleet signals, the same join links an installation to its agent. Only
/// the **starting point** differs: REST starts from an installation id, while
/// this starts from (robot + release), finds **the installation of the
/// same family that robot already runs**, and follows the same path from there.
async fn target_of(pool: &PgPool, signal: &Signal) -> Result<Update, String> {
    let release_id = Uuid::parse_str(signal.release_id.trim())
        .map_err(|_| format!("release id `{}` is not a valid release", signal.release_id))?;

    // The release's family narrows down **which installation to update**. A
    // release missing from the catalog means the signal points at nothing.
    let package_id: Option<Uuid> =
        sqlx::query_scalar("SELECT package_id FROM sw_releases WHERE id = $1")
            .bind(release_id)
            .fetch_optional(pool)
            .await
            .map_err(|e| internal("could not resolve the release", &e))?;
    let Some(package_id) = package_id else {
        return Err(format!("release {release_id} is not in the catalog"));
    };

    // The installation of that family **this robot already runs** is the target.
    // None means the robot does not run this family yet, and a first install is
    // decided by a person at the site.
    let target_instance: Option<Uuid> = sqlx::query_scalar(
        "SELECT si.id
           FROM sw_instances si
           JOIN sw_release_artifacts a ON a.id = si.artifact_id
           JOIN sw_releases r ON r.id = a.release_id
          WHERE si.robot_instance_id = $1 AND r.package_id = $2
          LIMIT 1",
    )
    .bind(signal.robot_instance_id)
    .bind(package_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| internal("could not resolve the robot's software", &e))?;
    let Some(target_instance) = target_instance else {
        return Err(format!(
            "robot {} is not running this software family yet — a first install is decided by a \
             human at the site",
            signal.robot_serial
        ));
    };

    // Installation → its host agent (address, OS). The same join as REST.
    let target = crate::agent_client::resolve(pool, target_instance)
        .await
        .map_err(|e| e.to_string())?;
    Ok(Update { release_id, target })
}

/// Drives one signal into an actual install, noting on it the agent it is sent to.
/// `Ok` = the agent said it completed.
///
/// # Errors
///
/// [`InstallBreak`]: what the operator reads, and whether the agent may still be
/// installing.
async fn drive(pool: &PgPool, signal: &mut Signal) -> Result<(), InstallBreak> {
    let Update { release_id, target } = target_of(pool, signal).await.map_err(nothing_sent)?;

    // The build to install is picked by **the host OS alone**. A missing build for
    // that OS is a fact, not a defect — an operator has to upload that build.
    let artifact_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT a.id FROM sw_release_artifacts a WHERE a.release_id = $1 AND a.os = $2",
    )
    .bind(release_id)
    .bind(&target.agent_os)
    .fetch_optional(pool)
    .await
    .map_err(|e| nothing_sent(internal("could not resolve the release artifact", &e)))?;
    let Some(artifact_id) = artifact_id else {
        return Err(nothing_sent(format!(
            "release {release_id} has no {} build — installing is decided by the host OS alone",
            target.agent_os
        )));
    };

    // The host keeps the values it has, which a fleet of a redundant pair is judged on.
    let _passage = fleet_pair_guard::start(
        pool,
        target.instance_id,
        fleet_pair_guard::Action::Restart,
        &fleet_pair_guard::Word::default(),
    )
    .await
    .map_err(InstallBreak::Ended)?;

    let Some(mut client) = crate::agent_client::connect(&target).await else {
        return Err(nothing_sent(format!(
            "the host agent at {} did not answer — nothing was installed",
            target.agent_address
        )));
    };

    // Written before anything is sent: a restart from here on asks this agent.
    sqlx::query("UPDATE sw_update_signals SET agent_id = $2 WHERE id = $1")
        .bind(signal.id)
        .bind(&target.agent_id)
        .execute(pool)
        .await
        .map_err(|e| nothing_sent(internal("could not record the host agent", &e)))?;
    signal.agent_id = Some(target.agent_id);

    // The safety basis is **the Fleet's** (it parked and holds the robot). No value is
    // overridden: the host keeps the ones its first install set.
    sw_operations::stage_and_install(&mut client, artifact_id, pb::SafetyBasis::FleetPrepared).await
}

/// Logs a DB error **in full** and hands the operator a short sentence — the
/// driver message carries column values and table internals.
fn internal(what: &str, err: &sqlx::Error) -> String {
    tracing::error!(%err, "{what}");
    format!("{what} — see the server log")
}
