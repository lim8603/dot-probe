//! Telling each host of a fleet pair where its ledger database and the other host's are.
//! See ADR-081 D9.
//!
//! A pair that keeps a database per host needs, after a failover, the old primary rewound
//! onto the new one as its standby. That happens when this server may be down, so the
//! host's agent does it on its own: this server only hands it the role (its own database,
//! the other host's, and how to stop, start, rewind and copy its own) and the agent keeps
//! it. Host A's role is `local = a, peer = b`; host B's is the mirror. A role the agent
//! has not accepted is sent again every round until it is.

use std::time::Duration;

use probe_proto::agent as pb;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::entities::sw_operations::connect_to;

/// How long one agent may take to answer, past the connect timeout.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(10);

/// One push at a time: two pushes racing to the same agent could leave it holding the
/// older role while the row records the newer one as taken.
static PUSHING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// How a host's database is stopped, started, rewound and copied.
///
/// Each command is a program and its arguments; empty takes the agent's default
/// (`pg_ctl`, `pg_rewind`, `pg_basebackup` from `bin_dir`). The agent fills in
/// `{data_dir}`, `{peer_url}` and `{bin_dir}`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct DatabaseControl {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stop: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub start: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rewind: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub basebackup: Vec<String>,
    /// Empty: the database's own `data_directory`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub data_dir: String,
    /// Empty: found on PATH.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub bin_dir: String,
}

/// One host's ledger database, as stored in `fleet_pairs.main_db` / `backup_db`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct HostDatabase {
    /// A `postgres://` or `postgresql://` URL with an account that may run
    /// `pg_rewind` against it, as the other host reaches it.
    pub url: String,
    #[serde(default)]
    pub control: DatabaseControl,
}

/// What one host's agent holds, as stored in `fleet_pairs.db_*_taken`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Role {
    pub local_url: String,
    pub peer_url: String,
    pub control: DatabaseControl,
}

/// The role a host should hold given its own database and the other host's; `None` =
/// no role (neither is set).
///
/// # Errors
///
/// A reason when only one of the two is set: a role without the other database cannot
/// rewind anything, so none is sent.
pub fn role_for(
    own: Option<&HostDatabase>,
    other: Option<&HostDatabase>,
) -> Result<Option<Role>, String> {
    match (own, other) {
        (Some(own), Some(other)) => Ok(Some(Role {
            local_url: own.url.clone(),
            peer_url: other.url.clone(),
            control: own.control.clone(),
        })),
        (None, None) => Ok(None),
        (Some(_), None) => Err("the other host's database is not set".to_owned()),
        (None, Some(_)) => Err("this host's database is not set".to_owned()),
    }
}

/// Whether `url` names a `PostgreSQL` database by URL (not a key/value conninfo string).
#[must_use]
pub fn is_postgres_url(url: &str) -> bool {
    ["postgres://", "postgresql://"]
        .iter()
        .any(|scheme| url.len() > scheme.len() && url.starts_with(scheme))
}

/// `url` with its password shown as `***`, both in the user info and in a
/// `password=` query parameter.
#[must_use]
pub fn mask_password(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_owned();
    };
    let (before_query, query) = match rest.split_once('?') {
        Some((b, q)) => (b, Some(q)),
        None => (rest, None),
    };
    // The last `@` ends the user info: an unencoded `@` in a password stays hidden.
    let authority_and_path = match before_query.rsplit_once('@') {
        Some((info, host)) => match info.split_once(':') {
            Some((user, _)) => format!("{user}:***@{host}"),
            None => format!("{info}@{host}"),
        },
        None => before_query.to_owned(),
    };
    let mut out = format!("{scheme}://{authority_and_path}");
    if let Some(query) = query {
        let params: Vec<String> = query
            .split('&')
            .map(|p| match p.split_once('=') {
                Some((k, _)) if k.eq_ignore_ascii_case("password") => format!("{k}=***"),
                _ => p.to_owned(),
            })
            .collect();
        out.push('?');
        out.push_str(&params.join("&"));
    }
    out
}

/// A pair's databases and what each host's agent took, as the push sees them.
#[derive(Debug, sqlx::FromRow)]
struct PairRow {
    id: Uuid,
    name: String,
    main_host: String,
    backup_host: String,
    main_db: Option<serde_json::Value>,
    backup_db: Option<serde_json::Value>,
    main_db_taken: Option<serde_json::Value>,
    backup_db_taken: Option<serde_json::Value>,
    main_db_error: Option<String>,
    backup_db_error: Option<String>,
}

