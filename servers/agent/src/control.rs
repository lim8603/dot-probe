//! `AgentControlService`: the surface Solution calls.
//!
//! Serves `GetStatus`, `GetHostInfo`, `Control`, `Stage`, `Install`, `Rollback` and `Exec`.
//!
//! # This file joins the two axes
//!
//! When *stop* comes down from above, *may you stop?* is asked below first. That one round
//! trip is what separates an errand runner from a delegate (ADR-048, BR-AGT-01).
//!
//! # Long-running calls return the stream first
//!
//! `Stage`, `Install` and `Rollback` do not hold the response while they work. The work
//! goes on even if the caller disconnects: it was delegated, and for an install stopping
//! halfway (half-installed software) is the worst state.

use std::time::Instant;

use probe_proto::agent as pb;
use probe_proto::agent::agent_control_service_server::AgentControlService;
use tonic::{Request, Response, Status};

use crate::autostart::{AutostartOptions, Launcher, LeftToSolution, Occasion, Readiness};
use crate::enrollment::{self, Enrollment, Owner};
use crate::exec;
use crate::identity::AgentIdentity;
use crate::install;
use crate::net::announcement_to_proto;
use crate::peers::book::PeerBook;
use crate::peers::client::PeerClient;
use crate::peers::safety::{SafetyDecision, SafetyIntent};
use crate::restart::Verdict;
use crate::stage;
use crate::store::ReleaseStore;
use crate::supervise::{Presence, RestartPolicy, SoftwareState, SuperviseError, Supervisor};
use crate::timesvc;
use crate::trust::TrustedKeys;

/// Where the transfer phase pulls bytes from, and the grounds for trusting them.
///
/// Bundled because an address without keys could only stage and never install, and keys
/// without an address have nothing to receive from. Making a half-configured state
/// unrepresentable removes the code that would handle it.
pub struct StageContext {
    /// Where releases are staged.
    pub store: ReleaseStore,
    /// Trusted signing keys (the rotation window).
    pub keys: TrustedKeys,
    /// Address of Solution's `ReleaseDeliveryService`; the same surface health reports go to.
    pub delivery_endpoint: String,
    /// Root installs are unpacked under. The host decides it: a vendor manifest can only pick
    /// a folder name under it, and an absolute path is refused (ADR-048).
    pub install_root: std::path::PathBuf,
}

/// This host's control surface.
pub struct AgentControl {
    identity: AgentIdentity,
    started: Instant,
    /// Installs change this ledger, hence shared ownership.
    supervisor: std::sync::Arc<Supervisor>,
    /// Lower-axis handles per managed program. Entries with `peer_port` 0 are not here: their
    /// absence is not a failed ask but nobody to ask. Refreshed right after an install
    /// ([`crate::peers::book`]).
    peers: std::sync::Arc<PeerBook>,
    /// Transfer phase material. Without it `Stage`, `Install` and `Rollback` refuse with a
    /// reason, which beats pretending to succeed.
    stage: Option<std::sync::Arc<StageContext>>,
    /// View of the host indicators, held to check free disk before receiving.
    host: Option<tokio::sync::watch::Receiver<crate::health::HostIndicators>>,
    /// Which server this host belongs to; shared with the discovery responder.
    enrollment: std::sync::Arc<Enrollment>,
    /// Where time settings go; refuses until the binary hands it the OS.
    time: std::sync::Arc<dyn timesvc::Backend>,
    /// Packages an install, rollback or run is working on.
    busy: Busy,
    /// Packages whose turn in the start sequence is still to come.
    upcoming: std::sync::Mutex<std::collections::BTreeSet<String>>,
    /// Packages whose turn came and that are left to Solution to start, each with the occasion.
    awaiting: std::sync::Mutex<std::collections::BTreeMap<String, Occasion>>,
    /// Those of this boot, with the ones whose turn is still to come, for this agent's next run.
    left: std::sync::Arc<LeftToSolution>,
}

/// Packages being worked on, one piece of work each.
///
/// An install replaces the version folder a run executes from, and a run may be what the
/// install is about to stop, so they never overlap on one package.
#[derive(Debug, Clone, Default)]
struct Busy(std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<String, &'static str>>>);

/// Frees its package when dropped.
struct BusyGuard {
    busy: Busy,
    package: String,
}

impl Busy {
    fn claim(&self, package: &str, work: &'static str) -> Result<BusyGuard, String> {
        let mut held = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(other) = held.get(package) {
            return Err(format!("`{package}` is busy with {other}"));
        }
        held.insert(package.to_owned(), work);
        Ok(BusyGuard {
            busy: self.clone(),
            package: package.to_owned(),
        })
    }

    /// The work going on for `package`; empty when none.
    fn work_on(&self, package: &str) -> &'static str {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(package)
            .copied()
            .unwrap_or_default()
    }

    /// Every package with work going on, as of now.
    fn all(&self) -> std::collections::BTreeMap<String, &'static str> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

impl Drop for BusyGuard {
    fn drop(&mut self) {
        self.busy
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&self.package);
    }
}

impl AgentControl {
    /// Opens the surface with this host's identity and managed ledger.
    ///
    /// Lower-axis handles are created here (lazy connections, so peers need not be up yet). An
    /// entry with a malformed address logs a warning instead of blocking startup: if one managed
    /// program's typo stopped the whole agent, the host would lose its means of repair.
    #[must_use]
    pub fn new(identity: AgentIdentity, supervisor: Supervisor) -> Self {
        let peers = PeerBook::from_registry(&supervisor.registry());
        let left = std::sync::Arc::new(LeftToSolution::load(supervisor.data_dir()));
        Self {
            identity,
            started: Instant::now(),
            supervisor: std::sync::Arc::new(supervisor),
            peers: std::sync::Arc::new(peers),
            stage: None,
            host: None,
            enrollment: std::sync::Arc::new(Enrollment::in_memory()),
            time: std::sync::Arc::new(timesvc::Unset),
            busy: Busy::default(),
            upcoming: std::sync::Mutex::default(),
            awaiting: std::sync::Mutex::default(),
            left,
        }
    }

