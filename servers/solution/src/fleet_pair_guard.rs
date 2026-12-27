//! Keeps the two fleets of a redundant pair from driving the robots together while their
//! settings are changed. See ADR-081.
//!
//! The settings reach one host at a time, and in between the two fleets may be set so that
//! neither waits for the other: one turned off beside one still on, or each on a database of
//! its own. So every action of this server that starts a fleet of a pair passes here first
//! ([`install`], [`start`]). When what that fleet would run on may not stand beside what the
//! other one has ([`PairSettings::may_run_beside`]), the other one must be stopped, by its own
//! agent's word given now. A running one, or one nobody can speak for, is a refusal that names
//! the host to stop first.
//!
//! What the other fleet has is what an install from here last gave it ([`Sent`]). One never
//! given any may run on anything and counts as unlike. While neither was given any the pair is
//! set on its hosts, and this server judges nothing. A fleet does say what it started on
//! (`pair_settings` of its `GET /status`), but only while it runs and is reached. The record
//! is what there is to go by when it is stopped or silent, which is when the judgement
//! matters most, and always for the fleet that is about to be started. The host's agent keeps
//! the record true: it calls an install completed only when the process it started for it
//! answers.
//!
//! A fleet that left its pair is still judged against its former partner, also when one of
//! them has joined another pair since ([`fits`]).
//!
//! When no agent answers for the other fleet, a person who saw it stopped can say so
//! ([`Word`]): to start the fleet that is left of a pair with automatic failover off, and to
//! start or install one whose partner it no longer is. An agent that says it runs is believed
//! over the person.
//!
//! After a host boots its agent leaves the start of such a fleet to this server, which judges it
//! here too ([`Action::Boot`]): what the host recorded may be from before the other fleet was
//! started in its place. Nobody is there to give a word then, so a partner no agent answers for
//! is taken for what it last was.
//!
//! Not every start passes here: an agent starts a program again on its own when it dies. What
//! catches a pair set apart then is the witness, for one that keeps two databases, and the alarm
//! of a second fleet on one ledger, for one that shares it.

use std::collections::{BTreeSet, HashMap};
use std::sync::Mutex;
use std::time::Duration;

use axum::http::StatusCode;
use probe_fleet_interface::pair_settings::{ENV_HA, ENV_PAIR_ID, HaDb, HaMode, PairSettings};
use probe_proto::agent as pb;
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

use crate::agent_client::{connect_to, resolve};
use crate::entities::audit;
use crate::entities::sw_operations::InstallBreak;
use crate::error::{ApiError, ApiResult};
use crate::fleet_pair_settings::{Sent, saved};
use crate::message_codes as codes;

/// How long the other host's agent may take to say whether its fleet runs. It asks each of
/// its programs first.
const ASK_BOUND: Duration = Duration::from_secs(10);

/// The installs an action that passed here is still at.
static UNDER_WAY: Mutex<BTreeSet<Uuid>> = Mutex::new(BTreeSet::new());

fn under_way() -> std::sync::MutexGuard<'static, BTreeSet<Uuid>> {
    UNDER_WAY
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Fleets held against another action until this is dropped: a fleet and the ones it is
/// judged against, so that of two installs of one pair only one goes on. Held in memory, as
/// an install takes minutes and may not keep a database connection.
#[derive(Debug, Default)]
pub(crate) struct Claim(Vec<Uuid>);

impl Claim {
    /// Holds `installs` too. False, with nothing more held, when another action holds one of
    /// them.
    #[must_use]
    fn add(&mut self, installs: impl IntoIterator<Item = Uuid>) -> bool {
        let new: BTreeSet<Uuid> = installs
            .into_iter()
            .filter(|id| !self.0.contains(id))
            .collect();
        let mut held = under_way();
        if !held.is_disjoint(&new) {
            return false;
        }
        held.extend(&new);
        self.0.extend(new);
        true
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        let mut held = under_way();
        for id in &self.0 {
            held.remove(id);
        }
    }
}

/// The fleet an action starts.
#[derive(sqlx::FromRow)]
struct FleetRow {
    host_name: String,
    fleet_pair_sent: Option<Value>,
    pair_id: Option<Uuid>,
    ha: Option<String>,
    ha_db: Option<String>,
    lease_ttl_secs: Option<i32>,
}

