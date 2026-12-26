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
//! set on its hosts, and this server judges nothing.
//!
//! A fleet that left its pair is still judged against its former partner, whose settings are
//! the pair's until an install tells it otherwise.
//!
//! Not every start passes here: an agent starts its programs on its own after its host boots
//! or when one dies. What catches a pair set apart then is the witness, for one that keeps two
//! databases, and the alarm of a second fleet on one ledger, for one that shares it.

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
#[derive(Debug)]
struct Claim(Vec<Uuid>);

impl Claim {
    fn take(installs: Vec<Uuid>) -> Option<Self> {
        let mut held = under_way();
        if installs.iter().any(|id| held.contains(id)) {
            return None;
        }
        held.extend(&installs);
        Some(Self(installs))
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

/// A fleet that may run on one ledger with it.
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
                 OR (o.fleet_pair_sent IS NULL AND me.fleet_pair_sent->>'other' = o.id::text
                     AND NOT EXISTS (SELECT 1 FROM fleet_pairs q
                                      WHERE o.id IN (q.main_install_id, q.backup_install_id)))
                 OR (me.fleet_pair_sent IS NULL AND o.fleet_pair_sent->>'other' = me.id::text
                     AND NOT EXISTS (SELECT 1 FROM fleet_pairs q
                                      WHERE me.id IN (q.main_install_id, q.backup_install_id))))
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
        let settings = saved(
            fleet.ha.as_deref(),
            fleet.ha_db.as_deref(),
            fleet.lease_ttl_secs,
        )?;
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

/// Whether a fleet on `mine` may run beside `other`, by what each was last given; `None` =
/// not known.
fn fits(mine: Option<PairSettings>, other: Option<PairSettings>, paired: bool) -> bool {
    match (mine, other) {
        // Two single fleets that are no pair have nothing to do with each other.
        (Some(a), Some(b)) if !paired && a.ha == HaMode::Off && b.ha == HaMode::Off => true,
        (Some(a), Some(b)) => a.may_run_beside(b),
        _ => false,
    }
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
    let Ok(target) = resolve(pool, install).await else {
        return Observed::Unknown;
    };
    let asked = tokio::time::timeout(ASK_BOUND, async {
        let mut client = connect_to(&target.agent_address, None).await?;
        client
            .get_status(pb::GetStatusRequest { envelope: None })
            .await
            .ok()
    })
    .await;
    let Ok(Some(reply)) = asked else {
        return Observed::Unknown;
    };
    let status = reply.into_inner();
    // The address may have passed to another host since the ledger learned it.
    if status
        .identity
        .is_none_or(|who| !who.agent_id.eq_ignore_ascii_case(&target.agent_id))
    {
        return Observed::Unknown;
    }
    let fleet = status
        .managed
        .iter()
        .find(|m| m.package_name == target.package_name);
    match fleet {
        // Nothing of it was ever put on that host through its agent.
        None => Observed::Stopped,
        Some(m) if !m.busy_with.is_empty() => Observed::Running,
        Some(m) => match m.state() {
            pb::SoftwareState::SoftwareStopped | pb::SoftwareState::SoftwareCrashLoop => {
                Observed::Stopped
            }
            pb::SoftwareState::SoftwareRunning | pb::SoftwareState::SoftwareUnresponsive => {
                Observed::Running
            }
            pb::SoftwareState::SoftwareUnreachable | pb::SoftwareState::Unspecified => {
                Observed::Unknown
            }
        },
    }
}

fn refused(code: &str, host: &str, other: &OtherRow, message: String) -> ApiError {
    ApiError::coded(
        StatusCode::CONFLICT,
        code,
        [
            ("host", host.to_owned()),
            ("other", other.host_name.clone()),
            ("other_install", other.id.to_string()),
        ],
        message,
    )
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

/// Judges the install of build `artifact` on the host of agent `agent_id`, and notes on the
/// ledger what it gives the fleet it replaces: not known to have landed until
/// [`Passage::settle`]. `None` when that is no fleet of a pair.
///
/// # Errors
///
/// 409 when the other fleet must be stopped first, or another action on the pair is under
/// way; a database error.
pub(crate) async fn install(
    pool: &PgPool,
    agent_id: &str,
    artifact: Uuid,
) -> ApiResult<Option<Passage>> {
    let Some(install) = fleet_replaced(pool, agent_id, artifact).await? else {
        return Ok(None);
    };
    let passage = pass(pool, install, true).await?;
    // One given what it has keeps it however the install ends, and the pair can fail over
    // meanwhile.
    if let Some((sent, before)) = &passage.given
        && Sent::read(before.as_ref()) != Some(*sent)
    {
        write(pool, install, Some(sent.unconfirmed().to_value()?)).await?;
    }
    Ok(Some(passage))
}

/// Judges the start of `install` on the settings it has.
///
/// # Errors
///
/// As [`install`].
pub(crate) async fn start(pool: &PgPool, install: Uuid) -> ApiResult<Passage> {
    pass(pool, install, false).await
}

async fn pass(pool: &PgPool, install: Uuid, installing: bool) -> ApiResult<Passage> {
    let mut held: Vec<Uuid> = others_of(pool, install)
        .await?
        .iter()
        .map(|o| o.id)
        .collect();
    // Software that is no fleet of a pair is held against nothing.
    if installing || !held.is_empty() {
        held.push(install);
    }
    let claim = Claim::take(held).ok_or_else(|| {
        ApiError::coded(
            StatusCode::CONFLICT,
            codes::FLEET_PAIR_UNDER_WAY,
            [],
            "an install or a start of one of the pair's fleets is under way — wait until it ends",
        )
    })?;
    // Read under the claim: an action that has just ended may have changed it.
    let fleet: FleetRow = sqlx::query_as(
        "SELECT si.host_name, si.fleet_pair_sent, p.id AS pair_id, p.ha, p.ha_db, p.lease_ttl_secs
           FROM sw_instances si
           LEFT JOIN fleet_pairs p ON si.id IN (p.main_install_id, p.backup_install_id)
          WHERE si.id = $1",
    )
    .bind(install)
    .fetch_optional(pool)
    .await?
    .ok_or(ApiError::NotFound)?;
    let others = others_of(pool, install).await?;
    let given = installing
        .then(|| given(install, &fleet, &others))
        .flatten();
    let had = Sent::read(fleet.fleet_pair_sent.as_ref());
    let runs_on = given.or(had).and_then(|sent| sent.settings());

    for other in &others {
        let has = other.sent();
        if given.is_none() && had.is_none() && has.is_none() {
            continue;
        }
        let has = has.and_then(|sent| sent.settings());
        if fits(runs_on, has, other.paired) {
            continue;
        }
        let (host, name) = (&fleet.host_name, &other.host_name);
        match observe(pool, other.id).await {
            Observed::Stopped => {}
            Observed::Running => {
                return Err(refused(
                    codes::FLEET_PAIR_OTHER_RUNNING,
                    host,
                    other,
                    format!(
                        "the fleet on {name} is running, and the one on {host} would not wait \
                         for it on these settings: both would drive the robots — stop the fleet \
                         on {name} first"
                    ),
                ));
            }
            Observed::Unknown => {
                return Err(refused(
                    codes::FLEET_PAIR_OTHER_UNKNOWN,
                    host,
                    other,
                    format!(
                        "whether the fleet on {name} runs is not known, and the one on {host} \
                         would not wait for it on these settings: both would drive the robots — \
                         have the agent of {name} answer and stop its fleet first"
                    ),
                ));
            }
        }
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

async fn write(pool: &PgPool, install: Uuid, sent: Option<Value>) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE sw_instances SET fleet_pair_sent = $2 WHERE id = $1")
        .bind(install)
        .bind(sent)
        .execute(pool)
        .await?;
    Ok(())
}

impl Passage {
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

/// Whether a fleet that asks this server for its pair's lease may take it from the other
/// host's, whose last given settings are `sent`: they too must have it wait for the lease of
/// pair `pair` here.
#[must_use]
pub fn waits_for_the_witness(sent: Option<&Sent>, pair: Uuid) -> bool {
    let at_the_witness = PairSettings {
        ha: HaMode::Builtin,
        ha_db: HaDb::Replicated,
        lease_ttl_secs: 0,
    };
    sent.is_some_and(|sent| {
        sent.pair_id() == Some(pair)
            && sent
                .settings()
                .is_some_and(|other| at_the_witness.may_run_beside(other))
    })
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

    #[test]
    fn unlike_or_unknown_settings_do_not_fit() {
        let shared = Some(on(HaMode::Builtin, HaDb::Shared));
        let off = Some(on(HaMode::Off, HaDb::Shared));
        for paired in [true, false] {
            assert!(fits(shared, shared, paired));
            assert!(!fits(shared, off, paired));
            assert!(!fits(
                shared,
                Some(on(HaMode::Builtin, HaDb::Replicated)),
                paired
            ));
            assert!(!fits(shared, None, paired));
            assert!(!fits(None, shared, paired));
        }
        assert!(!fits(off, off, true), "both would drive the pair's robots");
        assert!(fits(off, off, false), "two fleets that parted");
    }

    #[test]
    fn a_fleet_is_held_against_one_action_at_a_time() {
        let (a, b, c) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let first = Claim::take(vec![a, b]).expect("free");
        assert!(Claim::take(vec![b, a]).is_none());
        assert!(Claim::take(vec![b, c]).is_none());
        drop(Claim::take(vec![c]).expect("a refusal holds nothing"));
        drop(first);
        assert!(Claim::take(vec![b, a]).is_some());
    }
}