    /// Whether `entry` waits for Solution to start it: its turn came, and its options as they are
    /// now still ask for a start on that occasion.
    fn awaits_start(&self, entry: &crate::supervise::ManagedEntry) -> bool {
        self.awaiting
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&entry.package_name)
            .is_some_and(|occasion| crate::autostart::wants(&entry.autostart, *occasion))
    }

    fn upcoming(&self) -> std::sync::MutexGuard<'_, std::collections::BTreeSet<String>> {
        self.upcoming
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Sets where time settings go ([`timesvc::Os`] in the agent binary).
    #[must_use]
    pub fn with_time_backend(mut self, time: std::sync::Arc<dyn timesvc::Backend>) -> Self {
        self.time = time;
        self
    }

    /// Refuses a command from anything but a Solution server, or one that does not carry the
    /// owner's token. A host enrolled with nobody takes commands from any Solution server.
    ///
    /// The certificate is judged first: every site service and robot holds one from the
    /// same CA, and a host waiting for approval has no token to tell them apart.
    fn refusal_for<T>(&self, request: &Request<T>) -> Option<Status> {
        if let Some(refusal) =
            probe_tls::caller::refusal(request, probe_tls::caller::Callers::Solution)
        {
            return Some(refusal);
        }
        let owner = self.enrollment.check(owner_token(request)).err()?;
        Some(Status::permission_denied(format!(
            "this host is enrolled with another server ('{}')",
            owner.server_name
        )))
    }

    /// Uses `enrollment` instead of an in-memory one, so it outlives a restart and the
    /// discovery responder answers with the same owner.
    #[must_use]
    pub fn with_enrollment(mut self, enrollment: std::sync::Arc<Enrollment>) -> Self {
        self.enrollment = enrollment;
        self
    }

    /// Attaches the transfer phase material.
    ///
    /// Optional because some integration tests look only at the lower axis and have neither a
    /// Solution address nor signing keys. Without it, only the release calls refuse and the rest
    /// of the surface stands.
    #[must_use]
    pub fn with_stage(mut self, context: StageContext) -> Self {
        self.stage = Some(std::sync::Arc::new(context));
        self
    }

    /// Attaches the host indicator view, used to judge free disk space.
    #[must_use]
    pub fn with_host_indicators(
        mut self,
        host: tokio::sync::watch::Receiver<crate::health::HostIndicators>,
    ) -> Self {
        self.host = Some(host);
        self
    }

    /// Free disk on this host right now. `None` when observation is broken: folding that into
    /// 0 would make every healthy host refuse.
    fn free_disk_bytes(&self) -> Option<u64> {
        let host = self.host.as_ref()?.borrow().clone();
        host.is_usable().then_some(host.disk_free_bytes)
    }

    /// The supervisor behind this surface. Acting through it skips the safety query that
    /// [`Self::control`] makes.
    #[must_use]
    pub fn supervisor(&self) -> &Supervisor {
        &self.supervisor
    }

    /// This host's identity.
    #[must_use]
    pub fn identity(&self) -> &AgentIdentity {
        &self.identity
    }

    /// Time since the agent started.
    #[must_use]
    pub fn uptime_secs(&self) -> u64 {
        self.started.elapsed().as_secs()
    }

    /// Lower-axis handles, as a copy.
    ///
    /// A copy because installs change the list: while a tick holds on to it, a new install may
    /// swap handles.
    #[must_use]
    pub fn peers(&self) -> Vec<PeerClient> {
        self.peers.snapshot().into_values().collect()
    }

    /// Current state of the managed programs.
    ///
    /// The `GetStatus` response and the health frame come from this same function: the two paths
    /// must say the same thing, and split apart one of them would eventually be fixed alone.
    ///
    /// A row that says stopped and names no work is taken as final by its readers: nothing runs,
    /// and this agent will not start it unless it is told to.
    pub async fn managed_snapshot(&self) -> Vec<pb::ManagedSoftware> {
        let mut rows = Vec::new();
        // Read before the ledger and again after: work that ends while the rows are read leaves
        // them half-way.
        let at_start = self.busy.all();
        for entry in self.supervisor.registry().entries() {
            let package = &entry.package_name;
            // Before the slot, which a start fills before the turn is over.
            let upcoming = self.upcoming().contains(package);
            let (tracked, starts_again) = self.supervisor.standing(package).await;
            // What this run of the agent did itself is not the last word: someone may have started
            // the program by hand, or an earlier run of the agent did. An answer on the lower axis
            // is evidence that it runs, even with `ready == false`, and one that is there in the
            // OS and does not answer hangs, which is what a forced stop is for.
            let state = if tracked == SoftwareState::Running {
                tracked
            } else {
                match self.supervisor.presence_at_a_glance(package).await {
                    Presence::Held | Presence::Unheld { answers: true, .. } => {
                        SoftwareState::Running
                    }
                    Presence::Unheld { answers: false, .. } => SoftwareState::Unresponsive,
                    Presence::Gone if tracked == SoftwareState::Unreachable => {
                        SoftwareState::Stopped
                    }
                    Presence::Gone | Presence::Unseen => tracked,
                }
            };
            let work = match at_start.get(package) {
                Some(work) => work,
                None if starts_again => "a restart",
                None if upcoming && tracked == SoftwareState::Unreachable => "a start",
                None => "",
            };
            // Started or stopped since, by whoever: no longer this agent run's to report.
            let awaits_start = work.is_empty()
                && tracked == SoftwareState::Unreachable
                && !matches!(state, SoftwareState::Running | SoftwareState::Unresponsive)
                && self.awaits_start(entry);
            if tracked != SoftwareState::Unreachable
                || matches!(state, SoftwareState::Running | SoftwareState::Unresponsive)
            {
                self.left.settle(package);
            }
            rows.push((entry.clone(), state, work, awaits_start));
        }

        rows.into_iter()
            .map(|(entry, state, work, awaits_start)| pb::ManagedSoftware {
                restart_policy: policy_to_proto(entry.restart) as i32,
                autostart: Some(autostart_to_proto(entry.autostart)),
                sw_instance_id: entry.sw_instance_id.unwrap_or_default(),
                // Staged but not yet installed. A field separate from the installed version, so a
                // reader of the ledger can tell *received but not installed yet*.
                staged_version: self
                    .stage
                    .as_ref()
                    .and_then(|ctx| ctx.store.latest_for(&entry.package_name))
                    .map(|meta| meta.version)
                    .unwrap_or_default(),
                busy_with: if work.is_empty() {
                    self.busy.work_on(&entry.package_name).to_owned()
                } else {
                    work.to_owned()
                },
                package_name: entry.package_name,
                version: entry.version,
                state: state_to_proto(state) as i32,
                awaits_start,
            })
            .collect()
    }

    /// Asks one package *may I do this now?* and folds the answer into a decision.
    ///
    /// With nobody to ask it is [`SafetyDecision::Proceed`]: declaring the lower axis
    /// unimplemented is an answer (see the `peers::safety` module docs), and so is not
    /// running.
    async fn ask(&self, package_name: &str, intent: SafetyIntent) -> SafetyDecision {
        match self.peers.get(package_name) {
            Some(peer) => self.supervisor.clearance(&peer, package_name, intent).await,
            None => SafetyDecision::Proceed,
        }
    }
}