impl FleetRow {
    /// The settings saved for its pair.
    fn saved(&self) -> Option<PairSettings> {
        saved(
            self.ha.as_deref(),
            self.ha_db.as_deref(),
            self.lease_ttl_secs,
        )
    }
}

/// A fleet that may drive the same robots.
#[derive(sqlx::FromRow)]
struct OtherRow {
    id: Uuid,
    host_name: String,
    fleet_pair_sent: Option<Value>,
    /// Whether the two are a pair now; otherwise they were one.
    paired: bool,
}

impl OtherRow {
    fn sent(&self) -> Option<Sent> {
        Sent::read(self.fleet_pair_sent.as_ref())
    }
}

/// The other fleet of `install`'s pair, and every one it was in a pair with. Told by the
/// partner either was last given, from both sides: one that has joined another pair since
/// names its new partner, and this one still names it.
async fn others_of(pool: &PgPool, install: Uuid) -> Result<Vec<OtherRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT o.id, o.host_name, o.fleet_pair_sent, p.id IS NOT NULL AS paired
           FROM sw_instances me
           JOIN sw_instances o ON o.id <> me.id
           LEFT JOIN fleet_pairs p ON me.id IN (p.main_install_id, p.backup_install_id)
                                  AND o.id IN (p.main_install_id, p.backup_install_id)
          WHERE me.id = $1
            AND (p.id IS NOT NULL
                 OR o.fleet_pair_sent->>'pair_id' = me.fleet_pair_sent->>'pair_id'
                 OR me.fleet_pair_sent->>'other' = o.id::text
                 OR o.fleet_pair_sent->>'other' = me.id::text)
          ORDER BY p.id IS NULL, o.id",
    )
    .bind(install)
    .fetch_all(pool)
    .await
}

/// The fleet install that putting build `artifact` on the host of agent `agent_id` replaces,
/// when it is or was one of a pair.
///
/// Found by the host and the family being installed, not by the install a person clicked:
/// any install of a host addresses it.
async fn fleet_replaced(
    pool: &PgPool,
    agent_id: &str,
    artifact: Uuid,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT si.id
           FROM sw_instances si
           JOIN sw_instances ag ON ag.id = COALESCE(si.agent_instance_id, si.id)
           JOIN sw_release_artifacts a ON a.id = si.artifact_id
           JOIN sw_releases r ON r.id = a.release_id
           LEFT JOIN fleet_pairs p ON si.id IN (p.main_install_id, p.backup_install_id)
          WHERE ag.agent_id = $1
            AND r.package_id = (SELECT nr.package_id FROM sw_release_artifacts na
                                  JOIN sw_releases nr ON nr.id = na.release_id
                                 WHERE na.id = $2)
            AND (p.id IS NOT NULL OR si.fleet_pair_sent IS NOT NULL
                 OR EXISTS (SELECT 1 FROM sw_instances o
                             WHERE o.fleet_pair_sent->>'other' = si.id::text))
          ORDER BY p.id IS NULL, si.fleet_pair_sent IS NULL, si.created_at
          LIMIT 1",
    )
    .bind(agent_id)
    .bind(artifact)
    .fetch_optional(pool)
    .await
}

/// What an install gives fleet `install`; `None` when it leaves the fleet's settings alone.
///
/// A fleet of a pair is given the pair's saved settings, the pair's id with them: one that
/// keeps a database of its own asks for its lease by it. One that left its pair is told once
/// that it is a single fleet again.
fn given(install: Uuid, fleet: &FleetRow, others: &[OtherRow]) -> Option<Sent> {
    if let Some(pair) = fleet.pair_id {
        let settings = fleet.saved()?;
        let other = others.iter().find(|o| o.paired).map(|o| o.id);
        return Some(Sent::new(settings, Some(pair), other));
    }
    let left = if let Some(own) = Sent::read(fleet.fleet_pair_sent.as_ref()) {
        if own.settings().is_some_and(|s| s.ha == HaMode::Off) {
            return None;
        }
        own
    } else {
        // Its pair's settings went to the other host only.
        others.iter().find_map(|o| {
            o.sent()
                .filter(|sent| sent.other() == Some(install))
                .map(|sent| Sent::new(sent.named(), sent.pair_id(), Some(o.id)))
        })?
    };
    let alone = PairSettings {
        ha: HaMode::Off,
        ..left.named()
    };
    Some(Sent::new(alone, left.pair_id(), left.other()))
}

