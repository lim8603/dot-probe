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
//! over the person, asked now or by a report of just now: one that is not reached from here
//! may still report.
//!
//! Two fleets with a database each do not have the same records, and only the lease passes them
//! on. Where no lease decides, as with automatic failover off or the pair undone, one rule
//! holds: **a fleet that is not known to have the last records is started only on a person's
//! word** ([`last_records`]). The other one may have answered orders since that this one does not
//! have, and it would drive on without them and say nothing. So the person is asked also when
//! the other fleet's agent says that it is stopped, and a start nobody is there to answer for
//! ends in a refusal ([`codes::FLEET_PAIR_OTHER_HELD_LAST`]).
//!
//! From that word on the last records are with the fleet that was started, and the other one is
//! the one to be asked about. One that waits for the lease at this server is noted on the pair
//! (`fleet_pairs.alone_install_id`) and given the lease by the witness
//! ([`crate::fleet_witness`]); the note ends when the other one is heard to run. One that drives
//! without the lease is noted as the last to have held it.
//!
//! After a host boots its agent leaves the start of such a fleet to this server, which judges it
//! here too ([`Action::Boot`]): what the host recorded may be from before the other fleet was
//! started in its place. Nobody is there to give a word then, so a partner no agent answers for
//! is taken for what it last was. When both hosts were down, as after a power cut, the fleet that
//! ran last goes first ([`pass`]): its ledger has the later records.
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
use crate::fleet_witness;
use crate::message_codes as codes;
use crate::solution_fleets::Left;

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

/// Whether an install or a start from here holds fleet `install`: it is of that one, or of one it
/// is judged beside.
pub(crate) fn is_acted_on(install: Uuid) -> bool {
    under_way().contains(&install)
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
    /// The pair's fleet install on the host that holds its lease, or held it last.
    held_last: Option<Uuid>,
    /// How often the pair's lease has changed hands; 0 for one that is in no pair.
    generation: i64,
    /// The run that holds the pair's lease.
    holder_epoch: Option<Uuid>,
    lease_ttl_ms: Option<i32>,
    /// The pair's fleet a person had go on alone.
    alone_install_id: Option<Uuid>,
    fleet_pair_left: Option<Value>,
}

impl FleetRow {
    async fn read(pool: &PgPool, install: Uuid) -> ApiResult<Self> {
        sqlx::query_as(
            "SELECT si.host_name, si.fleet_pair_sent, p.id AS pair_id, p.ha, p.ha_db,
                    p.lease_ttl_secs, p.alone_install_id, p.holder_epoch, p.lease_ttl_ms,
                    COALESCE(p.generation, 0) AS generation, si.fleet_pair_left,
                    CASE lower(p.holder_host)
                        WHEN lower(p.main_host) THEN p.main_install_id
                        WHEN lower(p.backup_host) THEN p.backup_install_id END AS held_last
               FROM sw_instances si
               LEFT JOIN fleet_pairs p ON si.id IN (p.main_install_id, p.backup_install_id)
              WHERE si.id = $1",
        )
        .bind(install)
        .fetch_optional(pool)
        .await?
        .ok_or(ApiError::NotFound)
    }

    /// The settings saved for its pair.
    fn saved(&self) -> Option<PairSettings> {
        saved(
            self.ha.as_deref(),
            self.ha_db.as_deref(),
            self.lease_ttl_secs,
        )
    }

    fn sent(&self) -> Option<Sent> {
        Sent::read(self.fleet_pair_sent.as_ref())
    }

    /// Whether its pair is saved with automatic failover off and a database per host.
    fn is_left_to_a_person(&self) -> bool {
        self.saved()
            .is_some_and(|s| s.ha == HaMode::Off && s.ha_db == HaDb::Replicated)
    }

    /// Whether this fleet, on what it was last given (`sent`), waits for its pair's lease at
    /// this server.
    fn waits_here(&self, sent: Option<&Sent>) -> bool {
        self.pair_id
            .is_some_and(|pair| Waits::of(sent, pair) == Waits::Here)
    }

    /// Whether the run that holds the pair's lease still renews it.
    fn holder_renews(&self) -> bool {
        let (Some(pair), Some(holder)) = (self.pair_id, self.holder_epoch) else {
            return false;
        };
        let ttl = self.lease_ttl_ms.and_then(|ms| u64::try_from(ms).ok());
        fleet_witness::renews(pair, holder, ttl.map(Duration::from_millis))
    }
}