/// Progress stream. Both phases report *how far along now*, so they share one shape.
pub type ProgressStream<T> =
    std::pin::Pin<Box<dyn futures_util::Stream<Item = Result<T, Status>> + Send>>;

fn refused(reason: String) -> Response<pb::ControlAck> {
    Response::new(pb::ControlAck {
        envelope: None,
        accepted: false,
        error_message: reason,
        ..Default::default()
    })
}

/// A refusal by the managed software itself, carrying its code and retry hint along.
fn held(
    reason: String,
    code: Option<crate::peers::safety::ReasonCode>,
    retry_after_secs: u32,
) -> Response<pb::ControlAck> {
    let (reason_code, reason_params) = code.map_or_else(Default::default, |c| {
        (c.code, c.params.into_iter().collect())
    });
    Response::new(pb::ControlAck {
        envelope: None,
        accepted: false,
        error_message: reason,
        reason_code,
        reason_params,
        retry_after_secs,
    })
}

fn accepted() -> Response<pb::ControlAck> {
    Response::new(pb::ControlAck {
        envelope: None,
        accepted: true,
        ..Default::default()
    })
}

/// Metadata key carrying the owner token the host handed its server.
pub const OWNER_TOKEN_HEADER: &str = "probe-owner-token";

/// The owner token a request carries.
fn owner_token<T>(request: &Request<T>) -> Option<&str> {
    request
        .metadata()
        .get(OWNER_TOKEN_HEADER)
        .and_then(|v| v.to_str().ok())
}

/// What the time service must show after a change for the change to count.
enum Settled {
    /// Only that its state can be read.
    Read,
    /// Synchronised to some source.
    Synced,
    /// Synchronised to one of these hosts.
    SyncedTo(Vec<String>),
}

impl Settled {
    /// What `role` must leave. A host that serves its own clock has no source to reach.
    fn after(role: &timesvc::Role) -> Self {
        match role {
            timesvc::Role::Serve { upstream } if upstream.is_empty() => Self::Read,
            timesvc::Role::Serve { upstream } => Self::SyncedTo(upstream.clone()),
            timesvc::Role::Follow { server } => Self::SyncedTo(vec![server.clone()]),
        }
    }

    /// Why `status` falls short, or `None`. `names` = the hosts with their addresses.
    fn shortfall(&self, status: &timesvc::Status, names: &[String]) -> Option<String> {
        match self {
            Self::Read => None,
            _ if !status.synced => Some(format!(
                "the time service is not synchronised (source `{}`)",
                status.source
            )),
            Self::SyncedTo(hosts) if !timesvc::is_source(&status.source, names) => Some(format!(
                "the time service follows `{}`, not {}",
                status.source,
                hosts.join(", ")
            )),
            _ => None,
        }
    }
}

/// How often the state is read while a change settles.
const SETTLE_POLL: std::time::Duration = std::time::Duration::from_secs(1);

/// Runs a time-service change off the runtime threads (the tools block), then reads the
/// service's state until it shows `want` or the backend's settling time runs out: `w32tm`
/// answers 0 even when it failed, so the state is the judge.
async fn time_task(
    time: std::sync::Arc<dyn timesvc::Backend>,
    change: impl FnOnce() -> Result<(), timesvc::TimeError> + Send + 'static,
    want: Settled,
) -> Result<pb::TimeReply, Status> {
    tokio::task::spawn_blocking(move || {
        let changed = change();
        let names = match &want {
            Settled::SyncedTo(hosts) => timesvc::source_names(hosts),
            _ => Vec::new(),
        };
        let deadline = Instant::now() + time.settle_within();
        let (status, shortfall) = loop {
            let status = time.status();
            let shortfall = match (&changed, &status) {
                (Err(e), _) | (Ok(()), Err(e)) => Some(e.to_string()),
                (Ok(()), Ok(s)) => want.shortfall(s, &names),
            };
            if shortfall.is_none() || changed.is_err() || Instant::now() >= deadline {
                break (status, shortfall);
            }
            std::thread::sleep(SETTLE_POLL);
        };
        pb::TimeReply {
            envelope: None,
            ok: shortfall.is_none(),
            reason: shortfall.unwrap_or_default(),
            status: status.ok().map(|s| pb::TimeStatus {
                synced: s.synced,
                source: s.source,
                stratum: s.stratum.unwrap_or(0),
                offset_ms: s.offset_ms,
            }),
        }
    })
    .await
    .map_err(|e| Status::internal(format!("time service task failed: {e}")))
}

/// Whether a call came from this host: loopback, or the same address at both ends (a host
/// dialling one of its own addresses leaves from that address). Unknown ends read as not.
fn same_host(remote: Option<std::net::SocketAddr>, local: Option<std::net::SocketAddr>) -> bool {
    remote.is_some_and(|r| r.ip().is_loopback() || local.is_some_and(|l| l.ip() == r.ip()))
}

/// Wall clock as UTC nanoseconds since the epoch; before the epoch reads negative, never panics.
fn unix_nanos() -> i64 {
    let nanos = match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(after) => i128::try_from(after.as_nanos()).unwrap_or(i128::MAX),
        Err(before) => -i128::try_from(before.duration().as_nanos()).unwrap_or(i128::MAX),
    };
    i64::try_from(nanos).unwrap_or(if nanos < 0 { i64::MIN } else { i64::MAX })
}

fn state_to_proto(state: SoftwareState) -> pb::SoftwareState {
    match state {
        SoftwareState::Running => pb::SoftwareState::SoftwareRunning,
        SoftwareState::Stopped => pb::SoftwareState::SoftwareStopped,
        SoftwareState::Unresponsive => pb::SoftwareState::SoftwareUnresponsive,
        SoftwareState::Unreachable => pb::SoftwareState::SoftwareUnreachable,
        SoftwareState::CrashLoop => pb::SoftwareState::SoftwareCrashLoop,
    }
}