/// The variables `given` is laid over a host's values as.
fn variables(given: &Sent, paired: bool) -> HashMap<String, String> {
    if paired {
        let pair = given.pair_id().map(|id| id.to_string()).unwrap_or_default();
        given
            .named()
            .variables()
            .into_iter()
            .chain([(ENV_PAIR_ID, pair)])
            .map(|(name, value)| (name.to_owned(), value))
            .collect()
    } else {
        // An empty id reads as none; a value cannot be taken off a host.
        [(ENV_HA, HaMode::Off.as_str()), (ENV_PAIR_ID, "")]
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .into()
    }
}

/// A fleet and what it runs on, or would.
#[derive(Clone, Copy)]
struct Stands {
    install: Uuid,
    sent: Option<Sent>,
}

/// Whether the two may run together, by what each was last given; not when that is not known.
///
/// Two of a pair may when whichever does not hold the lease waits for it. Two that were one
/// may on the same terms while both are on that pair's settings, and once neither has
/// anything of the other's: each is told to run alone, or has gone on to another pair, and
/// the pair they were kept a database for each. Two that shared one still do, as no install
/// changes where a fleet keeps its ledger.
fn fits(mine: Stands, other: Stands, paired: bool) -> bool {
    let (Some(a), Some(b)) = (mine.sent, other.sent) else {
        return false;
    };
    if a.possible().next().is_none() || b.possible().next().is_none() {
        return false;
    }
    let same_pair = a.pair_id() == b.pair_id();
    let one_lease = a
        .possible()
        .all(|a| b.possible().all(|b| a.may_run_beside(b)));
    if one_lease && (paired || same_pair) {
        return true;
    }
    let left_it = |sent: &Sent, other: Uuid| {
        let tied = same_pair || sent.other() == Some(other);
        !tied
            || sent
                .possible()
                .all(|s| s.ha == HaMode::Off && s.ha_db == HaDb::Replicated)
    };
    !paired && left_it(&a, other.install) && left_it(&b, mine.install)
}

/// What the other host's agent says of its fleet now.
#[derive(Debug, PartialEq, Eq)]
enum Observed {
    Stopped,
    Running,
    /// No agent answered for it, or the agent cannot see whether it runs.
    Unknown,
}

async fn observe(pool: &PgPool, install: Uuid) -> Observed {
    match row_of(pool, install).await {
        None => Observed::Unknown,
        // Nothing of it was ever put on that host through its agent.
        Some(None) => Observed::Stopped,
        Some(Some(managed)) => Observed::of(&managed),
    }
}

/// Holds fleet `install` against a start from here while its agent still says, asked now, that
/// it waits for this server to start it; `None` when it does not, or cannot be held.
pub(crate) async fn while_it_awaits_its_start(pool: &PgPool, install: Uuid) -> Option<Claim> {
    let mut claim = Claim::default();
    if !claim.add([install]) {
        return None;
    }
    let managed = row_of(pool, install).await??;
    managed.awaits_start.then_some(claim)
}

/// The row install `install`'s agent has for it now, `Some(None)` when it has none; `None` when
/// no agent answers for it.
async fn row_of(pool: &PgPool, install: Uuid) -> Option<Option<pb::ManagedSoftware>> {
    let target = resolve(pool, install).await.ok()?;
    let asked = tokio::time::timeout(ASK_BOUND, async {
        let mut client = connect_to(&target.agent_address, None).await?;
        client
            .get_status(pb::GetStatusRequest { envelope: None })
            .await
            .ok()
    })
    .await;
    let status = asked.ok()??.into_inner();
    // The address may have passed to another host since the ledger learned it.
    if status
        .identity
        .is_none_or(|who| !who.agent_id.eq_ignore_ascii_case(&target.agent_id))
    {
        return None;
    }
    Some(
        status
            .managed
            .into_iter()
            .find(|m| m.package_name == target.package_name),
    )
}

impl Observed {
    /// What an agent's row says of its program.
    fn of(managed: &pb::ManagedSoftware) -> Self {
        if !managed.busy_with.is_empty() {
            return Self::Running;
        }
        match managed.state() {
            pb::SoftwareState::SoftwareStopped | pb::SoftwareState::SoftwareCrashLoop => {
                Self::Stopped
            }
            pb::SoftwareState::SoftwareRunning | pb::SoftwareState::SoftwareUnresponsive => {
                Self::Running
            }
            pb::SoftwareState::SoftwareUnreachable | pb::SoftwareState::Unspecified => {
                Self::Unknown
            }
        }
    }
}