/// Whether a fleet last given `sent` may drive without a lease on a database of its own host.
fn may_drive_without_a_lease(sent: &Sent) -> bool {
    sent.possible()
        .chain([sent.named()])
        .any(|s| s.ha == HaMode::Off && s.ha_db == HaDb::Replicated)
}

/// Where the last records of two fleets with a database each are, as seen from the one that is
/// about to be started.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum LastRecords {
    /// With it; also where the two are not asked about.
    #[default]
    Here,
    /// With the other one.
    Other,
    /// Nobody can tell.
    Unknown,
}

impl LastRecords {
    fn as_str(self) -> &'static str {
        match self {
            Self::Here => "here",
            Self::Other => "other",
            Self::Unknown => "unknown",
        }
    }
}

/// The fleet that has the last records, or may have them, when `install` is not known to.
/// `sent` = what `install` was last given, or is about to be.
///
/// `None` for fleets that share a database, and for one that waits for the lease of a pair that
/// fails over on its own: the witness judges its records.
fn last_records<'a>(
    fleet: &FleetRow,
    others: &'a [OtherRow],
    install: Uuid,
    sent: Option<&Sent>,
) -> Option<(LastRecords, &'a OtherRow)> {
    let keeps_its_own = |sent: &Sent| {
        sent.possible()
            .chain([sent.named()])
            .any(|s| s.ha_db == HaDb::Replicated)
    };
    let alone = sent.is_some_and(may_drive_without_a_lease);
    let asked_about = |held_last: Option<Uuid>, held: bool, other: &'a OtherRow| match held_last {
        Some(last) if last == install => None,
        Some(last) if last == other.id => Some((LastRecords::Other, other)),
        _ if held => Some((LastRecords::Unknown, other)),
        // Before the pair's first lease each drove for itself.
        _ => (other.paired && other.ran_last).then_some((LastRecords::Other, other)),
    };
    if fleet.pair_id.is_some() {
        let judged = alone || fleet.is_left_to_a_person() && sent.is_none_or(keeps_its_own);
        if !judged || fleet.alone_install_id == Some(install) {
            return None;
        }
        let other = others.iter().find(|o| o.paired)?;
        return asked_about(fleet.held_last, fleet.generation > 0, other);
    }
    // One that still waits for the lease of a pair that is gone does not drive.
    if !alone {
        return None;
    }
    let left = Left::read(fleet.fleet_pair_left.as_ref())?;
    let other = others.iter().find(|o| {
        Left::read(o.fleet_pair_left.as_ref()).is_some_and(|its| its.pair_id == left.pair_id)
    })?;
    let mine = Stands {
        install,
        sent: sent.copied(),
    };
    // Two that each drive for themselves are asked about once each, not at every start.
    if left.asked && fits(mine, other.stands(), false) {
        return None;
    }
    asked_about(left.holder, left.generation > 0, other)
}

/// A fleet that may drive the same robots.
#[derive(sqlx::FromRow)]
struct OtherRow {
    id: Uuid,
    host_name: String,
    fleet_pair_sent: Option<Value>,
    /// Whether the two are a pair now; otherwise they were one.
    paired: bool,
    /// Whether its agent said that it runs after the one of the fleet it is judged beside last
    /// said so of that one. Not told of two within a minute of each other.
    ran_last: bool,
    fleet_pair_left: Option<Value>,
}

impl OtherRow {
    fn sent(&self) -> Option<Sent> {
        Sent::read(self.fleet_pair_sent.as_ref())
    }

    fn stands(&self) -> Stands {
        Stands {
            install: self.id,
            sent: self.sent(),
        }
    }
}

/// The other fleet of `install`'s pair, and every one it was in a pair with. Told by the
/// partner either was last given, from both sides: one that has joined another pair since
/// names its new partner, and this one still names it.
async fn others_of(pool: &PgPool, install: Uuid) -> Result<Vec<OtherRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT o.id, o.host_name, o.fleet_pair_sent, p.id IS NOT NULL AS paired,
                COALESCE(o.last_ran_at > COALESCE(me.last_ran_at, '-infinity')
                                         + interval '1 minute', false) AS ran_last,
                o.fleet_pair_left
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
    /// It does not say so when asked, and reported just now that the fleet runs.
    ReportedRunning,
    /// No agent answered for it, or the agent cannot see whether it runs.
    Unknown,
}