/// Reads a stored database setting; an unreadable one counts as not set.
#[must_use]
pub fn parse_database(value: Option<&serde_json::Value>) -> Option<HostDatabase> {
    value.and_then(|v| serde_json::from_value(v.clone()).ok())
}

/// Reads a stored taken role; an unreadable one counts as none.
#[must_use]
pub fn parse_role(value: Option<&serde_json::Value>) -> Option<Role> {
    value.and_then(|v| serde_json::from_value(v.clone()).ok())
}

/// The agent kept for `host_name`: address and owner token, the one seen last.
async fn agent_for(
    pool: &PgPool,
    host_name: &str,
) -> Result<Option<(String, Option<String>)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT host_address, agent_owner_token FROM sw_instances
          WHERE agent_id IS NOT NULL AND host_address IS NOT NULL
            AND lower(host_name) = lower($1)
          ORDER BY last_seen_at DESC NULLS LAST, created_at DESC
          LIMIT 1",
    )
    .bind(host_name)
    .fetch_optional(pool)
    .await
}

/// Sends `role` (`None` ends the agent's role); `Err` = not taken, with why.
async fn send_role(address: &str, token: Option<&str>, role: Option<&Role>) -> Result<(), String> {
    let mut client = connect_to(address, token)
        .await
        .ok_or_else(|| "the agent cannot be reached".to_owned())?;
    let request = pb::DatabaseRoleRequest {
        envelope: None,
        local_url: role.map(|r| r.local_url.clone()).unwrap_or_default(),
        peer_url: role.map(|r| r.peer_url.clone()).unwrap_or_default(),
        control: role.map(|r| pb::DatabaseControl {
            stop: r.control.stop.clone(),
            start: r.control.start.clone(),
            rewind: r.control.rewind.clone(),
            basebackup: r.control.basebackup.clone(),
            data_dir: r.control.data_dir.clone(),
            bin_dir: r.control.bin_dir.clone(),
        }),
    };
    let reply = tokio::time::timeout(ANSWER_TIMEOUT, client.set_database_role(request))
        .await
        .map_err(|_| "the agent did not answer in time".to_owned())?
        .map_err(|e| e.message().to_owned())?
        .into_inner();
    if reply.ok { Ok(()) } else { Err(reply.reason) }
}

/// One host of a pair. Column names are built from it, never from input.
#[derive(Clone, Copy)]
enum Side {
    Main,
    Backup,
}

impl Side {
    fn column_prefix(self) -> &'static str {
        match self {
            Side::Main => "main",
            Side::Backup => "backup",
        }
    }
}

/// Records what one host came to: `Ok` = the agent took this role (`None` = ended its
/// role), `Err` = why not. Skipped when the pair's databases changed since the role was
/// worked out: the next push sends the new one.
async fn record(
    pool: &PgPool,
    pair: &PairRow,
    side: Side,
    outcome: Result<Option<&Role>, &str>,
) -> Result<(), sqlx::Error> {
    let s = side.column_prefix();
    let sql = format!(
        "UPDATE fleet_pairs
            SET {s}_db_taken = CASE WHEN $4 THEN $5 ELSE {s}_db_taken END, {s}_db_error = $6
          WHERE id = $1 AND main_db IS NOT DISTINCT FROM $2 AND backup_db IS NOT DISTINCT FROM $3"
    );
    sqlx::query(&sql)
        .bind(pair.id)
        .bind(&pair.main_db)
        .bind(&pair.backup_db)
        .bind(outcome.is_ok())
        .bind(
            outcome
                .ok()
                .flatten()
                .map(|r| serde_json::to_value(r).unwrap_or_default()),
        )
        .bind(outcome.err())
        .execute(pool)
        .await?;
    Ok(())
}