/// Whether an agent's row says its program runs; `None` when the agent cannot tell.
pub(crate) fn heard_running(managed: &pb::ManagedSoftware) -> Option<bool> {
    match Observed::of(managed) {
        Observed::Running => Some(true),
        Observed::Stopped => Some(false),
        Observed::Unknown => None,
    }
}

/// Notes whether fleet `install` runs, known otherwise than from its agent's report.
async fn note_running(pool: &PgPool, install: Uuid, runs: bool) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE sw_instances SET heard_running = $2 WHERE id = $1")
        .bind(install)
        .bind(runs)
        .execute(pool)
        .await?;
    Ok(())
}

/// Whether fleet `install` was stopped when it was last known.
async fn last_known_stopped(pool: &PgPool, install: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT COALESCE(NOT heard_running, false) FROM sw_instances WHERE id = $1")
        .bind(install)
        .fetch_one(pool)
        .await
}

/// The refusal of an action on the fleet on `host` beside `other`. `confirmable` = the same
/// request goes through with `other` among its `confirmed_stopped`.
fn refused(
    code: &str,
    host: &str,
    other: &OtherRow,
    confirmable: bool,
    message: String,
) -> ApiError {
    ApiError::coded(
        StatusCode::CONFLICT,
        code,
        [
            ("host", host.to_owned()),
            ("other", other.host_name.clone()),
            ("other_install", other.id.to_string()),
            ("former", (!other.paired).to_string()),
            ("confirmable", confirmable.to_string()),
        ],
        message,
    )
}

/// What an action does to its fleet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Start,
    Restart,
    Install,
    /// The start its agent left to this server after the host booted.
    Boot,
}

impl Action {
    fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Restart => "restart",
            Self::Install => "install",
            Self::Boot => "boot",
        }
    }
}

/// A person's word that fleets no agent answers for are stopped, given with the request: the
/// person has seen to it at those hosts.
#[derive(Debug, Default)]
pub(crate) struct Word {
    pub(crate) user: Uuid,
    pub(crate) ip: Option<String>,
    /// The fleets, by install, as the refusal named them.
    pub(crate) stopped: Vec<Uuid>,
}

/// An action that may start its fleet. Holds the pair against another one until dropped.
#[derive(Debug)]
pub(crate) struct Passage {
    _claim: Claim,
    install: Uuid,
    /// What the action gives the fleet, and what the ledger held of it before.
    given: Option<(Sent, Option<Value>)>,
    /// The variables laid over the ones the host has.
    pub(crate) variables: HashMap<String, String>,
}

/// Judges the install of build `artifact` on the host of agent `agent_id`. `None` when what
/// it replaces is no fleet of a pair.
///
/// # Errors
///
/// 409 when the other fleet must be stopped first, or another action on the pair is under
/// way; a database error.
pub(crate) async fn install(
    pool: &PgPool,
    agent_id: &str,
    artifact: Uuid,
    word: &Word,
) -> ApiResult<Option<Passage>> {
    match fleet_replaced(pool, agent_id, artifact).await? {
        Some(install) => pass(pool, install, Action::Install, word).await.map(Some),
        None => Ok(None),
    }
}

/// Judges the start or the restart of `install` on the settings it has.
///
/// # Errors
///
/// As [`install`].
pub(crate) async fn start(
    pool: &PgPool,
    install: Uuid,
    action: Action,
    word: &Word,
) -> ApiResult<Passage> {
    pass(pool, install, action, word).await
}

/// Whether a person's word that `other` is stopped lets `action` go on.
///
/// With automatic failover off nothing takes over from a host that is gone, so a person may
/// start the fleet that is left; no more than that, as what goes on anyway can wait. Two that
/// are no pair any more would otherwise wait for good for a host that was given up, and a
/// fleet has to be told that it runs alone.
fn takes_a_word(action: Action, other: &OtherRow, failover_is_off: bool) -> bool {
    match action {
        Action::Start => failover_is_off || !other.paired,
        Action::Install => !other.paired,
        Action::Restart | Action::Boot => false,
    }
}