async fn observe(pool: &PgPool, install: Uuid) -> Result<Observed, sqlx::Error> {
    Ok(match row_of(pool, install).await {
        None => Observed::Unknown,
        // Nothing of it was ever put on that host through its agent.
        Some(None) => Observed::Stopped,
        Some(Some(managed)) => {
            if let Some(heard) = Heard::in_answer(&managed) {
                note(pool, install, heard).await?;
            }
            Observed::of(&managed)
        }
    })
}

/// Holds fleet `install` against a start from here while its agent still says, asked now, that
/// it waits for this server to start it; `None` when it does not, or cannot be held.
pub(crate) async fn while_it_awaits_its_start(pool: &PgPool, install: Uuid) -> Option<Claim> {
    let mut claim = Claim::default();
    (claim.add([install]) && awaits_its_start(pool, install).await).then_some(claim)
}

/// Whether the agent of fleet `install` says, asked now, that the fleet waits to be started.
async fn awaits_its_start(pool: &PgPool, install: Uuid) -> bool {
    matches!(row_of(pool, install).await, Some(Some(managed)) if managed.awaits_start)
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

/// How a program comes to be known to run or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Heard {
    /// Its agent says that it runs.
    Running,
    /// It is being started from here, or its agent is at work on it. It counts as running, so
    /// that nothing is started beside it, but may yet come to nothing.
    Starting,
    /// Its agent, asked now, says that it does not.
    Stopped,
    /// Its agent reported that it does not. The report may have been under way since before the
    /// program was started.
    ReportedStopped,
    /// A person stopped it from here, or saw it stopped.
    PutDown,
}

impl Heard {
    /// What an agent's answer says of its program; `None` when the agent cannot tell, or the
    /// program waits to be started after a boot, which says nothing of how it was before.
    pub(crate) fn in_answer(managed: &pb::ManagedSoftware) -> Option<Self> {
        match Observed::of(managed) {
            Observed::Running if !managed.busy_with.is_empty() => Some(Self::Starting),
            Observed::Running => Some(Self::Running),
            Observed::Stopped if !managed.awaits_start => Some(Self::Stopped),
            _ => None,
        }
    }

    /// Likewise what its report says.
    pub(crate) fn in_report(managed: &pb::ManagedSoftware) -> Option<Self> {
        Self::in_answer(managed).map(|heard| match heard {
            Self::Stopped => Self::ReportedStopped,
            heard => heard,
        })
    }
}

/// SQL: whether an install was heard running within the last minute, four times what an agent
/// lets pass between two reports. Then a report that it does not run may be the older one, and
/// an agent that cannot be asked is taken to say what it reported.
const JUST_HEARD_RUNNING: &str = "COALESCE(heard_running
    AND heard_running_at BETWEEN now() - interval '1 minute' AND now(), false)";

/// Notes what was heard of program `install`.
///
/// A report that it does not run waits until the program has not been heard running for a
/// minute. The agent repeats it if it is so; if it was only late, believing it would have the
/// pair's other fleet started beside this one.
///
/// One that runs ends that a person had the pair's other fleet go on without it, unless that one
/// was given the lease on it: what was said does not hold any longer, and would have the other
/// one take over later without a question. One that has the lease goes on with it when it starts
/// again, whatever is heard of the fleet it went on without.
pub(crate) async fn note(pool: &PgPool, install: Uuid, heard: Heard) -> Result<(), sqlx::Error> {
    let values = match heard {
        Heard::Running => "heard_running = true, heard_running_at = now(), last_ran_at = now()",
        Heard::Starting => "heard_running = true, heard_running_at = now()",
        Heard::Stopped => "heard_running = false",
        Heard::ReportedStopped => &format!("heard_running = {JUST_HEARD_RUNNING}"),
        Heard::PutDown => "heard_running = false, heard_running_at = NULL",
    };
    let ends = if heard == Heard::Running {
        "WITH ended AS (
             UPDATE fleet_pairs SET alone_install_id = NULL, updated_at = now()
              WHERE $1 IN (main_install_id, backup_install_id) AND alone_install_id <> $1
                AND lower(holder_host) IS DISTINCT FROM
                    lower(CASE alone_install_id WHEN main_install_id THEN main_host
                                                ELSE backup_host END)) "
    } else {
        ""
    };
    sqlx::query(&format!(
        "{ends}UPDATE sw_instances SET {values} WHERE id = $1"
    ))
    .bind(install)
    .execute(pool)
    .await?;
    Ok(())
}