fn policy_to_proto(policy: RestartPolicy) -> pb::RestartPolicy {
    match policy {
        RestartPolicy::Off => pb::RestartPolicy::RestartOff,
        RestartPolicy::OnFailure => pb::RestartPolicy::RestartOnFailure,
        RestartPolicy::OnFailureRollback => pb::RestartPolicy::RestartOnFailureRollback,
    }
}

/// `None` for an unstated option: the agent keeps what it holds.
fn policy_from_proto(raw: i32) -> Option<RestartPolicy> {
    match pb::RestartPolicy::try_from(raw).ok()? {
        pb::RestartPolicy::RestartOff => Some(RestartPolicy::Off),
        pb::RestartPolicy::RestartOnFailure => Some(RestartPolicy::OnFailure),
        pb::RestartPolicy::RestartOnFailureRollback => Some(RestartPolicy::OnFailureRollback),
        pb::RestartPolicy::Unspecified => None,
    }
}

fn autostart_to_proto(options: AutostartOptions) -> pb::AutostartOptions {
    pb::AutostartOptions {
        enabled: options.enabled,
        start_delay_secs: options.start_delay_secs,
        start_order: options.start_order,
        after_agent_restart: options.after_agent_restart,
        ask_first: options.ask_first,
    }
}

fn autostart_from_proto(options: &pb::AutostartOptions) -> AutostartOptions {
    AutostartOptions {
        enabled: options.enabled,
        start_delay_secs: options.start_delay_secs,
        start_order: options.start_order,
        after_agent_restart: options.after_agent_restart,
        ask_first: options.ask_first,
    }
}

/// How often the agent looks for programs that died on their own.
pub const WATCH_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);

impl AgentControl {
    /// One round of the watch: settle what died, go back a version where a
    /// crash loop follows an install and the option allows it, start again what is due.
    pub async fn watch_once(&self) {
        for death in self.supervisor.reap().await {
            self.settle(&death).await;
        }
        for failed in self.supervisor.restart_due().await {
            self.settle(&failed).await;
        }
    }

    async fn settle(&self, death: &crate::supervise::Death) {
        let package = death.package_name.as_str();
        match death.verdict {
            Verdict::RestartAfter(delay) => tracing::warn!(
                %package, code = ?death.code, delay_ms = delay.as_millis(),
                "agent: died on its own — restarting"
            ),
            Verdict::Respawn(delay) => tracing::info!(
                %package, code = ?death.code, delay_ms = delay.as_millis(),
                "agent: ended asking to be started again — restarting, not counted"
            ),
            Verdict::CrashLoop => {
                tracing::error!(%package, code = ?death.code, "agent: crash loop — no more restarts");
                self.roll_back_on_its_own(package).await;
                self.supervisor.settle_crash_loop(package).await;
            }
            Verdict::Leave if death.code == Some(0) => {
                tracing::info!(%package, "agent: ended on its own");
            }
            Verdict::Leave => tracing::warn!(
                %package, code = ?death.code,
                "agent: died on its own — left stopped, the restart option is off"
            ),
        }
    }

    async fn roll_back_on_its_own(&self, package: &str) {
        let Some(context) = self.stage.as_ref() else {
            return;
        };
        // An install that has not yet rewritten the pointer looks like none at all; only its
        // busy mark shows it. Going back under it would leave the install restoring from a
        // version the rollback already replaced, so the crash loop stays for the install to end.
        // The mark is taken before the ledger is read so the check and the rollback see one state.
        let _guard = match self.busy.claim(package, "an automatic rollback") {
            Ok(guard) => guard,
            Err(why) => {
                tracing::warn!(%package, %why, "agent: crash loop — not rolling back under other work");
                return;
            }
        };
        let Some(entry) = self.supervisor.registry().get(package).cloned() else {
            return;
        };
        if !entry.restart.rolls_back()
            || !install::may_roll_back_on_its_own(&context.install_root, package, &entry)
        {
            return;
        }
        // Nobody watches this rollback's progress; its outcome is the state and version the
        // next report carries.
        let (tx, _unwatched) = tokio::sync::mpsc::channel(8);
        match install::roll_back_to_previous(&self.supervisor, &context.install_root, package, &tx)
            .await
        {
            Ok(restored) => {
                self.peers.refresh(&restored);
                tracing::warn!(%package, version = %restored.version, "agent: crash loop after an install — rolled back on its own");
            }
            Err(e) => tracing::error!(%package, error = %e, "agent: automatic rollback failed"),
        }
    }
}

/// Runs the watch for as long as the agent lives.
pub fn spawn_watch(control: std::sync::Arc<AgentControl>) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(WATCH_INTERVAL).await;
            control.watch_once().await;
        }
    });
}

/// Runs the start sequence for this occasion in the background, so the control surface is up
/// while it waits: a person can still act on a program whose turn has not come.
///
/// A program a person or an install acts on first is left alone when its turn comes, as it is
/// no longer something this agent run has not handled.
///
/// What a boot left to Solution still waits for it when the agent restarts, whether or not the
/// program is one to start then: its turn is over, so it waits from the first.
pub fn spawn_autostart(control: std::sync::Arc<AgentControl>, occasion: Occasion) {
    let groups = crate::autostart::plan(control.supervisor.registry().entries(), occasion);
    if occasion == Occasion::HostBoot {
        control.left.change(|left| {
            *left = groups
                .iter()
                .flatten()
                .filter(|step| control.asks_first(&step.package_name))
                .map(|step| step.package_name.clone())
                .collect();
        });
    } else {
        for package in control.left.programs() {
            tracing::info!(%package, "agent: still left to Solution to start after the last boot");
            control.await_word(&package, Occasion::HostBoot);
        }
    }
    if groups.is_empty() {
        return;
    }
    tracing::info!(
        ?occasion,
        groups = groups.len(),
        "agent: starting programs on its own"
    );
    control.upcoming().extend(
        groups
            .iter()
            .flatten()
            // One left to Solution stays down as far as this agent goes.
            .filter(|step| !control.asks_first(&step.package_name))
            .map(|step| step.package_name.clone()),
    );
    tokio::spawn(async move {
        crate::autostart::run(
            control.as_ref(),
            occasion,
            groups,
            crate::autostart::READY_BOUND,
        )
        .await;
    });
}

