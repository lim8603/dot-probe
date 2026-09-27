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
//! - a pair is not made from an install another solution runs on alone.
//!
//! A pair made from installs that no solution names any more is removed, unless a
//! fleet still holds its lease.
//!
//! One fleet serves one solution at a time, so a start is refused while another
//! running or stopping solution uses the same install. Solutions that name no
//! install share the default fleet (`FLEET_GRPC_URL`) and follow the same rule
//! when it is configured.
//!
//! Saves, starts and pair removals take [`lock`] first: without it two concurrent
//! saves could each pass a rule the other breaks.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};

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

/// Removes pairs made from installs that no solution names as a pair, unless a
/// fleet holds the lease. Pairs made through the pair API are left alone.
///
/// # Errors
///
/// A database error.
pub async fn prune(conn: &mut PgConnection) -> ApiResult<()> {
    sqlx::query(
        "DELETE FROM fleet_pairs p
          WHERE p.main_install_id IS NOT NULL AND p.holder_epoch IS NULL
            AND NOT EXISTS (
                SELECT 1 FROM solutions s
                 WHERE s.fleet_sw_instance_id IN (p.main_install_id, p.backup_install_id)
                   AND s.fleet_backup_sw_instance_id IN (p.main_install_id, p.backup_install_id))",
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// The pair an install belongs to, as a refusal words it.
#[derive(sqlx::FromRow)]
struct Membership {
    pair: String,
    is_main: bool,
    held: bool,
    other_host: String,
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
                p.holder_epoch IS NOT NULL AS held, o.host_name AS other_host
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
        .ok_or_else(|| ApiError::Validation(format!("{install} is not a software instance")))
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
    Err(ApiError::Conflict(format!(
        "{host} is the redundancy {} of pair {} — {redo}, or stop using it there first{}",
        member.role(),
        member.pair,
        member.lease_note()
    )))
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
        return Err(ApiError::Conflict(format!(
            "{main_host} and {backup_host} are pair {pair}, and the pair's main is \
             {backup_host} — choose it as the main"
        )));
    }
    for (install, host) in [(main, &main_host), (backup, &backup_host)] {
        if let Some(member) = membership(conn, install).await? {
            return Err(ApiError::Conflict(format!(
                "{host} is the redundancy {} of pair {} with {} — a fleet install belongs to one \
                 pair{}",
                member.role(),
                member.pair,
                member.other_host,
                member.lease_note()
            )));
        }
    }
    let alone: Option<(String, String)> = sqlx::query_as(
        "SELECT i.host_name, s.name FROM solutions s
           JOIN sw_instances i ON i.id = s.fleet_sw_instance_id
          WHERE s.id <> $1 AND s.fleet_backup_sw_instance_id IS NULL
            AND s.fleet_sw_instance_id IN ($2, $3)
          ORDER BY s.name
          LIMIT 1",
    )
    .bind(solution)
    .bind(main)
    .bind(backup)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some((host, other)) = alone {
        return Err(ApiError::Conflict(format!(
            "{host} is the fleet of solution {other}, which runs on it without redundancy — a \
             pair cannot be made from it; turn redundancy on there or choose another install"
        )));
    }
    if main_host == backup_host {
        return Err(ApiError::Conflict(format!(
            "both fleet installs are on host {main_host} — a redundant pair needs two hosts"
        )));
    }
    make_pair(conn, main, backup, &main_host, &backup_host).await
}

fn truncated(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// Inserts the pair named after its two hosts, with a short suffix when that name
/// is taken. The main is host A and takes the first lease.
async fn make_pair(
    conn: &mut PgConnection,
    main: Uuid,
    backup: Uuid,
    main_host: &str,
    backup_host: &str,
) -> ApiResult<()> {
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
            "INSERT INTO fleet_pairs (name, main_host, backup_host, main_install_id, backup_install_id)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (name) DO NOTHING
             RETURNING id",
        )
        .bind(&name)
        .bind(main_host)
        .bind(backup_host)
        .bind(main)
        .bind(backup)
        .fetch_optional(&mut *conn)
        .await?;
        if let Some(id) = made {
            tracing::info!(pair = %id, %name, "fleet pair made from a solution's installs");
            return Ok(());
        }
    }
    Err(ApiError::Conflict(format!(
        "cannot name a pair for {main_host} and {backup_host} — rename one of the pairs so named"
    )))
}

/// Why solution `solution` cannot start now: another running or stopping solution
/// uses one of its fleet installs, or, naming none, the default fleet.
/// `default_fleet` says whether a default fleet is configured; without one, the
/// solutions that name no install share nothing.
///
/// # Errors
///
/// A database error.
pub async fn serving_elsewhere(
    conn: &mut PgConnection,
    solution: Uuid,
    main: Option<Uuid>,
    backup: Option<Uuid>,
    default_fleet: bool,
) -> ApiResult<Option<String>> {
    let busy: Option<(String, String, String)> = if let Some(main) = main {
        let installs: Vec<Uuid> = std::iter::once(main).chain(backup).collect();
        sqlx::query_as(
            "SELECT i.host_name, s.name, s.state FROM solutions s
               JOIN sw_instances i
                 ON i.id IN (s.fleet_sw_instance_id, s.fleet_backup_sw_instance_id)
                AND i.id = ANY($2)
              WHERE s.id <> $1 AND (s.state LIKE 'Running%' OR s.state = 'Stopping')
              ORDER BY s.name
              LIMIT 1",
        )
        .bind(solution)
        .bind(&installs)
        .fetch_optional(conn)
        .await?
    } else if default_fleet {
        sqlx::query_as(
            "SELECT 'the default fleet', s.name, s.state FROM solutions s
              WHERE s.id <> $1 AND s.fleet_sw_instance_id IS NULL
                AND (s.state LIKE 'Running%' OR s.state = 'Stopping')
              ORDER BY s.name
              LIMIT 1",
        )
        .bind(solution)
        .fetch_optional(conn)
        .await?
    } else {
        None
    };
    Ok(busy.map(|(fleet, other, state)| {
        let fleet = if main.is_some() {
            format!("fleet {fleet}")
        } else {
            fleet
        };
        if state == "Stopping" {
            format!(
                "{fleet} is serving solution {other} — it is still stopping; its fleet has not \
                 let it go"
            )
        } else {
            format!("{fleet} is serving solution {other}")
        }
    }))
}
