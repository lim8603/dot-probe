//! The fleet installs a solution runs on, and the redundant pair two of them make.
//! See ADR-082.
//!
//! A solution names its fleet install (the main) and, with redundancy on, a
//! backup. The {main, backup} pair keeps one `fleet_pairs` row, found or made when
//! a solution is saved and shared by every solution that names the same two: the
//! lease, its generation and the standby database state carry over when a new
//! version of the solution replaces the running one.
//!
//! What a save keeps true:
//! - an install belongs to one pair at most;
//! - an install in a pair is chosen only as that pair, with the pair's main as the
//!   main. A standby fleet is not idle: it votes for the active and its database is
//!   the active's synchronous standby, so running another solution on it alone
//!   would leave the live pair unprotected;
//! - a pair is not made from an install another solution runs on alone;
//! - a live solution's installs are its background's live fleet: no other solution
//!   chooses them ([`check_live_reserved`]). A draft simulates on another fleet, or
//!   a simulation would run where real robots connect; a promotion takes the fleet
//!   of the live solution it displaces instead of choosing.
//!
//! A retired solution's installs stay on its record and bind nothing. A pair made
//! from installs that no other solution names any more is removed, unless a fleet
//! still holds its lease. Where its lease stood is kept on the two installs, and the
//! same two made a pair again go on from there: which database has the later records
//! does not change with a setting.
//!
//! One fleet serves one solution at a time, so a start is refused while another
//! running or stopping solution uses the same install. Solutions that name no
//! install share the fleet at the server's configured address (`FLEET_GRPC_URL`)
//! and follow the same rule when it is configured. Only a draft names none: a live
//! solution needs a main install (ADR-082). That address may reach the fleet of an
//! install too, so a start that names none is held to the installs the address
//! reaches, matched by host and port: a draft does not take a live solution's
//! fleet through the server's address, nor a fleet another solution runs on.
//!
//! Saves, starts and pair removals take [`lock`] first: without it two concurrent
//! saves could each pass a rule the other breaks.
//!
//! A refusal is a 409 with a code and values ([`Refusal`]): `field` says which of
//! the two choices (`main` or `backup`) breaks the rule, so the console marks that
//! one and words it in the operator's language.

use std::collections::{BTreeMap, HashSet};

use probe_fleet_interface::pair_settings::{HaDb, HaMode, PairSettings};
use serde::Deserialize;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::error::{ApiError, ApiResult, Refusal};
use crate::fleet_pair_settings::Sent;
use crate::fleet_witness::{LeaseDb, StandbyDb};
use crate::message_codes as codes;

/// Transaction-scoped advisory lock key shared by every write that reads these rules.
const LOCK_KEY: i64 = 0x5052_4F42_4546_4C54;

/// Longest `fleet_pairs.name`.
const PAIR_NAME_MAX: usize = 100;

/// Serializes fleet-install saves and starts until the transaction ends.
///
/// # Errors
///
/// A database error.
pub async fn lock(conn: &mut PgConnection) -> ApiResult<()> {
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(LOCK_KEY)
        .execute(conn)
        .await?;
    Ok(())
}

/// Refuses a backup without a main, or a backup that is the main (422).
///
/// # Errors
///
/// [`ApiError::Validation`] naming the field to fix.
pub fn check_shape(main: Option<Uuid>, backup: Option<Uuid>) -> ApiResult<()> {
    match (main, backup) {
        (None, Some(_)) => Err(ApiError::Validation(
            "fleet_backup_sw_instance_id needs fleet_sw_instance_id — redundancy has a main and a \
             backup"
                .to_owned(),
        )),
        (Some(m), Some(b)) if m == b => Err(ApiError::Validation(
            "the backup fleet install must differ from the main".to_owned(),
        )),
        _ => Ok(()),
    }
}

/// Keeps the pair rules after solution `solution` was written with `main` and
/// `backup`, in the same transaction and under [`lock`]: removes pairs nobody names
/// any more, then finds or makes the {main, backup} pair.
///
/// # Errors
///
/// [`ApiError::Conflict`] with the reason when the choice breaks a rule.
pub async fn settle(
    conn: &mut PgConnection,
    solution: Uuid,
    main: Option<Uuid>,
    backup: Option<Uuid>,
) -> ApiResult<()> {
    prune(conn).await?;
    match (main, backup) {
        (Some(main), Some(backup)) => pair_for(conn, solution, main, backup).await,
        (Some(main), None) => alone(conn, main).await,
        _ => Ok(()),
    }
}