impl Launcher for AgentControl {
    fn wanted(&self, package_name: &str, occasion: Occasion) -> bool {
        self.supervisor
            .registry()
            .get(package_name)
            .is_some_and(|entry| crate::autostart::wants(&entry.autostart, occasion))
    }

    fn asks_first(&self, package_name: &str) -> bool {
        self.supervisor
            .registry()
            .get(package_name)
            .is_some_and(|entry| entry.autostart.ask_first)
    }

    fn await_word(&self, package_name: &str, occasion: Occasion) {
        self.awaiting
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(package_name.to_owned(), occasion);
        if occasion == Occasion::HostBoot {
            self.left.change(|left| {
                left.insert(package_name.to_owned());
            });
        }
    }

    async fn already_running(&self, package_name: &str) -> Option<String> {
        if self.supervisor.tracked_state(package_name).await != SoftwareState::Unreachable {
            return Some("this agent run has already handled it".to_owned());
        }
        match self.supervisor.presence(package_name).await {
            Presence::Held => Some("this agent run has already handled it".to_owned()),
            Presence::Unheld { answers: true, .. } => {
                Some("it answers on its lower axis".to_owned())
            }
            Presence::Unheld { pid, .. } => Some(format!(
                "the OS process list shows it running as pid {}",
                pid.unwrap_or_default()
            )),
            Presence::Gone | Presence::Unseen => None,
        }
    }

    fn turn_over(&self, package_name: &str) {
        self.upcoming().remove(package_name);
        let waits = self
            .awaiting
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .contains_key(package_name);
        if !waits {
            self.left.settle(package_name);
        }
    }

    async fn start(&self, package_name: &str) -> Result<(), String> {
        self.supervisor
            .start(package_name)
            .await
            .map_err(|e| e.to_string())
    }

    async fn readiness(&self, package_name: &str) -> Readiness {
        if matches!(
            self.supervisor.tracked_state(package_name).await,
            SoftwareState::Stopped | SoftwareState::CrashLoop
        ) {
            return Readiness::Exited;
        }
        let Some(peer) = self.peers.get(package_name) else {
            return Readiness::NoLowerAxis;
        };
        match peer.alive().await {
            Some(reply) if reply.ready => Readiness::Ready,
            _ => Readiness::NotYet,
        }
    }
}

#[tonic::async_trait]
impl AgentControlService for AgentControl {
    async fn get_status(
        &self,
        _request: Request<pb::GetStatusRequest>,
    ) -> Result<Response<pb::AgentStatus>, Status> {
        let managed = self.managed_snapshot().await;

        Ok(Response::new(pb::AgentStatus {
            envelope: None,
            identity: Some(announcement_to_proto(&crate::discovery::advertise(
                &self.identity,
            ))),
            managed,
            uptime_secs: self.started.elapsed().as_secs(),
        }))
    }

    async fn enroll(
        &self,
        request: Request<pb::EnrollRequest>,
    ) -> Result<Response<pb::EnrollReply>, Status> {
        // A take-over needs no token, so the certificate alone keeps a robot or a fleet from
        // moving the host to a server of its choosing.
        if let Some(refusal) =
            probe_tls::caller::refusal(&request, probe_tls::caller::Callers::Solution)
        {
            return Err(refusal);
        }
        let same_host = same_host(request.remote_addr(), request.local_addr());
        let token = owner_token(&request).map(str::to_owned);
        let req = request.into_inner();
        if req.server_id.is_empty() {
            return Err(Status::invalid_argument("server_id is empty"));
        }
        let me = self.identity.agent_id.to_string();
        if !req.agent_id.is_empty() && !req.agent_id.eq_ignore_ascii_case(&me) {
            return Err(Status::failed_precondition(format!(
                "this is agent {me}, not {} — the address now belongs to another host",
                req.agent_id
            )));
        }
        let to = Owner {
            server_id: req.server_id,
            server_name: req.server_name,
        };
        let verdict = self
            .enrollment
            .enroll(to, req.take_over, token.as_deref())
            .map_err(|e| Status::internal(format!("cannot record the enrollment: {e}")))?;
        let (enrolled, owner, token) = match verdict {
            enrollment::Verdict::Enrolled { token } => (true, None, token),
            enrollment::Verdict::HeldBy(owner) => (false, Some(owner), None),
        };
        Ok(Response::new(pb::EnrollReply {
            envelope: None,
            enrolled,
            owner_server_id: owner
                .as_ref()
                .map(|o| o.server_id.clone())
                .unwrap_or_default(),
            owner_server_name: owner.map(|o| o.server_name).unwrap_or_default(),
            same_host,
            owner_token: token.unwrap_or_default(),
        }))
    }

    async fn leave(
        &self,
        request: Request<pb::LeaveRequest>,
    ) -> Result<Response<pb::ControlAck>, Status> {
        if let Some(refusal) =
            probe_tls::caller::refusal(&request, probe_tls::caller::Callers::Solution)
        {
            return Err(refusal);
        }
        let left = self
            .enrollment
            .leave(owner_token(&request))
            .map_err(|e| Status::internal(format!("cannot clear the enrollment: {e}")))?;
        Ok(if left {
            accepted()
        } else {
            refused("this host is not enrolled with that server".to_owned())
        })
    }

    async fn set_time_role(
        &self,
        request: Request<pb::TimeRoleRequest>,
    ) -> Result<Response<pb::TimeReply>, Status> {
        if let Some(refusal) = self.refusal_for(&request) {
            return Err(refusal);
        }
        let req = request.into_inner();
        let role = if req.serve {
            timesvc::Role::Serve {
                upstream: req.upstream,
            }
        } else if req.server.is_empty() {
            return Err(Status::invalid_argument(
                "a follower needs the server to follow",
            ));
        } else {
            timesvc::Role::Follow { server: req.server }
        };
        role.check_hosts().map_err(Status::invalid_argument)?;
        let want = Settled::after(&role);
        let time = std::sync::Arc::clone(&self.time);
        Ok(Response::new(
            time_task(
                std::sync::Arc::clone(&self.time),
                move || time.apply(&role),
                want,
            )
            .await?,
        ))
    }