async fn just_heard_running(pool: &PgPool, install: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(&format!(
        "SELECT {JUST_HEARD_RUNNING} FROM sw_instances WHERE id = $1"
    ))
    .bind(install)
    .fetch_one(pool)
    .await
}

/// Whether fleet `other` still ran when `install` no longer did. Not told of two that were last
/// heard running within a minute of each other, as two that wait for one lease are, nor of one a
/// person stopped.
async fn ran_last(pool: &PgPool, other: Uuid, install: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT COALESCE(
                    o.heard_running_at
                        > COALESCE(me.heard_running_at, '-infinity') + interval '1 minute',
                    false)
           FROM sw_instances o, sw_instances me
          WHERE o.id = $1 AND me.id = $2",
    )
    .bind(other)
    .bind(install)
    .fetch_one(pool)
    .await
}

/// Whether fleet `install` was stopped when it was last known.
async fn last_known_stopped(pool: &PgPool, install: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT COALESCE(NOT heard_running, false) FROM sw_instances WHERE id = $1")
        .bind(install)
        .fetch_one(pool)
        .await
}

/// What a refusal says beside the two hosts.
#[derive(Clone, Copy, Debug, Default)]
struct Details {
    /// The same request goes through with the other fleet among its `confirmed_stopped`.
    confirmable: bool,
    /// The other one's agent reported just now that its fleet runs, and does not say so when
    /// asked.
    by_report: bool,
    /// Where the last records are. Not here, the fleet would go on in the place of the other
    /// one, and may lack records of it.
    last_records: LastRecords,
}

/// The refusal of an action on the fleet on `host` beside `other`.
fn refused(
    code: &str,
    host: &str,
    other: &OtherRow,
    details: Details,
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
            ("confirmable", details.confirmable.to_string()),
            ("by_report", details.by_report.to_string()),
            (
                "takes_over",
                (details.last_records != LastRecords::Here).to_string(),
            ),
            ("last_records", details.last_records.as_str().to_owned()),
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
    /// The start its agent left to this server after the host booted. `waited` = it has waited
    /// as long as it does for the pair's other host to come up as well.
    Boot {
        waited: bool,
    },
}

impl Action {
    fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Restart => "restart",
            Self::Install => "install",
            Self::Boot { .. } => "boot",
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
    /// The pair whose last records are with the fleet once the install has gone through.
    first_of: Option<Uuid>,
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
        Action::Restart | Action::Boot { .. } => false,
    }
}

/// Holds fleet `install` and the ones that may drive the same robots against another action, and
/// reads them.
async fn hold(
    pool: &PgPool,
    install: Uuid,
    action: Action,
) -> ApiResult<(Claim, FleetRow, Vec<OtherRow>)> {
    let mut claim = Claim::default();
    // Software that is no fleet of a pair is held against nothing.
    let mut others = others_of(pool, install).await?;
    loop {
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
        let fleet = FleetRow::read(pool, install).await?;
        others = others_of(pool, install).await?;
        // A pair saved meanwhile brings a fleet that is not held yet.
        if others.iter().all(|o| claim.0.contains(&o.id)) {
            return Ok((claim, fleet, others));
        }
    }
}

/// What is known now of `other`, which `action` on `fleet` is judged beside. One whose agent does
/// not say runs all the same when it was just reported to, or still renews the pair's lease.
async fn look_at(
    pool: &PgPool,
    fleet: &FleetRow,
    other: &OtherRow,
    action: Action,
) -> Result<Observed, sqlx::Error> {
    let seen = observe(pool, other.id).await?;
    // After a boot nobody is told to stop it, and what was heard before it says nothing yet.
    if seen != Observed::Unknown || matches!(action, Action::Boot { .. }) {
        return Ok(seen);
    }
    let renews = fleet.held_last == Some(other.id) && fleet.holder_renews();
    Ok(if renews || just_heard_running(pool, other.id).await? {
        Observed::ReportedRunning
    } else {
        seen
    })
}

/// Refuses a start after a boot that is not waited for any more: a person may have stopped or
/// started the fleet while the others were asked, and the report the start goes by may be from
/// before its wait ended.
async fn still_awaits_its_start(pool: &PgPool, install: Uuid, action: Action) -> ApiResult<()> {
    if matches!(action, Action::Boot { .. }) && !awaits_its_start(pool, install).await {
        return Err(ApiError::Validation(
            "it no longer waits to be started".to_owned(),
        ));
    }
    Ok(())
}