/// Removes pairs made from installs that no draft or live solution names as a pair,
/// unless a fleet holds the lease. Pairs made through the pair API are left alone.
///
/// # Errors
///
/// A database error.
pub async fn prune(conn: &mut PgConnection) -> ApiResult<()> {
    let unnamed: Vec<Uuid> = sqlx::query_scalar(
        "SELECT p.id FROM fleet_pairs p
          WHERE p.main_install_id IS NOT NULL AND p.holder_epoch IS NULL
            AND NOT EXISTS (
                SELECT 1 FROM solutions s
                 WHERE s.lifecycle <> 'retired'
                   AND s.fleet_sw_instance_id IN (p.main_install_id, p.backup_install_id)
                   AND s.fleet_backup_sw_instance_id IN (p.main_install_id, p.backup_install_id))",
    )
    .fetch_all(&mut *conn)
    .await?;
    undo(conn, &unnamed).await
}

/// Removes `pairs`, but for one whose lease is held, and notes on their installs where the
/// lease stood ([`Left`]). One that runs without a lease drives on.
///
/// # Errors
///
/// A database error.
pub(crate) async fn undo(conn: &mut PgConnection, pairs: &[Uuid]) -> ApiResult<()> {
    sqlx::query(
        "WITH gone AS (
             DELETE FROM fleet_pairs WHERE id = ANY($1) AND holder_epoch IS NULL RETURNING *)
         UPDATE sw_instances i
            SET fleet_pair_left = jsonb_build_object(
                    'pair_id', g.id, 'ha', g.ha, 'ha_db', g.ha_db,
                    'holder', CASE lower(g.holder_host)
                                  WHEN lower(g.main_host) THEN g.main_install_id
                                  WHEN lower(g.backup_host) THEN g.backup_install_id END,
                    'generation', g.generation, 'standby_db', g.standby_db,
                    'lease_db', g.lease_db, 'lease_timeline', g.lease_timeline,
                    'started', COALESCE(i.heard_running AND i.fleet_pair_sent->>'ha' = 'off',
                                        false))
           FROM gone g
          WHERE i.id IN (g.main_install_id, g.backup_install_id)",
    )
    .bind(pairs)
    .execute(conn)
    .await?;
    Ok(())
}

/// A 409 with `code`, the English `message` and `params`.
fn refused(code: &str, message: String, params: &[(&str, String)]) -> ApiError {
    ApiError::Refused(Box::new(Refusal {
        status: axum::http::StatusCode::CONFLICT,
        message,
        code: code.to_owned(),
        params: params
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.clone()))
            .collect::<BTreeMap<_, _>>(),
        retry_after_secs: 0,
    }))
}

/// The pair an install belongs to, as a refusal words it.
#[derive(sqlx::FromRow)]
struct Membership {
    pair: String,
    is_main: bool,
    held: bool,
    other_host: String,
    /// A solution that names the pair, when any does.
    solution: Option<String>,
}

impl Membership {
    fn role(&self) -> &'static str {
        if self.is_main { "main" } else { "backup" }
    }

    /// Why the pair did not go away with its solutions.
    fn lease_note(&self) -> &'static str {
        if self.held {
            "; its fleet still holds the pair's lease — stop it first"
        } else {
            ""
        }
    }
}

async fn membership(conn: &mut PgConnection, install: Uuid) -> ApiResult<Option<Membership>> {
    Ok(sqlx::query_as::<_, Membership>(
        "SELECT p.name AS pair, p.main_install_id = $1 AS is_main,
                p.holder_epoch IS NOT NULL AS held, o.host_name AS other_host,
                (SELECT s.name FROM solutions s
                  WHERE s.lifecycle <> 'retired'
                    AND s.fleet_sw_instance_id IN (p.main_install_id, p.backup_install_id)
                    AND s.fleet_backup_sw_instance_id IN (p.main_install_id, p.backup_install_id)
                  ORDER BY s.name LIMIT 1) AS solution
           FROM fleet_pairs p
           JOIN sw_instances o
             ON o.id = CASE WHEN p.main_install_id = $1 THEN p.backup_install_id ELSE p.main_install_id END
          WHERE p.main_install_id = $1 OR p.backup_install_id = $1
          ORDER BY p.name
          LIMIT 1",
    )
    .bind(install)
    .fetch_optional(conn)
    .await?)
}