async fn pass(pool: &PgPool, install: Uuid, action: Action, word: &Word) -> ApiResult<Passage> {
    let mut claim = Claim::default();
    // Software that is no fleet of a pair is held against nothing.
    let mut others = others_of(pool, install).await?;
    let fleet = loop {
        let named = others.iter().map(|o| o.id);
        let mine = (action == Action::Install || !others.is_empty()).then_some(install);
        if !claim.add(named.chain(mine)) {
            return Err(ApiError::coded(
                StatusCode::CONFLICT,
                codes::FLEET_PAIR_UNDER_WAY,
                [],
                "an install or a start of one of the pair's fleets is under way — wait until it \
                 ends",
            ));
        }
        // Read under the claim: an action that has just ended may have changed it.
        let fleet: FleetRow = sqlx::query_as(
            "SELECT si.host_name, si.fleet_pair_sent, p.id AS pair_id, p.ha, p.ha_db,
                    p.lease_ttl_secs
               FROM sw_instances si
               LEFT JOIN fleet_pairs p ON si.id IN (p.main_install_id, p.backup_install_id)
              WHERE si.id = $1",
        )
        .bind(install)
        .fetch_optional(pool)
        .await?
        .ok_or(ApiError::NotFound)?;
        others = others_of(pool, install).await?;
        // A pair saved meanwhile brings a fleet that is not held yet.
        if others.iter().all(|o| claim.0.contains(&o.id)) {
            break fleet;
        }
    };
    let given = (action == Action::Install)
        .then(|| given(install, &fleet, &others))
        .flatten();
    let had = Sent::read(fleet.fleet_pair_sent.as_ref());
    let mine = Stands {
        install,
        sent: given.or(had),
    };
    let off = |settings: Option<PairSettings>| settings.is_some_and(|s| s.ha == HaMode::Off);
    let failover_is_off = off(fleet.saved()) || off(mine.sent.and_then(|sent| sent.settings()));

    let mut on_a_word = Vec::new();
    for other in &others {
        let has = other.sent();
        if mine.sent.is_none() && has.is_none() {
            continue;
        }
        let beside = Stands {
            install: other.id,
            sent: has,
        };
        if fits(mine, beside, other.paired) {
            continue;
        }
        let confirmable = takes_a_word(action, other, failover_is_off);
        match observe(pool, other.id).await {
            Observed::Stopped => {}
            Observed::Unknown if confirmable && word.stopped.contains(&other.id) => {
                on_a_word.push(other);
            }
            Observed::Unknown
                if action == Action::Boot && last_known_stopped(pool, other.id).await? => {}
            seen => return Err(must_stop_first(&fleet.host_name, other, &seen, confirmable)),
        }
    }
    for other in on_a_word {
        take_word(pool, install, action, &fleet, other, word).await?;
        note_running(pool, other.id, false).await?;
    }
    // Before the agent is asked: its host may be cut off before it reports the start.
    if !others.is_empty() {
        note_running(pool, install, true).await?;
    }
    Ok(Passage {
        _claim: claim,
        install,
        variables: given
            .map(|sent| variables(&sent, fleet.pair_id.is_some()))
            .unwrap_or_default(),
        given: given.map(|sent| (sent, fleet.fleet_pair_sent)),
    })
}

/// The refusal of an action on the fleet on `host` while `other` is not seen stopped.
fn must_stop_first(host: &str, other: &OtherRow, seen: &Observed, confirmable: bool) -> ApiError {
    let name = &other.host_name;
    // How two that are no pair any more come to run side by side: nobody tells this server
    // that a host was given a database of its own.
    let apart = if other.paired {
        ""
    } else {
        "; the two were a pair, and a fleet that has nothing to do with the other one any more is \
         taken out of it by removing its install here and registering it again"
    };
    if *seen == Observed::Running {
        return refused(
            codes::FLEET_PAIR_OTHER_RUNNING,
            host,
            other,
            false,
            format!(
                "the fleet on {name} is running, and the one on {host} would not wait for it on \
                 these settings: both would drive the robots — stop the fleet on {name} \
                 first{apart}"
            ),
        );
    }
    let way = if confirmable {
        format!(
            "have the agent of {name} answer and stop its fleet first, or go to {name}, see that \
             its fleet is stopped and say so"
        )
    } else {
        format!("have the agent of {name} answer and stop its fleet first")
    };
    refused(
        codes::FLEET_PAIR_OTHER_UNKNOWN,
        host,
        other,
        confirmable,
        format!(
            "whether the fleet on {name} runs is not known, and the one on {host} would not wait \
             for it on these settings: both would drive the robots — {way}{apart}"
        ),
    )
}