/// Whether a fleet a person starts goes its own way beside `other`, which has the last records:
/// the two are no pair any more, may run side by side, and `other` runs. It does not go on in
/// the place of that one then.
async fn goes_its_own_way(
    pool: &PgPool,
    fleet: &FleetRow,
    mine: Stands,
    other: &OtherRow,
    action: Action,
) -> Result<bool, sqlx::Error> {
    if other.paired || !fits(mine, other.stands(), false) {
        return Ok(false);
    }
    let seen = look_at(pool, fleet, other, action).await?;
    Ok(matches!(
        seen,
        Observed::Running | Observed::ReportedRunning
    ))
}

/// Judges `action` on fleet `install` beside each fleet that may drive the same robots.
///
/// After a boot the fleet that ran last goes first ([`ran_last`]). With automatic failover off the
/// other one is left to a person, as nothing hands the robots over on its own there; with it on
/// the other one waits for it, but not for good. One not known to have the last records is
/// started by a person, who has said so ([`last_records`]).
async fn pass(pool: &PgPool, install: Uuid, action: Action, word: &Word) -> ApiResult<Passage> {
    let (claim, fleet, others) = hold(pool, install, action).await?;
    let given = (action == Action::Install)
        .then(|| given(install, &fleet, &others))
        .flatten();
    let mine = Stands {
        install,
        sent: given.or(fleet.sent()),
    };
    let off = |settings: Option<PairSettings>| settings.is_some_and(|s| s.ha == HaMode::Off);
    let failover_is_off = off(fleet.saved()) || off(mine.sent.and_then(|sent| sent.settings()));
    let asked = last_records(&fleet, &others, install, mine.sent.as_ref());
    let own_way = match asked {
        Some((last, other)) => {
            if !(action == Action::Start || takes_a_word(action, other, failover_is_off)) {
                return Err(held_last_elsewhere(&fleet.host_name, other, last));
            }
            goes_its_own_way(pool, &fleet, mine, other, action).await?
        }
        None => false,
    };
    let asked = asked.filter(|_| !own_way);
    let goes_on_alone = action == Action::Start
        && fleet.is_left_to_a_person()
        && fleet.waits_here(mine.sent.as_ref());

    let mut on_a_word = Vec::new();
    for other in &others {
        let last_records = asked
            .filter(|(_, about)| about.id == other.id)
            .map_or(LastRecords::Here, |(last, _)| last);
        let takes_over = last_records != LastRecords::Here;
        let beside = other.stands();
        if mine.sent.is_none() && beside.sent.is_none() && !takes_over {
            continue;
        }
        let fits = fits(mine, beside, other.paired);
        let yields = match action {
            Action::Boot { waited } => failover_is_off || !waited,
            _ => false,
        };
        // Two that are no pair any more and may run side by side have nothing to do with each
        // other.
        let after_it =
            yields && (other.paired || !fits) && ran_last(pool, other.id, install).await?;
        // One that is to go on alone does not wait for the other one, whatever the two have.
        let alone = takes_over || goes_on_alone && other.paired && fleet.held_last != Some(install);
        if fits && !after_it && !alone {
            continue;
        }
        let seen = look_at(pool, &fleet, other, action).await?;
        if after_it && seen != Observed::Running {
            return Err(goes_first(&fleet.host_name, other, &seen, failover_is_off));
        }
        if fits && !alone {
            continue;
        }
        let confirmable = takes_over || takes_a_word(action, other, failover_is_off);
        let said = confirmable && word.stopped.contains(&other.id);
        let after_a_boot = matches!(action, Action::Boot { .. });
        match seen {
            Observed::Stopped if takes_over && !said => {
                return Err(asks_to_take_over(&fleet.host_name, other, last_records));
            }
            Observed::Stopped if !takes_over => {}
            Observed::Stopped | Observed::Unknown if said => on_a_word.push((other, takes_over)),
            Observed::Unknown if after_a_boot && last_known_stopped(pool, other.id).await? => {}
            seen => {
                let details = Details {
                    confirmable,
                    by_report: seen == Observed::ReportedRunning,
                    last_records,
                };
                return Err(must_stop_first(&fleet.host_name, other, &seen, details));
            }
        }
    }
    still_awaits_its_start(pool, install, action).await?;
    for (other, takes_over) in on_a_word {
        take_word(pool, install, action, &fleet, other, takes_over, word).await?;
        note(pool, other.id, Heard::PutDown).await?;
    }
    if goes_on_alone {
        note_alone(pool, install).await?;
    }
    let starts = Starts {
        drives: mine.sent.as_ref().is_some_and(may_drive_without_a_lease),
        on_a_word: asked.is_some(),
        own_way,
    };
    let first_of = note_the_last_records(pool, install, action, &fleet, starts).await?;
    // Before the agent is asked: its host may be cut off before it reports the start.
    if !others.is_empty() {
        note(pool, install, Heard::Starting).await?;
    }
    Ok(Passage {
        _claim: claim,
        install,
        variables: given
            .map(|sent| variables(&sent, fleet.pair_id.is_some()))
            .unwrap_or_default(),
        given: given.map(|sent| (sent, fleet.fleet_pair_sent)),
        first_of,
    })
}