async fn host_of(conn: &mut PgConnection, install: Uuid) -> ApiResult<String> {
    sqlx::query_scalar("SELECT host_name FROM sw_instances WHERE id = $1")
        .bind(install)
        .fetch_optional(conn)
        .await?
        .ok_or_else(|| {
            ApiError::coded(
                axum::http::StatusCode::UNPROCESSABLE_ENTITY,
                codes::SW_INSTANCE_NOT_REGISTERED,
                [("id", install.to_string())],
                format!("{install} is not a software instance"),
            )
        })
}

/// An install chosen without redundancy must not belong to a pair.
async fn alone(conn: &mut PgConnection, main: Uuid) -> ApiResult<()> {
    let Some(member) = membership(conn, main).await? else {
        return Ok(());
    };
    let host = host_of(conn, main).await?;
    let redo = if member.is_main {
        format!(
            "turn redundancy on with {} as the backup",
            member.other_host
        )
    } else {
        format!(
            "turn redundancy on with {} as the main and {host} as the backup",
            member.other_host
        )
    };
    Err(refused(
        codes::FLEET_IN_PAIR_ALONE,
        format!(
            "{host} is the redundancy {} of pair {} — {redo}, or stop using it there first{}",
            member.role(),
            member.pair,
            member.lease_note()
        ),
        &[
            ("field", "main".to_owned()),
            ("install", main.to_string()),
            ("host", host),
            ("role", member.role().to_owned()),
            ("pair", member.pair.clone()),
            ("solution", member.solution.clone().unwrap_or_default()),
            ("held", member.held.to_string()),
        ],
    ))
}

/// Finds the {main, backup} pair, or makes it when neither install is spoken for.
async fn pair_for(
    conn: &mut PgConnection,
    solution: Uuid,
    main: Uuid,
    backup: Uuid,
) -> ApiResult<()> {
    let main_host = host_of(conn, main).await?;
    let backup_host = host_of(conn, backup).await?;
    let existing: Option<(String, Uuid)> = sqlx::query_as(
        "SELECT name, main_install_id FROM fleet_pairs
          WHERE (main_install_id = $1 AND backup_install_id = $2) OR (main_install_id = $2 AND backup_install_id = $1)",
    )
    .bind(main)
    .bind(backup)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some((pair, main_install_id)) = existing {
        if main_install_id == main {
            return Ok(());
        }
        return Err(refused(
            codes::FLEET_PAIR_MAIN,
            format!(
                "{main_host} and {backup_host} are pair {pair}, and the pair's main is \
                 {backup_host} — choose it as the main"
            ),
            &[
                ("field", "main".to_owned()),
                ("install", main_install_id.to_string()),
                ("host", backup_host),
                ("pair", pair),
            ],
        ));
    }
    for (field, install, host) in [("main", main, &main_host), ("backup", backup, &backup_host)] {
        if let Some(member) = membership(conn, install).await? {
            return Err(refused(
                codes::FLEET_IN_OTHER_PAIR,
                format!(
                    "{host} is the redundancy {} of pair {} with {} — a fleet install belongs to \
                     one pair{}",
                    member.role(),
                    member.pair,
                    member.other_host,
                    member.lease_note()
                ),
                &[
                    ("field", field.to_owned()),
                    ("install", install.to_string()),
                    ("host", host.clone()),
                    ("role", member.role().to_owned()),
                    ("pair", member.pair.clone()),
                    ("solution", member.solution.clone().unwrap_or_default()),
                    ("held", member.held.to_string()),
                ],
            ));
        }
    }
    let alone: Option<(Uuid, String, String)> = sqlx::query_as(
        "SELECT i.id, i.host_name, s.name FROM solutions s
           JOIN sw_instances i ON i.id = s.fleet_sw_instance_id
          WHERE s.id <> $1 AND s.lifecycle <> 'retired' AND s.fleet_backup_sw_instance_id IS NULL
            AND s.fleet_sw_instance_id IN ($2, $3)
          ORDER BY s.name
          LIMIT 1",
    )
    .bind(solution)
    .bind(main)
    .bind(backup)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some((install, host, other)) = alone {
        let field = if install == main { "main" } else { "backup" };
        return Err(refused(
            codes::FLEET_USED_ALONE,
            format!(
                "{host} is the fleet of solution {other}, which runs on it without redundancy — \
                 a pair cannot be made from it; turn redundancy on there or choose another install"
            ),
            &[
                ("field", field.to_owned()),
                ("install", install.to_string()),
                ("host", host),
                ("solution", other),
            ],
        ));
    }
    if main_host.eq_ignore_ascii_case(&backup_host) {
        return Err(refused(
            codes::FLEET_SAME_HOST,
            format!(
                "both fleet installs are on host {main_host} — a redundant pair needs two hosts"
            ),
            &[("field", "backup".to_owned()), ("host", main_host)],
        ));
    }
    make_pair(conn, main, backup, &main_host, &backup_host).await
}