    async fn resync_time(
        &self,
        request: Request<pb::ResyncTimeRequest>,
    ) -> Result<Response<pb::TimeReply>, Status> {
        if let Some(refusal) = self.refusal_for(&request) {
            return Err(refusal);
        }
        let time = std::sync::Arc::clone(&self.time);
        Ok(Response::new(
            time_task(
                std::sync::Arc::clone(&self.time),
                move || time.resync(),
                Settled::Synced,
            )
            .await?,
        ))
    }

    async fn get_time_status(
        &self,
        _request: Request<pb::GetTimeStatusRequest>,
    ) -> Result<Response<pb::TimeReply>, Status> {
        Ok(Response::new(
            time_task(std::sync::Arc::clone(&self.time), || Ok(()), Settled::Read).await?,
        ))
    }

    async fn read_clock(
        &self,
        _request: Request<pb::ReadClockRequest>,
    ) -> Result<Response<pb::ClockReading>, Status> {
        let received = unix_nanos();
        Ok(Response::new(pb::ClockReading {
            envelope: None,
            received_unix_nanos: received,
            replied_unix_nanos: unix_nanos(),
        }))
    }

    /// What machine this host is.
    ///
    /// Reading pokes the OS and blocks, so it runs on `spawn_blocking` rather than holding a
    /// runtime thread. The backend is built inside the blocking task, so it never crosses
    /// threads.
    ///
    /// Refuses when it cannot read. An empty answer would leave the caller unable to tell *this
    /// machine has no CPU* from *could not ask*, and the two lead an operator to different next
    /// steps.
    async fn get_host_info(
        &self,
        _request: Request<pb::GetHostInfoRequest>,
    ) -> Result<Response<pb::HostInfo>, Status> {
        let info = tokio::task::spawn_blocking(|| {
            use probe_system::SystemMonitorPort as _;
            let mut backend = probe_system::SysinfoBackend::new()
                .map_err(|e| format!("cannot open a system monitor: {e}"))?;
            backend
                .platform()
                .map_err(|e| format!("cannot describe this host: {e}"))
        })
        .await
        .map_err(|e| Status::internal(format!("host description task failed: {e}")))?
        .map_err(Status::internal)?;

        Ok(Response::new(crate::hostinfo::to_proto(&info)))
    }

    type StageStream = ProgressStream<pb::TransferProgress>;

    /// Transfer phase: does not stop the robot.
    ///
    /// Receiving takes long, so the stream is returned first and the bytes are received in the
    /// background. Receiving continues even if the caller disconnects: it was delegated, and the
    /// next query answers through `staged_version` (ADR-048).
    async fn stage(
        &self,
        request: Request<pb::StageCommand>,
    ) -> Result<Response<Self::StageStream>, Status> {
        if let Some(refusal) = self.refusal_for(&request) {
            return Err(refusal);
        }
        let command = request.into_inner();
        let Some(context) = self.stage.clone() else {
            return Err(Status::failed_precondition(
                "this agent has no release store or trusted key configured — set OTA_PUBLIC_KEY \
                 and PROBE_AGENT_REPORT_URL",
            ));
        };

        let (tx, rx) = tokio::sync::mpsc::channel(8);
        let agent_id = self.identity.agent_id.to_string();
        let free = self.free_disk_bytes();
        tokio::spawn(async move {
            let release_id = command.release_id.trim().to_owned();
            let result = stage::run(
                &context.store,
                &context.keys,
                context.delivery_endpoint.clone(),
                agent_id,
                command,
                free,
                &tx,
            )
            .await;
            if let Err(e) = result {
                // The failure goes out as the last frame of the stream. Ending with a `Status`
                // would lose the progress so far.
                tracing::warn!(%release_id, error = %e, "agent: staging failed");
                stage::report_failure(&tx, 0, 0, &e.to_string()).await;
            }
        });

        Ok(Response::new(Box::pin(
            tokio_stream::wrappers::ReceiverStream::new(rx),
        )))
    }

    type InstallStream = ProgressStream<pb::InstallProgress>;

    /// Install phase: from here on it spends the robot's time.
    ///
    /// Unlike the transfer, this call stops and replaces software, so safety comes first, and on
    /// failure the agent rolls back on its own (BR-AGT-02). It finishes even when cut off:
    /// stopping half-installed is the worst state.
    async fn install(
        &self,
        request: Request<pb::InstallCommand>,
    ) -> Result<Response<Self::InstallStream>, Status> {
        if let Some(refusal) = self.refusal_for(&request) {
            return Err(refusal);
        }
        let command = request.into_inner();
        let Some(context) = self.stage.clone() else {
            return Err(Status::failed_precondition(
                "this agent has no release store or trusted key configured — set OTA_PUBLIC_KEY",
            ));
        };

        // Refused here rather than inside the install: only a staged release names its
        // package, and an install that started without holding that package could overlap a
        // run or rollback of it once a concurrent Stage commits.
        let release_id = command.release_id.trim();
        let staged = match context.store.staged(release_id) {
            Ok(Some(staged)) => staged,
            Ok(None) => {
                return Err(Status::failed_precondition(
                    install::InstallError::NotStaged(release_id.to_owned()).to_string(),
                ));
            }
            Err(e) => return Err(Status::internal(e.to_string())),
        };
        let guard = self
            .busy
            .claim(&staged.package_name, "an install")
            .map_err(Status::failed_precondition)?;
        let (tx, rx) = tokio::sync::mpsc::channel(8);
        let supervisor = std::sync::Arc::clone(&self.supervisor);
        let peers = std::sync::Arc::clone(&self.peers);
        tokio::spawn(async move {
            let _guard = guard;
            let release_id = command.release_id.trim().to_owned();
            let outcome = install::run(
                &context.store,
                &context.keys,
                &supervisor,
                &context.install_root,
                &peers.snapshot(),
                &command,
                &tx,
            )
            .await;
            match outcome {
                Ok(installed) => {
                    // If the new version opens a lower axis, take a new handle too. Otherwise the
                    // next stop would go ahead without asking (BR-AGT-01 would be defeated).
                    peers.refresh(&installed.entry);
                    tracing::info!(
                        package = %installed.package_name,
                        version = %installed.version,
                        previous = installed.previous_version.as_deref().unwrap_or("(none)"),
                        "agent: installed"
                    );
                }
                Err(e) => {
                    tracing::warn!(%release_id, error = %e, "agent: install failed");
                    install::report_failure(&tx, &e).await;
                }
            }
        });

        Ok(Response::new(Box::pin(
            tokio_stream::wrappers::ReceiverStream::new(rx),
        )))
    }