/// Why the fleet on `host` is not started after its host booted: `other` ran last, and is not
/// seen running yet. Only its own agent's report leads here, so no person reads it but in the
/// log. As with one that runs its wait is over ([`codes::FLEET_PAIR_OTHER_RUNNING`]) when only
/// a person starts it now.
fn goes_first(host: &str, other: &OtherRow, seen: &Observed, failover_is_off: bool) -> ApiError {
    let name = &other.host_name;
    let answers = *seen == Observed::Stopped;
    if answers && failover_is_off {
        return refused(
            codes::FLEET_PAIR_OTHER_RUNNING,
            host,
            other,
            Details::default(),
            format!(
                "the fleet on {name} ran last and is the one to go on, and automatic failover is \
                 off — the one on {host} is started by a person"
            ),
        );
    }
    let what = if answers {
        "is not started yet"
    } else {
        "its agent does not answer yet"
    };
    refused(
        codes::FLEET_PAIR_OTHER_UNKNOWN,
        host,
        other,
        Details::default(),
        format!("the fleet on {name} ran last and goes first, and {what}"),
    )
}

/// The refusal of an action nobody is asked about, that would have the fleet on `host` go on
/// without the last records.
fn held_last_elsewhere(host: &str, other: &OtherRow, last_records: LastRecords) -> ApiError {
    let name = &other.host_name;
    let where_they_are = where_the_last_are(host, name, last_records);
    refused(
        codes::FLEET_PAIR_OTHER_HELD_LAST,
        host,
        other,
        Details {
            last_records,
            ..Details::default()
        },
        format!(
            "{where_they_are}: orders answered on {name} may be missing on {host} — start the \
             fleet on {name}, or start the one on {host}, which asks whether it is to go on"
        ),
    )
}

fn where_the_last_are(host: &str, name: &str, last_records: LastRecords) -> String {
    if last_records == LastRecords::Unknown {
        format!("whether {host} or {name} has the last records is not known")
    } else {
        format!("the last records are on {name}")
    }
}

/// The question whether the fleet on `host` is to go on in the place of `other`, which is
/// stopped.
fn asks_to_take_over(host: &str, other: &OtherRow, last_records: LastRecords) -> ApiError {
    let name = &other.host_name;
    let where_they_are = where_the_last_are(host, name, last_records);
    refused(
        codes::FLEET_PAIR_TAKES_OVER,
        host,
        other,
        Details {
            confirmable: true,
            by_report: false,
            last_records,
        },
        format!(
            "the fleet on {name} is stopped, and the one on {host} would go on in its place, but \
             {where_they_are}: orders answered on {name} may be missing — start the fleet on \
             {name}, or say that the one on {host} is to go on"
        ),
    )
}