/// Puts on record whose word an action goes on, before it does.
async fn take_word(
    pool: &PgPool,
    install: Uuid,
    action: Action,
    fleet: &FleetRow,
    other: &OtherRow,
    word: &Word,
) -> Result<(), sqlx::Error> {
    tracing::warn!(
        host = %fleet.host_name, other = %other.host_name, action = action.as_str(),
        user = %word.user, "a fleet goes on beside one no agent answers for, on a person's word"
    );
    audit::record(
        pool,
        word.user,
        "sw_instance.other_seen_stopped",
        "sw_instance",
        install,
        serde_json::json!({
            "action": action.as_str(),
            "host": fleet.host_name,
            "other": other.host_name,
            "other_install": other.id,
        }),
        word.ip.as_deref(),
    )
    .await
}

async fn write(pool: &PgPool, install: Uuid, sent: Option<Value>) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE sw_instances SET fleet_pair_sent = $2 WHERE id = $1")
        .bind(install)
        .bind(sent)
        .execute(pool)
        .await?;
    Ok(())
}

impl Passage {
    /// Notes, right before the agent is asked to install, what the fleet is given: not known to
    /// have landed until [`Self::settle`].
    ///
    /// # Errors
    ///
    /// A database error: the install is then not to be asked for.
    pub(crate) async fn sending(&self, pool: &PgPool) -> Result<(), sqlx::Error> {
        // One given what it has keeps it however the install ends, and the pair can fail over
        // meanwhile.
        if let Some((sent, before)) = &self.given {
            let before = Sent::read(before.as_ref());
            if before != Some(*sent) {
                let unconfirmed = sent.unconfirmed(before).to_value()?;
                return write(pool, self.install, Some(unconfirmed)).await;
            }
        }
        Ok(())
    }

    /// Notes how the install ended: given once its agent said it completed, and as before when
    /// it said it did not. One that never said leaves the fleet on settings nobody knows.
    ///
    /// # Errors
    ///
    /// A database error.
    pub(crate) async fn settle(
        &self,
        pool: &PgPool,
        ended: &Result<(), InstallBreak>,
    ) -> Result<(), sqlx::Error> {
        let Some((sent, before)) = &self.given else {
            return Ok(());
        };
        match ended {
            Ok(()) => write(pool, self.install, Some(sent.to_value()?)).await,
            Err(InstallBreak::Ended(_)) => write(pool, self.install, before.clone()).await,
            Err(InstallBreak::Unheard(_)) => Ok(()),
        }
    }
}

/// Whether a fleet of a pair waits for the pair's lease at this server, by the settings an
/// install from here last gave it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waits {
    /// It does, whichever of the settings it may be on.
    Here,
    /// It drives without it, or may: it was given settings that do not have it wait here.
    Elsewhere,
    /// Not known: it was given none of this pair, or nobody heard whether the first ones took.
    Unknown,
}