    async fn control(
        &self,
        request: Request<pb::ControlCommand>,
    ) -> Result<Response<pb::ControlAck>, Status> {
        if let Some(refusal) = self.refusal_for(&request) {
            return Err(refusal);
        }
        let command = request.into_inner();
        let package = command.package_name.trim().to_owned();
        if package.is_empty() {
            return Err(Status::invalid_argument("package_name is required"));
        }
        if self.supervisor.registry().get(&package).is_none() {
            // What is not managed is not touched. This is an error, not a refusal: it means the
            // caller's ledger and this host's ledger disagree.
            return Err(Status::not_found(format!(
                "`{package}` is not in this host's managed registry"
            )));
        }

        let verb = pb::ControlVerb::try_from(command.verb).map_err(|_| {
            Status::invalid_argument(format!("unknown control verb {}", command.verb))
        })?;

        let intent = match verb {
            pb::ControlVerb::Unspecified => {
                return Err(Status::invalid_argument(
                    "verb is required — one of CONTROL_START, CONTROL_STOP, CONTROL_RESTART, CONTROL_FORCE_STOP",
                ));
            }
            // Both skip the safety query, for different reasons. A start has nothing running yet,
            // so no work to endanger and nobody to ask. A force-stop targets something
            // `Unresponsive`, so the one to ask does not answer; the gate is kept by the caller
            // instead (Solution: the developer role, and refusal while bound to an instance).
            pb::ControlVerb::ControlStart | pb::ControlVerb::ControlForceStop => None,
            pb::ControlVerb::ControlStop => Some(SafetyIntent::Stop),
            pb::ControlVerb::ControlRestart => Some(SafetyIntent::Restart),
        };

        if let Some(intent) = intent
            && let SafetyDecision::Hold {
                reason,
                retry_after_secs,
                code,
            } = self.ask(&package, intent).await
        {
            // A refusal is not an error but the answer the contract provides for, so it goes out as
            // an ack rather than a `Status`. The operator reads the reason as is.
            tracing::info!(
                %package, %intent, %reason, retry_after_secs,
                "agent: held by the managed software"
            );
            let hint = if retry_after_secs > 0 {
                format!(" (retry in {retry_after_secs}s)")
            } else {
                String::new()
            };
            return Ok(held(
                format!("{intent} refused — {reason}{hint}"),
                code,
                retry_after_secs,
            ));
        }

        // Carried out to its end even if the caller goes away: cut off, a restart would leave the
        // program stopped and reported as about to start.
        let (supervisor, name) = (std::sync::Arc::clone(&self.supervisor), package.clone());
        let left = std::sync::Arc::clone(&self.left);
        let outcome: Result<(), SuperviseError> = tokio::spawn(async move {
            // A stop is meant to last, also past a restart of this agent. A program that was
            // started is seen running then.
            if matches!(
                verb,
                pb::ControlVerb::ControlStop | pb::ControlVerb::ControlForceStop
            ) {
                left.settle(&name);
            }
            match verb {
                pb::ControlVerb::ControlStart => supervisor.start(&name).await,
                pb::ControlVerb::ControlStop => supervisor.stop(&name).await,
                pb::ControlVerb::ControlRestart => supervisor.restart(&name).await,
                pb::ControlVerb::ControlForceStop => supervisor.force_stop(&name).await,
                pb::ControlVerb::Unspecified => unreachable!("rejected above"),
            }
        })
        .await
        .map_err(|e| Status::internal(format!("the control task failed: {e}")))?;

        match outcome {
            Ok(()) => {
                tracing::info!(%package, verb = ?verb, "agent: control applied");
                Ok(accepted())
            }
            Err(e) => Ok(refused(e.to_string())),
        }
    }

    async fn configure(
        &self,
        request: Request<pb::ConfigureCommand>,
    ) -> Result<Response<pb::ControlAck>, Status> {
        if let Some(refusal) = self.refusal_for(&request) {
            return Err(refusal);
        }
        let command = request.into_inner();
        let package = command.package_name.trim().to_owned();
        if package.is_empty() {
            return Err(Status::invalid_argument("package_name is required"));
        }
        let restart = policy_from_proto(command.restart_policy);
        let id = Some(command.sw_instance_id.trim()).filter(|id| !id.is_empty());
        let autostart = command.autostart.as_ref().map(autostart_from_proto);
        if restart.is_none() && id.is_none() && autostart.is_none() {
            return Ok(accepted());
        }
        match self.supervisor.configure(&package, restart, id, autostart) {
            Ok(()) => {
                tracing::info!(%package, ?restart, sw_instance_id = ?id, ?autostart, "agent: options set");
                Ok(accepted())
            }
            Err(e) => Err(Status::not_found(e.to_string())),
        }
    }

    type RollbackStream = ProgressStream<pb::InstallProgress>;

    /// Operator-requested rollback.
    ///
    /// Not the same as the automatic rollback on a failed install: that one the agent does on
    /// its own (BR-AGT-02, [`install`]); this one is *it installed, but on site it turned out
    /// wrong*. So the safety query runs again: the running version may be doing work.
    async fn rollback(
        &self,
        request: Request<pb::RollbackCommand>,
    ) -> Result<Response<Self::RollbackStream>, Status> {
        if let Some(refusal) = self.refusal_for(&request) {
            return Err(refusal);
        }
        let command = request.into_inner();
        let package = command.package_name.trim().to_owned();
        if package.is_empty() {
            return Err(Status::invalid_argument("package_name is required"));
        }
        let Some(context) = self.stage.clone() else {
            return Err(Status::failed_precondition(
                "this agent has no release store configured",
            ));
        };
        if self.supervisor.registry().get(&package).is_none() {
            return Err(Status::not_found(format!(
                "`{package}` is not in this host's managed registry"
            )));
        }
        let guard = self
            .busy
            .claim(&package, "a rollback")
            .map_err(Status::failed_precondition)?;
        if let SafetyDecision::Hold { reason, .. } = self.ask(&package, SafetyIntent::Update).await
        {
            return Err(Status::failed_precondition(format!(
                "rollback refused — {reason}"
            )));
        }

        let (tx, rx) = tokio::sync::mpsc::channel(8);
        let supervisor = std::sync::Arc::clone(&self.supervisor);
        let peers = std::sync::Arc::clone(&self.peers);
        tokio::spawn(async move {
            let _guard = guard;
            match install::roll_back_to_previous(&supervisor, &context.install_root, &package, &tx)
                .await
            {
                Ok(entry) => {
                    peers.refresh(&entry);
                    tracing::warn!(%package, version = %entry.version, "agent: rolled back on request");
                }
                Err(e) => {
                    tracing::error!(%package, error = %e, "agent: rollback failed");
                    install::report_failure(&tx, &e).await;
                }
            }
        });

        Ok(Response::new(Box::pin(
            tokio_stream::wrappers::ReceiverStream::new(rx),
        )))
    }