/// A live solution that names an install, as a refusal words it.
#[derive(sqlx::FromRow)]
pub struct LiveOwner {
    pub solution: String,
    pub background: String,
    /// The install's host.
    pub host: String,
}

/// The live solution other than `solution` that names `install`, if any.
///
/// # Errors
///
/// A database error.
pub async fn live_owner(
    conn: &mut PgConnection,
    solution: Option<Uuid>,
    install: Uuid,
) -> ApiResult<Option<LiveOwner>> {
    Ok(sqlx::query_as::<_, LiveOwner>(
        "SELECT s.name AS solution, m.name AS background, i.host_name AS host
           FROM solutions s
           JOIN maps m ON m.id = s.map_id
           JOIN sw_instances i ON i.id = $2
          WHERE s.lifecycle = 'live' AND s.id IS DISTINCT FROM $1
            AND $2 IN (s.fleet_sw_instance_id, s.fleet_backup_sw_instance_id)
          LIMIT 1",
    )
    .bind(solution)
    .bind(install)
    .fetch_optional(conn)
    .await?)
}

/// Refuses `installs` — `(field, install)` — when a live solution other than
/// `solution` names one: that install is the live fleet of its background. `field`
/// is `main` or `backup`, as the refusal's `field` says.
///
/// # Errors
///
/// `fleet_live_reserved` (409), or a database error.
pub async fn check_live_reserved(
    conn: &mut PgConnection,
    solution: Option<Uuid>,
    installs: &[(&str, Uuid)],
) -> ApiResult<()> {
    match live_reserved(conn, solution, installs).await? {
        Some(refusal) => Err(refusal),
        None => Ok(()),
    }
}

/// The `fleet_live_reserved` refusal [`check_live_reserved`] answers with, if any.
async fn live_reserved(
    conn: &mut PgConnection,
    solution: Option<Uuid>,
    installs: &[(&str, Uuid)],
) -> ApiResult<Option<ApiError>> {
    for &(field, install) in installs {
        if let Some(owner) = live_owner(conn, solution, install).await? {
            return Ok(Some(refused(
                codes::FLEET_LIVE_RESERVED,
                format!(
                    "{} is the live fleet of background {} (solution {}) — choose another \
                     fleet install",
                    owner.host, owner.background, owner.solution
                ),
                &[
                    ("field", field.to_owned()),
                    ("install", install.to_string()),
                    ("host", owner.host),
                    ("solution", owner.solution),
                    ("background", owner.background),
                ],
            )));
        }
    }
    Ok(None)
}

/// The refusal for live solution `solution` with no main fleet install: a live
/// solution has nowhere to run without one, and no forced promotion gives it one.
/// See ADR-082.
#[must_use]
pub fn fleet_missing(solution: &str) -> ApiError {
    refused(
        codes::FLEET_MISSING,
        format!(
            "the live solution {solution} names no main fleet install — choose one while it \
             is stopped"
        ),
        &[
            ("field", "main".to_owned()),
            ("solution", solution.to_owned()),
        ],
    )
}

/// The fleet installs `solution` (named `name`) goes live with, under [`lock`]:
/// those of the live solution it displaces (`displaced`, with its name), or for a
/// first live solution its own choice, which no forced promotion makes another
/// background's live fleet. Either way there must be a main install.
///
/// # Errors
///
/// `fleet_live_reserved` or `fleet_missing` (409), or a database error.
pub async fn live_fleet(
    conn: &mut PgConnection,
    solution: Uuid,
    name: &str,
    displaced: Option<(String, Option<Uuid>, Option<Uuid>)>,
) -> ApiResult<(Option<Uuid>, Option<Uuid>)> {
    if let Some((from, main, backup)) = displaced {
        if main.is_none() {
            return Err(fleet_missing(&from));
        }
        return Ok((main, backup));
    }
    let (main, backup): (Option<Uuid>, Option<Uuid>) = sqlx::query_as(
        "SELECT fleet_sw_instance_id, fleet_backup_sw_instance_id FROM solutions WHERE id = $1",
    )
    .bind(solution)
    .fetch_one(&mut *conn)
    .await?;
    check_live_reserved(conn, Some(solution), &fields(main, backup)).await?;
    if main.is_none() {
        return Err(fleet_missing(name));
    }
    Ok((main, backup))
}