impl Waits {
    /// Judges a fleet of pair `pair` that was last given `sent`.
    #[must_use]
    pub fn of(sent: Option<&Sent>, pair: Uuid) -> Self {
        let at_the_witness = PairSettings {
            ha: HaMode::Builtin,
            ha_db: HaDb::Replicated,
            lease_ttl_secs: 0,
        };
        let here = |settings| at_the_witness.may_run_beside(settings);
        match sent {
            Some(sent) if sent.pair_id() == Some(pair) => {
                if !here(sent.named()) || !sent.possible().all(here) {
                    Self::Elsewhere
                } else if sent.possible().next().is_some() {
                    Self::Here
                } else {
                    Self::Unknown
                }
            }
            _ => Self::Unknown,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(ha: HaMode, ha_db: HaDb) -> PairSettings {
        PairSettings {
            ha,
            ha_db,
            lease_ttl_secs: 10,
        }
    }

    /// Two fleets, `a` last given the first settings of a pair with `b`, and `b` the second.
    fn both(a: PairSettings, b: PairSettings) -> (Stands, Stands) {
        let (one, two, pair) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let stands = |install, settings, other| Stands {
            install,
            sent: Some(Sent::new(settings, Some(pair), Some(other))),
        };
        (stands(one, a, two), stands(two, b, one))
    }

    #[test]
    fn unlike_or_unknown_settings_do_not_fit() {
        let shared = on(HaMode::Builtin, HaDb::Shared);
        let replicated = on(HaMode::Builtin, HaDb::Replicated);
        let off = on(HaMode::Off, HaDb::Shared);
        for paired in [true, false] {
            for (b, fit) in [(shared, true), (off, false), (replicated, false)] {
                let (a, b) = both(shared, b);
                assert_eq!(fits(a, b, paired), fit, "{paired}");
                assert_eq!(fits(b, a, paired), fit, "{paired}");
                let unknown = Stands { sent: None, ..b };
                assert!(!fits(a, unknown, paired) && !fits(unknown, a, paired));
            }
        }
    }

    /// Fleets that were a pair and are told to run alone: apart when each had a database of
    /// its own, and not when they shared one.
    #[test]
    fn two_fleets_that_parted_run_together_only_with_a_database_each() {
        for (ha_db, apart) in [(HaDb::Shared, false), (HaDb::Replicated, true)] {
            let (a, b) = both(on(HaMode::Off, ha_db), on(HaMode::Off, ha_db));
            assert!(!fits(a, b, true), "both would drive the pair's robots");
            assert_eq!(fits(a, b, false), apart, "{ha_db:?}");
            // One of them has gone on to another pair since.
            let elsewhere = Stands {
                sent: Some(Sent::new(
                    on(HaMode::Builtin, HaDb::Replicated),
                    Some(Uuid::new_v4()),
                    Some(Uuid::new_v4()),
                )),
                ..a
            };
            assert_eq!(fits(elsewhere, b, false), apart, "{ha_db:?}");
            assert_eq!(fits(b, elsewhere, false), apart, "{ha_db:?}");
        }
        let (a, still_on_it) = both(
            on(HaMode::Off, HaDb::Replicated),
            on(HaMode::Builtin, HaDb::Replicated),
        );
        assert!(!fits(a, still_on_it, false));
    }

    /// An install nobody heard the end of leaves a fleet on the settings from before it or on
    /// the ones it carried: what holds for both holds for the fleet.
    #[test]
    fn settings_in_doubt_count_as_both() {
        let (short, long) = (
            on(HaMode::Builtin, HaDb::Replicated),
            PairSettings {
                lease_ttl_secs: 20,
                ..on(HaMode::Builtin, HaDb::Replicated)
            },
        );
        let pair = Uuid::new_v4();
        let sent = |settings| Sent::new(settings, Some(pair), Some(Uuid::new_v4()));
        let in_doubt = |settings, before| sent(settings).unconfirmed(before);
        let waits = |sent: Sent| Waits::of(Some(&sent), pair);
        assert_eq!(waits(in_doubt(long, Some(sent(short)))), Waits::Here);
        let twice = in_doubt(long, Some(in_doubt(long, Some(sent(short)))));
        assert_eq!(waits(twice), Waits::Here, "asked for again");
        let off = on(HaMode::Off, HaDb::Replicated);
        assert_eq!(waits(in_doubt(off, Some(sent(short)))), Waits::Elsewhere);
        assert_eq!(waits(in_doubt(long, Some(sent(off)))), Waits::Elsewhere);
        assert_eq!(waits(in_doubt(off, None)), Waits::Elsewhere);
        assert_eq!(
            waits(in_doubt(long, None)),
            Waits::Unknown,
            "nothing is known from before"
        );
        let of_another = Sent::new(short, Some(Uuid::new_v4()), None);
        assert_eq!(waits(of_another), Waits::Unknown);
        assert_eq!(waits(in_doubt(long, Some(of_another))), Waits::Unknown);
        assert_eq!(Waits::of(None, pair), Waits::Unknown);
        assert_eq!(in_doubt(long, Some(sent(short))).settings(), None);
    }

    #[test]
    fn a_fleet_is_held_against_one_action_at_a_time() {
        let (a, b, c) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let mut first = Claim::default();
        assert!(first.add([a]), "free");
        assert!(first.add([a, b]), "one seen later is held too");
        let mut second = Claim::default();
        assert!(!second.add([b, c]));
        assert!(second.add([c]), "a refusal holds nothing");
        assert!(!first.add([c]));
        drop(first);
        assert!(second.add([a, b]));
    }
}