/// Brings one host of `pair` to its role.
async fn push_side(pool: &PgPool, pair: &PairRow, side: Side) -> Result<(), sqlx::Error> {
    let (a, b) = (
        parse_database(pair.main_db.as_ref()),
        parse_database(pair.backup_db.as_ref()),
    );
    let (host, wanted, taken, error) = match side {
        Side::Main => (
            &pair.main_host,
            role_for(a.as_ref(), b.as_ref()),
            &pair.main_db_taken,
            &pair.main_db_error,
        ),
        Side::Backup => (
            &pair.backup_host,
            role_for(b.as_ref(), a.as_ref()),
            &pair.backup_db_taken,
            &pair.backup_db_error,
        ),
    };
    let role = match wanted {
        Ok(role) => role,
        Err(reason) => {
            if error.as_deref() != Some(reason.as_str()) {
                record(pool, pair, side, Err(&reason)).await?;
            }
            return Ok(());
        }
    };
    if error.is_none() && parse_role(taken.as_ref()) == role {
        return Ok(());
    }
    let outcome = match agent_for(pool, host).await? {
        None => Err(format!("no agent is kept for host {host}")),
        Some((address, owner)) => send_role(&address, owner.as_deref(), role.as_ref()).await,
    };
    match outcome {
        Ok(()) => record(pool, pair, side, Ok(role.as_ref())).await,
        Err(reason) => {
            if error.as_deref() != Some(reason.as_str()) {
                tracing::warn!(pair = %pair.name, %host, %reason, "the host did not take its database role");
            }
            record(pool, pair, side, Err(&reason)).await
        }
    }
}

async fn push(pool: &PgPool, only: Option<Uuid>) -> Result<(), sqlx::Error> {
    let _one_at_a_time = PUSHING.lock().await;
    let pairs: Vec<PairRow> = sqlx::query_as(
        "SELECT id, name, main_host, backup_host, main_db, backup_db, main_db_taken, backup_db_taken,
                main_db_error, backup_db_error
           FROM fleet_pairs
          WHERE ($1::uuid IS NULL OR id = $1)
            AND (main_db IS NOT NULL OR backup_db IS NOT NULL
                 OR main_db_taken IS NOT NULL OR backup_db_taken IS NOT NULL
                 OR main_db_error IS NOT NULL OR backup_db_error IS NOT NULL)",
    )
    .bind(only)
    .fetch_all(pool)
    .await?;
    for pair in &pairs {
        let (a, b) = tokio::join!(
            push_side(pool, pair, Side::Main),
            push_side(pool, pair, Side::Backup)
        );
        a?;
        b?;
    }
    Ok(())
}

/// Sends each host of every pair the database role it has not taken yet.
///
/// # Errors
///
/// Database errors only; an agent's refusal is recorded on the pair.
pub async fn push_all(pool: &PgPool) -> Result<(), sqlx::Error> {
    push(pool, None).await
}

/// [`push_all`] for one pair.
///
/// # Errors
///
/// Database errors only.
pub async fn push_pair(pool: &PgPool, id: Uuid) -> Result<(), sqlx::Error> {
    push(pool, Some(id)).await
}

#[cfg(test)]
mod tests {
    use super::{DatabaseControl, HostDatabase, is_postgres_url, mask_password, role_for};

    fn db(url: &str, data_dir: &str) -> HostDatabase {
        HostDatabase {
            url: url.to_owned(),
            control: DatabaseControl {
                data_dir: data_dir.to_owned(),
                ..DatabaseControl::default()
            },
        }
    }

    #[test]
    fn each_host_holds_its_own_database_as_local_and_the_other_as_peer() {
        let (a, b) = (db("postgres://a", "/a"), db("postgres://b", "/b"));
        let ra = role_for(Some(&a), Some(&b)).unwrap().unwrap();
        assert_eq!(
            (ra.local_url.as_str(), ra.peer_url.as_str()),
            ("postgres://a", "postgres://b")
        );
        assert_eq!(ra.control.data_dir, "/a", "a host's own control");
        assert_eq!(role_for(None, None).unwrap(), None);
        assert!(role_for(Some(&a), None).is_err());
        assert!(role_for(None, Some(&b)).is_err());
    }

    #[test]
    fn the_password_is_masked_in_user_info_and_query() {
        assert_eq!(
            mask_password("postgres://probe:secret@db-a:5432/fleet"),
            "postgres://probe:***@db-a:5432/fleet"
        );
        assert_eq!(
            mask_password("postgresql://probe:p@ss@db-a/fleet?sslmode=require"),
            "postgresql://probe:***@db-a/fleet?sslmode=require"
        );
        assert_eq!(
            mask_password("postgres://db-a/fleet?user=probe&password=secret"),
            "postgres://db-a/fleet?user=probe&password=***"
        );
        assert_eq!(
            mask_password("postgres://probe@db-a/fleet"),
            "postgres://probe@db-a/fleet"
        );
    }

    #[test]
    fn only_postgres_urls_pass() {
        assert!(is_postgres_url("postgres://h/db"));
        assert!(is_postgres_url("postgresql://h/db"));
        assert!(!is_postgres_url("host=h dbname=db"));
        assert!(!is_postgres_url("mysql://h/db"));
        assert!(!is_postgres_url("postgres://"));
    }
}