/// `(field, install)` of a choice, as [`check_live_reserved`] reads it.
#[must_use]
pub fn fields(main: Option<Uuid>, backup: Option<Uuid>) -> Vec<(&'static str, Uuid)> {
    main.map(|m| ("main", m))
        .into_iter()
        .chain(backup.map(|b| ("backup", b)))
        .collect()
}

fn truncated(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// An undone pair and where its lease stood, as `sw_instances.fleet_pair_left` keeps it.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Left {
    pub(crate) pair_id: Uuid,
    ha_db: Option<String>,
    /// The install with the last records: whose host held the lease last, or that a person had
    /// go on in the place of the other one since. `None` with a generation = nobody can tell.
    pub(crate) holder: Option<Uuid>,
    pub(crate) generation: i64,
    standby_db: String,
    lease_db: String,
    lease_timeline: Option<i64>,
    /// Whether the fleet of the install this is noted on drove since without this lease.
    #[serde(default)]
    started: bool,
    /// Whether a person had it go on in the place of the other one, or start beside it while that
    /// one ran.
    #[serde(default)]
    pub(crate) asked: bool,
}

impl Left {
    /// Reads the column; `None` for an install no undone pair names.
    pub(crate) fn read(column: Option<&serde_json::Value>) -> Option<Self> {
        serde_json::from_value(column?.clone()).ok()
    }

    /// Notes on fleet `install`, on which this is noted, that it is started and drives without
    /// this pair's lease. `on_a_word` = a person had it go on in the place of the other one, so
    /// the last records of the two are with it from now on. `own_way` = the other one runs, and
    /// each has records of its own.
    ///
    /// # Errors
    ///
    /// A database error.
    pub(crate) async fn drives_since(
        &self,
        pool: &sqlx::PgPool,
        install: Uuid,
        on_a_word: bool,
        own_way: bool,
    ) -> Result<(), sqlx::Error> {
        let of_the_two = if on_a_word {
            serde_json::json!({
                "holder": install,
                "generation": self.generation + 1,
                "standby_db": StandbyDb::Unknown.as_str(),
                "lease_db": LeaseDb::Pending { retaken: false }.columns().0,
                "lease_timeline": null,
            })
        } else {
            serde_json::json!({})
        };
        let mut of_this_one = serde_json::json!({ "started": true });
        if on_a_word || own_way {
            of_this_one["asked"] = true.into();
        }
        sqlx::query(
            "UPDATE sw_instances
                SET fleet_pair_left = fleet_pair_left || $3
                                      || CASE id WHEN $2 THEN $4 ELSE '{}'::jsonb END
              WHERE fleet_pair_left->>'pair_id' = $1",
        )
        .bind(self.pair_id.to_string())
        .bind(install)
        .bind(of_the_two)
        .bind(of_this_one)
        .execute(pool)
        .await?;
        Ok(())
    }

    /// Where the lease stands for the two that make the pair again, by which of them drove since
    /// without it (`started`). Fleets on one database have the same records.
    ///
    /// What each was last given does not tell: one turned off was given it while the two were a
    /// pair, and may not have run since. Once both drove nobody can tell whose records are the
    /// later ones: the pair then has a generation and no holder. The witness gives such a lease
    /// to the main first, as it does a new pair's.
    fn carried_on(self, started: &[Uuid]) -> Self {
        if self.ha_db.as_deref() != Some(HaDb::Replicated.as_str()) || started.is_empty() {
            return self;
        }
        let standby_db = StandbyDb::Unknown.as_str().to_owned();
        let holder = match started {
            [alone] => Some(*alone),
            _ => None,
        };
        if holder.is_some() && holder == self.holder {
            return Self { standby_db, ..self };
        }
        // Not promoted by the lease: nothing is rewound onto its database on its own.
        let (lease_db, lease_timeline) = LeaseDb::Pending { retaken: false }.columns();
        Self {
            holder,
            generation: self.generation + 1,
            standby_db,
            lease_db: lease_db.to_owned(),
            lease_timeline,
            ..self
        }
    }
}

/// The pair two installs were before.
struct Before {
    id: Uuid,
    settings: PairSettings,
    lease: Option<Left>,
}