/// The refusal of an action on the fleet on `host` while `other` is not seen stopped.
fn must_stop_first(host: &str, other: &OtherRow, seen: &Observed, details: Details) -> ApiError {
    let name = &other.host_name;
    // How two that are no pair any more come to run side by side: nobody tells this server
    // that a host was given a database of its own.
    let apart = if other.paired {
        ""
    } else {
        "; the two were a pair, and a fleet that has nothing to do with the other one any more is \
         taken out of it by removing its install here and registering it again"
    };
    let missing = if details.last_records == LastRecords::Here {
        String::new()
    } else {
        format!("; orders answered on {name} may be missing on {host}")
    };
    if matches!(seen, Observed::Running | Observed::ReportedRunning) {
        let heard = if details.by_report {
            " by what its agent reported just now, though it does not say so when asked from here"
        } else {
            ""
        };
        return refused(
            codes::FLEET_PAIR_OTHER_RUNNING,
            host,
            other,
            Details {
                confirmable: false,
                ..details
            },
            format!(
                "the fleet on {name} is running{heard}, and the one on {host} would not wait for \
                 it on these settings: both would drive the robots — stop the fleet on {name} \
                 first{apart}{missing}"
            ),
        );
    }
    let way = if details.confirmable {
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
        details,
        format!(
            "whether the fleet on {name} runs is not known, and the one on {host} would not wait \
             for it on these settings: both would drive the robots — {way}{apart}{missing}"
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
    takes_over: bool,
    word: &Word,
) -> Result<(), sqlx::Error> {
    tracing::warn!(
        host = %fleet.host_name, other = %other.host_name, action = action.as_str(), takes_over,
        user = %word.user, "a fleet goes on without another one, on a person's word"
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
            "takes_over": takes_over,
        }),
        word.ip.as_deref(),
    )
    .await
}

/// Keeps that a person had fleet `install` go on without its pair's other one.
async fn note_alone(pool: &PgPool, install: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE fleet_pairs SET alone_install_id = $1, updated_at = now()
          WHERE $1 IN (main_install_id, backup_install_id)",
    )
    .bind(install)
    .execute(pool)
    .await?;
    Ok(())
}

/// How a fleet that passed is started.
#[derive(Clone, Copy, Debug)]
struct Starts {
    /// It may drive without a lease.
    drives: bool,
    /// A person had it go on in the place of the other one.
    on_a_word: bool,
    /// It is no pair with the other one any more, and starts while that one runs.
    own_way: bool,
}

/// Notes that fleet `install`, which `action` starts, has the last records from now on, where it
/// drives without a lease or a person had it go on in the place of the other one. One that waits
/// for its pair's lease has them once it is given it. The pair to note it on once an install has
/// gone through, as one that fails starts nothing.
async fn note_the_last_records(
    pool: &PgPool,
    install: Uuid,
    action: Action,
    fleet: &FleetRow,
    starts: Starts,
) -> Result<Option<Uuid>, sqlx::Error> {
    let Starts {
        drives,
        on_a_word,
        own_way,
    } = starts;
    if let Some(left) = Left::read(fleet.fleet_pair_left.as_ref())
        && (drives || fleet.pair_id.is_some())
        && fleet.pair_id != Some(left.pair_id)
    {
        let on_a_word = on_a_word && fleet.pair_id.is_none();
        left.drives_since(pool, install, on_a_word, own_way).await?;
    }
    let Some(pair) = fleet
        .pair_id
        .filter(|_| drives || on_a_word && !fleet.waits_here(fleet.sent().as_ref()))
        .filter(|_| fleet.held_last != Some(install))
    else {
        return Ok(None);
    };
    if action == Action::Install {
        return Ok(Some(pair));
    }
    has_the_last_records(pool, pair, install).await?;
    Ok(None)
}

/// Notes that fleet `install`, which drives without the lease, has the last records of `pair`
/// from now on: its host counts as the one that held the lease last.
///
/// A run that still holds it is let go, so that it stops if it comes back. Before the pair's
/// first lease its database is the primary it always was; otherwise nothing vouches for how it
/// became one, and nothing is rewound onto it on its own.
async fn has_the_last_records(pool: &PgPool, pair: Uuid, install: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE fleet_pairs
            SET holder_host = CASE $2 WHEN main_install_id THEN main_host ELSE backup_host END,
                holder_epoch = NULL, lease_ttl_ms = NULL, generation = generation + 1,
                standby_db = 'unknown', lease_timeline = NULL,
                lease_db = CASE generation WHEN 0 THEN 'pending_retaken' ELSE 'pending' END,
                alone_install_id = NULL, updated_at = now()
          WHERE id = $1 AND $2 IN (main_install_id, backup_install_id)",
    )
    .bind(pair)
    .bind(install)
    .execute(pool)
    .await?;
    Ok(())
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
        // One nobody heard the end of may run.
        if let Some(pair) = self.first_of
            && !matches!(ended, Err(InstallBreak::Ended(_)))
        {
            has_the_last_records(pool, pair, self.install).await?;
        }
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