    type ExecStream = ProgressStream<pb::ExecOutput>;

    /// Runs a file of an installed release (ADR-083). Every refusal comes before the stream;
    /// once the stream is open the file is running.
    async fn exec(
        &self,
        request: Request<pb::ExecCommand>,
    ) -> Result<Response<Self::ExecStream>, Status> {
        if let Some(refusal) = self.refusal_for(&request) {
            return Err(refusal);
        }
        let command = request.into_inner();
        let Some(context) = self.stage.clone() else {
            return Err(Status::failed_precondition(
                "this agent has no release store or trusted key configured — set OTA_PUBLIC_KEY",
            ));
        };
        let package = command.package_name.trim().to_owned();
        let guard = self
            .busy
            .claim(&package, "a run")
            .map_err(Status::failed_precondition)?;
        let entry = self.supervisor.registry().get(&package).cloned();
        let prepared = exec::prepare(&context.store, &context.keys, entry.as_ref(), &command)
            .await
            .map_err(|e| match e {
                exec::ExecError::Invalid(_) => Status::invalid_argument(e.to_string()),
                exec::ExecError::Unknown(_) => Status::not_found(e.to_string()),
                exec::ExecError::Io(_) => Status::internal(e.to_string()),
                exec::ExecError::Unverified { .. } | exec::ExecError::NotShipped { .. } => {
                    Status::failed_precondition(e.to_string())
                }
            })?;

        let (tx, rx) = tokio::sync::mpsc::channel(16);
        tokio::spawn(async move {
            let _guard = guard;
            tracing::info!(%package, path = %command.path, "agent: running a file of the release");
            exec::run(prepared, &tx).await;
        });

        Ok(Response::new(Box::pin(
            tokio_stream::wrappers::ReceiverStream::new(rx),
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{CurrentInstall, InstallSite};
    use crate::supervise::{ManagedEntry, Registry};

    /// An agent whose `fleet` 2.0.0 was installed just now over 1.9.0, both versions on disk.
    fn freshly_updated() -> AgentControl {
        let root = std::env::temp_dir().join(format!("probe-agent-auto-{}", uuid::Uuid::new_v4()));
        let site = InstallSite::new(&root.join("fleet"));
        for version in ["1.9.0", "2.0.0"] {
            std::fs::create_dir_all(site.version_dir(version).unwrap()).unwrap();
        }
        site.set_current(&CurrentInstall {
            version: "2.0.0".to_owned(),
            release_id: String::new(),
            installed_at: chrono::Utc::now().to_rfc3339(),
            previous_version: Some("1.9.0".to_owned()),
        })
        .unwrap();
        let version_dir = site.version_dir("2.0.0").unwrap();
        let entry = ManagedEntry {
            working_dir: Some(version_dir.clone()),
            restart: RestartPolicy::OnFailureRollback,
            ..ManagedEntry::new("fleet", "2.0.0", version_dir.join("fleet-serve"))
        };
        let registry = Registry::from_entries(vec![entry], std::path::Path::new("test")).unwrap();
        let identity = AgentIdentity::new(uuid::Uuid::new_v4(), "test-host".to_owned(), 47412);
        let key = ed25519_dalek::SigningKey::from_bytes(&[7; 32]).verifying_key();
        AgentControl::new(identity, Supervisor::new(registry, &root)).with_stage(StageContext {
            store: ReleaseStore::new(&root),
            keys: TrustedKeys::parse(&hex::encode(key)).unwrap(),
            delivery_endpoint: String::new(),
            install_root: root,
        })
    }

    fn managed_version(agent: &AgentControl) -> String {
        agent
            .supervisor
            .registry()
            .get("fleet")
            .unwrap()
            .version
            .clone()
    }

    /// The work `GetStatus` names for `fleet`.
    async fn reported_work(agent: &AgentControl) -> String {
        agent
            .get_status(Request::new(pb::GetStatusRequest::default()))
            .await
            .unwrap()
            .into_inner()
            .managed
            .into_iter()
            .find(|m| m.package_name == "fleet")
            .expect("the managed package is reported")
            .busy_with
    }

    #[tokio::test]
    async fn status_names_the_work_going_on_for_a_package() {
        let agent = freshly_updated();
        assert_eq!(reported_work(&agent).await, "");

        let install = agent.busy.claim("fleet", "an install").unwrap();
        assert_eq!(reported_work(&agent).await, "an install");

        drop(install);
        assert_eq!(reported_work(&agent).await, "");
    }

    /// Until an install rewrites the pointer, pointer and ledger both still name the old
    /// version, so only the package's busy mark tells the watch that an install is under way.
    #[tokio::test]
    async fn a_crash_loop_during_an_install_leaves_the_version_to_the_install() {
        let agent = freshly_updated();
        let install = agent.busy.claim("fleet", "an install").unwrap();
        agent.roll_back_on_its_own("fleet").await;
        assert_eq!(managed_version(&agent), "2.0.0");

        drop(install);
        agent.roll_back_on_its_own("fleet").await;
        assert_eq!(
            managed_version(&agent),
            "1.9.0",
            "with nothing else on the package the rollback goes ahead"
        );
    }

    #[test]
    fn a_call_is_from_this_host_over_loopback_or_from_the_address_it_arrived_on() {
        let at = |s: &str| Some(s.parse().unwrap());
        assert!(same_host(at("127.0.0.1:5000"), at("127.0.0.1:27410")));
        assert!(same_host(at("[::1]:5000"), at("[::1]:27410")));
        assert!(same_host(at("10.0.0.5:5000"), at("10.0.0.5:27410")));
        assert!(!same_host(at("10.0.0.7:5000"), at("10.0.0.5:27410")));
        assert!(
            !same_host(None, at("10.0.0.5:27410")),
            "unknown is not ours"
        );
    }
}