/// What the two installs were last given of a pair they were before, and where its lease
/// stood. Of one that was told since to run alone and one still on the pair's settings, the
/// latter's settings.
async fn known_before(
    conn: &mut PgConnection,
    main: Uuid,
    backup: Uuid,
) -> ApiResult<Option<Before>> {
    let mut sent = [(main, None), (backup, None)];
    let mut lefts = Vec::new();
    for (install, sent) in &mut sent {
        let (given, left): (Option<serde_json::Value>, Option<serde_json::Value>) = sqlx::query_as(
            "SELECT fleet_pair_sent, fleet_pair_left FROM sw_instances WHERE id = $1",
        )
        .bind(*install)
        .fetch_one(&mut *conn)
        .await?;
        *sent = Sent::read(given.as_ref());
        lefts.extend(Left::read(left.as_ref()).map(|left| (*install, left)));
    }
    let given: Vec<(Uuid, PairSettings)> = sent
        .iter()
        .zip([backup, main])
        .filter_map(|((_, sent), other)| sent.filter(|sent| sent.other() == Some(other)))
        .filter_map(|sent| Some((sent.pair_id()?, sent.named())))
        .collect();
    let on = given.iter().find(|(_, s)| s.ha != HaMode::Off);
    let Some((pair, settings)) = on.or(given.first()).copied() else {
        return Ok(None);
    };
    let taken: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM fleet_pairs WHERE id = $1)")
        .bind(pair)
        .fetch_one(conn)
        .await?;
    if taken {
        return Ok(None);
    }
    lefts.retain(|(_, left)| left.pair_id == pair);
    let started: Vec<Uuid> = lefts
        .iter()
        .filter(|(_, left)| left.started)
        .map(|(install, _)| *install)
        .collect();
    let lease = lefts
        .into_iter()
        .next()
        .map(|(_, left)| left.carried_on(&started));
    Ok(Some(Before {
        id: pair,
        settings,
        lease,
    }))
}

/// Inserts the pair named after its two hosts, with a short suffix when that name
/// is taken. The main is host A and takes the first lease of a pair that never was.
///
/// Two that were a pair before are that pair again: under a new id and without its settings
/// both fleets would go on asking for the lease of one that is gone, and stand by for good.
/// Its lease goes on too: as a first one it would pass to the main, whatever its database
/// has missed.
async fn make_pair(
    conn: &mut PgConnection,
    main: Uuid,
    backup: Uuid,
    main_host: &str,
    backup_host: &str,
) -> ApiResult<()> {
    let before = known_before(&mut *conn, main, backup).await?;
    let settings = before.as_ref().map(|before| before.settings);
    let lease = before.as_ref().and_then(|before| before.lease.clone());
    let holder_host = lease.as_ref().and_then(|lease| lease.holder).map(|holder| {
        if holder == main {
            main_host
        } else {
            backup_host
        }
    });
    let lease_ttl_secs = settings.and_then(|s| i32::try_from(s.lease_ttl_secs).ok());
    let base = format!("{main_host}/{backup_host}");
    for attempt in 0..3 {
        let name = if attempt == 0 {
            truncated(&base, PAIR_NAME_MAX)
        } else {
            let suffix = Uuid::new_v4().simple().to_string();
            format!(
                "{}-{}",
                truncated(&base, PAIR_NAME_MAX - 9),
                truncated(&suffix, 8)
            )
        };
        let made: Option<Uuid> = sqlx::query_scalar(
            "INSERT INTO fleet_pairs (name, main_host, backup_host, main_install_id,
                                      backup_install_id, id, ha, ha_db, lease_ttl_secs,
                                      holder_host, generation, standby_db, lease_db,
                                      lease_timeline)
             VALUES ($1, $2, $3, $4, $5, COALESCE($6, gen_random_uuid()), $7, $8, $9,
                     $10, COALESCE($11, 0), COALESCE($12, 'unknown'), COALESCE($13, 'pending'),
                     $14)
             ON CONFLICT (name) DO NOTHING
             RETURNING id",
        )
        .bind(&name)
        .bind(main_host)
        .bind(backup_host)
        .bind(main)
        .bind(backup)
        .bind(before.as_ref().map(|before| before.id))
        .bind(settings.map(|s| s.ha.as_str()))
        .bind(settings.map(|s| s.ha_db.as_str()))
        .bind(lease_ttl_secs)
        .bind(holder_host)
        .bind(lease.as_ref().map(|lease| lease.generation))
        .bind(lease.as_ref().map(|lease| lease.standby_db.as_str()))
        .bind(lease.as_ref().map(|lease| lease.lease_db.as_str()))
        .bind(lease.as_ref().and_then(|lease| lease.lease_timeline))
        .fetch_optional(&mut *conn)
        .await?;
        if let Some(id) = made {
            tracing::info!(pair = %id, %name, "fleet pair made from a solution's installs");
            return Ok(());
        }
    }
    Err(ApiError::coded(
        axum::http::StatusCode::CONFLICT,
        codes::FLEET_PAIR_UNNAMEABLE,
        [
            ("main", main_host.to_owned()),
            ("backup", backup_host.to_owned()),
        ],
        format!(
            "cannot name a pair for {main_host} and {backup_host} — rename one of the pairs so named"
        ),
    ))
}

/// Why solution `solution` cannot start on its fleet now, as the 409 to answer
/// with: one of its installs is another solution's live fleet, or, for a solution
/// that is not live, an install at the same host and port is — a draft that named
/// it before it went live does not simulate there — or [`serving_elsewhere`].
///
/// # Errors
///
/// A database error.
pub async fn start_refusal(
    conn: &mut PgConnection,
    solution: Uuid,
    main: Option<Uuid>,
    backup: Option<Uuid>,
    server_fleet: Option<&str>,
) -> ApiResult<Option<ApiError>> {
    // A solution that is not live is kept off every install at the address a
    // live fleet is reached at: it would simulate where real robots connect. A
    // live one is kept off only by the installs named, since one fleet process
    // may stand in for several backgrounds' live fleets in turn (a development
    // host does); that two never run on it at once is [`serving_elsewhere`]'s.
    let live: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM solutions WHERE id = $1 AND lifecycle = 'live')",
    )
    .bind(solution)
    .fetch_one(&mut *conn)
    .await?;
    let mut chosen = fields(main, backup);
    if !live {
        let named = chosen.clone();
        for (field, install) in named {
            let (same, _) = one_fleet_with(&mut *conn, &[install], None).await?;
            chosen.extend(
                same.into_iter()
                    .filter(|s| *s != install)
                    .map(|s| (field, s)),
            );
        }
    }
    if let Some(reserved) = live_reserved(conn, Some(solution), &chosen).await? {
        return Ok(Some(reserved));
    }
    if let (None, Some(url)) = (main, server_fleet) {
        let reached: Vec<(&str, Uuid)> = installs_at(conn, url)
            .await?
            .into_iter()
            .map(|install| ("main", install))
            .collect();
        if let Some(reserved) = live_reserved(conn, Some(solution), &reached).await? {
            return Ok(Some(reserved));
        }
    }
    serving_elsewhere(conn, solution, main, backup, server_fleet).await
}

/// The installs whose fleet `url` reaches: their gRPC address, as a start would
/// dial it, at the same host and port as any address of the list `url`.
async fn installs_at(conn: &mut PgConnection, url: &str) -> ApiResult<Vec<Uuid>> {
    let at = reached_by(url);
    let installs: Vec<(Uuid, Option<String>, Option<String>)> =
        sqlx::query_as("SELECT id, host_address, service_url FROM sw_instances")
            .fetch_all(conn)
            .await?;
    Ok(installs
        .into_iter()
        .filter(|(_, host, service)| {
            crate::fleet_client::install_url(
                host.as_deref(),
                service.as_deref(),
                false,
                crate::fleet_client::DEFAULT_FLEET_GRPC_PORT,
            )
            .is_some_and(|install| at.contains(&reached_at(&install)))
        })
        .map(|(id, _, _)| id)
        .collect())
}

/// The installs whose fleet is the one `installs` reach, and whether the
/// server's fleet address `server_fleet` reaches it too: `installs` and every
/// other install whose gRPC address, as a start would dial it, is at the same
/// host and port. Two installs written for one fleet process are one fleet;
/// judged by id, a solution on each would run on it at once.
async fn one_fleet_with(
    conn: &mut PgConnection,
    installs: &[Uuid],
    server_fleet: Option<&str>,
) -> ApiResult<(Vec<Uuid>, bool)> {
    let rows: Vec<(Uuid, Option<String>, Option<String>)> =
        sqlx::query_as("SELECT id, host_address, service_url FROM sw_instances")
            .fetch_all(conn)
            .await?;
    let at = |host: &Option<String>, service: &Option<String>| {
        crate::fleet_client::install_url(
            host.as_deref(),
            service.as_deref(),
            false,
            crate::fleet_client::DEFAULT_FLEET_GRPC_PORT,
        )
        .map(|url| reached_at(&url))
    };
    let places: HashSet<String> = rows
        .iter()
        .filter(|(id, _, _)| installs.contains(id))
        .filter_map(|(_, host, service)| at(host, service))
        .collect();
    let same = rows
        .iter()
        .filter(|(id, host, service)| {
            installs.contains(id) || at(host, service).is_some_and(|place| places.contains(&place))
        })
        .map(|(id, _, _)| *id)
        .collect();
    let server = server_fleet.is_some_and(|url| !reached_by(url).is_disjoint(&places));
    Ok((same, server))
}

/// The `host:port`s a fleet address reaches: one per URL of the list, split as
/// a connection splits it — a redundant pair is two addresses, either the fleet.
fn reached_by(list: &str) -> HashSet<String> {
    probe_tls::grpc::addresses(list).map(reached_at).collect()
}

/// The `host:port` a gRPC URL reaches: the scheme and any path dropped, the host
/// lowercased, the fleet's default port where the URL names none. Two names for
/// one host (`localhost` and `127.0.0.1`) still read as two hosts.
fn reached_at(url: &str) -> String {
    let url = url.trim();
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = rest
        .split('/')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let has_port = authority
        .rsplit_once(':')
        .is_some_and(|(_, port)| !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()));
    if has_port {
        authority
    } else {
        format!(
            "{authority}:{}",
            crate::fleet_client::DEFAULT_FLEET_GRPC_PORT
        )
    }
}

/// Why solution `solution` cannot start now, as the 409 to answer with: another
/// running or stopping solution uses its fleet — one of its installs, an install
/// at the same host and port, or, when the server's fleet address is there too,
/// no install at all — or, naming none, the fleet at the server's address
/// (`fleet_serving` — `install` empty for that fleet, `stopping` when the other
/// is still stopping). That fleet serves the solutions that name no install and
/// those on an install it reaches. `server_fleet` is the server's configured
/// fleet address; without one, the solutions that name no install share nothing.
///
/// # Errors
///
/// A database error.
pub async fn serving_elsewhere(
    conn: &mut PgConnection,
    solution: Uuid,
    main: Option<Uuid>,
    backup: Option<Uuid>,
    server_fleet: Option<&str>,
) -> ApiResult<Option<ApiError>> {
    let busy: Option<(Option<Uuid>, String, String, String)> = if let Some(main) = main {
        let chosen: Vec<Uuid> = std::iter::once(main).chain(backup).collect();
        let (installs, server_too) = one_fleet_with(&mut *conn, &chosen, server_fleet).await?;
        sqlx::query_as(
            "SELECT * FROM (
                SELECT i.id, i.host_name, s.name, s.state FROM solutions s
                  JOIN sw_instances i
                    ON i.id IN (s.fleet_sw_instance_id, s.fleet_backup_sw_instance_id)
                   AND i.id = ANY($2)
                 WHERE s.id <> $1 AND (s.state LIKE 'Running%' OR s.state = 'Stopping')
                UNION ALL
                SELECT NULL::uuid, 'the fleet at the server''s address', s.name, s.state
                  FROM solutions s
                 WHERE $3 AND s.id <> $1 AND s.fleet_sw_instance_id IS NULL
                   AND (s.state LIKE 'Running%' OR s.state = 'Stopping')
             ) busy
             ORDER BY name
             LIMIT 1",
        )
        .bind(solution)
        .bind(&installs)
        .bind(server_too)
        .fetch_optional(conn)
        .await?
    } else if let Some(url) = server_fleet {
        let reached = installs_at(&mut *conn, url).await?;
        sqlx::query_as(
            "SELECT NULL::uuid, 'the fleet at the server''s address', s.name, s.state FROM solutions s
              WHERE s.id <> $1
                AND (s.fleet_sw_instance_id IS NULL
                     OR s.fleet_sw_instance_id = ANY($2)
                     OR s.fleet_backup_sw_instance_id = ANY($2))
                AND (s.state LIKE 'Running%' OR s.state = 'Stopping')
              ORDER BY s.name
              LIMIT 1",
        )
        .bind(solution)
        .bind(&reached)
        .fetch_optional(conn)
        .await?
    } else {
        None
    };
    Ok(busy.map(|(install, host, other, state)| {
        let fleet = if install.is_some() {
            format!("fleet {host}")
        } else {
            host.clone()
        };
        let stopping = state == "Stopping";
        let message = if stopping {
            format!(
                "{fleet} is serving solution {other} — it is still stopping; its fleet has not \
                 let it go"
            )
        } else {
            format!("{fleet} is serving solution {other}")
        };
        refused(
            codes::FLEET_SERVING,
            message,
            &[
                (
                    "install",
                    install.map(|i| i.to_string()).unwrap_or_default(),
                ),
                (
                    "host",
                    if install.is_some() {
                        host
                    } else {
                        String::new()
                    },
                ),
                ("solution", other),
                ("stopping", stopping.to_string()),
            ],
        )
    }))
}
