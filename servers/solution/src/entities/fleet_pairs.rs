//! `/fleet-pairs`: redundant fleet pairs this server witnesses. See ADR-081 D9.
//!
//! A pair names its two hosts; [`crate::fleet_witness`] refuses a lease to any
//! other host. Reads are open like the other master data; creating and removing
//! a pair, and setting its databases, is Administrator and above, as for putting
//! software on a host. A pair whose lease is held cannot be removed: its active
//! fleet would lose the lease and stop. A pair is also made when a solution is
//! saved with redundancy on ([`crate::solution_fleets`]); such a pair names its two
//! fleet installs and is not removed while a solution runs on it.
//!
//! A pair that keeps a database per host also names each host's database; the
//! hosts' agents are sent their roles ([`crate::fleet_pair_databases`]). Reads
//! show the URLs with the password masked.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, put};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::{AuthUser, require_sw_install};
use crate::error::{ApiError, ApiResult};
use crate::fleet_pair_databases::{
    HostDatabase, is_postgres_url, mask_password, parse_database, parse_role, push_pair, role_for,
};

/// A redundant fleet pair and where its lease stands.
#[derive(Debug, Serialize, ToSchema)]
pub struct FleetPair {
    pub id: Uuid,
    pub name: String,
    /// The two hosts, as each fleet names its own (`COMPUTERNAME` / `HOSTNAME`).
    pub main_host: String,
    pub backup_host: String,
    /// Whether a fleet of the pair holds the lease now.
    pub held: bool,
    /// The host holding it now or, when nobody does, the one that held it last.
    pub holder_host: Option<String>,
    /// How many times the lease has changed hands.
    pub generation: i64,
    /// How the holder last reported the other host's database: `unknown`,
    /// `synchronous` or `behind`. Only a synchronous standby takes over on its own.
    pub standby_db: String,
    /// Host A's ledger database and whether its agent holds the role.
    pub main_db: PairHostDatabase,
    /// Host B's, likewise.
    pub backup_db: PairHostDatabase,
    /// The fleet installs of a pair made by a solution save: A is the main, which
    /// takes the first lease. `None` for a pair made through this API. See ADR-082.
    pub main_install_id: Option<Uuid>,
    pub backup_install_id: Option<Uuid>,
    pub updated_at: DateTime<Utc>,
}

/// One host's ledger database in a pair, as a read shows it.
#[derive(Debug, Serialize, ToSchema)]
pub struct PairHostDatabase {
    /// The setting, the URL's password shown as `***`; `None` = not set.
    pub database: Option<HostDatabase>,
    /// The host's agent holds the role the current settings give. False while
    /// either host's database is not set.
    pub taken: bool,
    /// Why the role is not held: the agent's refusal, an unreachable agent, or a
    /// setting that is missing.
    pub error: Option<String>,
}

/// Body of a new pair.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateFleetPair {
    pub name: String,
    pub main_host: String,
    pub backup_host: String,
}

/// Body of `PUT /fleet-pairs/{id}/databases`: each host's ledger database.
///
/// Replaces both; an omitted host is cleared, and a host whose role was taken is
/// told to stop watching once neither is set. A URL sent back as a read shows it
/// (password `***`) keeps the stored password.
#[derive(Debug, Deserialize, ToSchema)]
pub struct SetPairDatabases {
    pub main: Option<HostDatabase>,
    pub backup: Option<HostDatabase>,
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/fleet-pairs", get(list).post(create))
        .route("/fleet-pairs/{id}", get(one).delete(remove))
        .route("/fleet-pairs/{id}/databases", put(set_databases))
}

const COLUMNS: &str = "id, name, main_host, backup_host, holder_epoch IS NOT NULL AS held, holder_host, \
                       generation, standby_db, main_db, backup_db, main_db_taken, backup_db_taken, main_db_error, \
                       backup_db_error, main_install_id, backup_install_id, updated_at";

#[derive(FromRow)]
struct Row {
    id: Uuid,
    name: String,
    main_host: String,
    backup_host: String,
    held: bool,
    holder_host: Option<String>,
    generation: i64,
    standby_db: String,
    main_db: Option<serde_json::Value>,
    backup_db: Option<serde_json::Value>,
    main_db_taken: Option<serde_json::Value>,
    backup_db_taken: Option<serde_json::Value>,
    main_db_error: Option<String>,
    backup_db_error: Option<String>,
    main_install_id: Option<Uuid>,
    backup_install_id: Option<Uuid>,
    updated_at: DateTime<Utc>,
}

fn masked(database: Option<HostDatabase>) -> Option<HostDatabase> {
    database.map(|d| HostDatabase {
        url: mask_password(&d.url),
        control: d.control,
    })
}

impl From<Row> for FleetPair {
    fn from(row: Row) -> Self {
        let (a, b) = (
            parse_database(row.main_db.as_ref()),
            parse_database(row.backup_db.as_ref()),
        );
        let taken = |own: Option<&HostDatabase>,
                     other: Option<&HostDatabase>,
                     taken: Option<&serde_json::Value>,
                     error: Option<&String>| {
            error.is_none()
                && role_for(own, other)
                    .ok()
                    .flatten()
                    .is_some_and(|role| parse_role(taken) == Some(role))
        };
        let main_db = PairHostDatabase {
            taken: taken(
                a.as_ref(),
                b.as_ref(),
                row.main_db_taken.as_ref(),
                row.main_db_error.as_ref(),
            ),
            database: masked(a.clone()),
            error: row.main_db_error,
        };
        let backup_db = PairHostDatabase {
            taken: taken(
                b.as_ref(),
                a.as_ref(),
                row.backup_db_taken.as_ref(),
                row.backup_db_error.as_ref(),
            ),
            database: masked(b),
            error: row.backup_db_error,
        };
        Self {
            id: row.id,
            name: row.name,
            main_host: row.main_host,
            backup_host: row.backup_host,
            held: row.held,
            holder_host: row.holder_host,
            generation: row.generation,
            standby_db: row.standby_db,
            main_db,
            backup_db,
            main_install_id: row.main_install_id,
            backup_install_id: row.backup_install_id,
            updated_at: row.updated_at,
        }
    }
}

async fn list(State(state): State<AppState>) -> ApiResult<Json<Vec<FleetPair>>> {
    let rows =
        sqlx::query_as::<_, Row>(&format!("SELECT {COLUMNS} FROM fleet_pairs ORDER BY name"))
            .fetch_all(&state.pool)
            .await?;
    Ok(Json(rows.into_iter().map(FleetPair::from).collect()))
}

async fn fetch(pool: &sqlx::PgPool, id: Uuid) -> ApiResult<FleetPair> {
    sqlx::query_as::<_, Row>(&format!("SELECT {COLUMNS} FROM fleet_pairs WHERE id = $1"))
        .bind(id)
        .fetch_optional(pool)
        .await?
        .map(FleetPair::from)
        .ok_or(ApiError::NotFound)
}

async fn one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Json<FleetPair>> {
    Ok(Json(fetch(&state.pool, id).await?))
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<CreateFleetPair>,
) -> ApiResult<(StatusCode, Json<FleetPair>)> {
    require_sw_install(&user)?;
    let (name, main_host, backup_host) = (
        body.name.trim(),
        body.main_host.trim(),
        body.backup_host.trim(),
    );
    if name.is_empty() || main_host.is_empty() || backup_host.is_empty() {
        return Err(ApiError::Validation(
            "name, main_host and backup_host are required".to_owned(),
        ));
    }
    if main_host == backup_host {
        return Err(ApiError::Validation(
            "a pair needs two different hosts".to_owned(),
        ));
    }
    let row = sqlx::query_as::<_, Row>(&format!(
        "INSERT INTO fleet_pairs (name, main_host, backup_host) VALUES ($1, $2, $3) RETURNING {COLUMNS}"
    ))
    .bind(name)
    .bind(main_host)
    .bind(backup_host)
    .fetch_one(&state.pool)
    .await?;
    Ok((StatusCode::CREATED, Json(row.into())))
}

/// A host's new database setting, validated; a masked URL that matches the stored
/// one's mask takes the stored URL back.
fn incoming(
    host: &str,
    new: Option<HostDatabase>,
    stored: Option<&serde_json::Value>,
) -> ApiResult<Option<serde_json::Value>> {
    let Some(mut new) = new else {
        return Ok(None);
    };
    let trimmed = new.url.trim().to_owned();
    new.url = trimmed;
    if let Some(stored) = parse_database(stored)
        && new.url != stored.url
        && new.url == mask_password(&stored.url)
    {
        new.url = stored.url;
    }
    if !is_postgres_url(&new.url) {
        return Err(ApiError::Validation(format!(
            "the {host} host's database URL must start with postgres:// or postgresql://"
        )));
    }
    Ok(Some(serde_json::to_value(new).map_err(|e| {
        ApiError::Internal(format!("cannot store the database setting: {e}"))
    })?))
}

/// Sets both hosts' databases and sends the hosts their roles before answering, so
/// the reply says whether each agent took its role. A role not taken is sent again
/// every round.
async fn set_databases(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<SetPairDatabases>,
) -> ApiResult<Json<FleetPair>> {
    require_sw_install(&user)?;
    let stored: Option<(Option<serde_json::Value>, Option<serde_json::Value>)> =
        sqlx::query_as("SELECT main_db, backup_db FROM fleet_pairs WHERE id = $1")
            .bind(id)
            .fetch_optional(&state.pool)
            .await?;
    let main = incoming(
        "main",
        body.main,
        stored.as_ref().and_then(|s| s.0.as_ref()),
    )?;
    let backup = incoming(
        "backup",
        body.backup,
        stored.as_ref().and_then(|s| s.1.as_ref()),
    )?;
    if stored.is_none() {
        return Err(ApiError::NotFound);
    }
    let updated = sqlx::query(
        "UPDATE fleet_pairs SET main_db = $2, backup_db = $3, updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(main)
    .bind(backup)
    .execute(&state.pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(ApiError::NotFound);
    }
    push_pair(&state.pool, id).await?;
    Ok(Json(fetch(&state.pool, id).await?))
}

async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    require_sw_install(&user)?;
    let mut tx = state.pool.begin().await?;
    crate::solution_fleets::lock(&mut tx).await?;
    let held: Option<bool> =
        sqlx::query_scalar("SELECT holder_epoch IS NOT NULL FROM fleet_pairs WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    match held {
        None => return Err(ApiError::NotFound),
        Some(true) => {
            return Err(ApiError::Conflict(
                "a fleet of this pair holds the lease — stop the pair first".to_owned(),
            ));
        }
        Some(false) => {}
    }
    // A solution save would only make the pair again.
    let user_of_pair: Option<String> = sqlx::query_scalar(
        "SELECT s.name FROM solutions s JOIN fleet_pairs p ON p.id = $1
          WHERE s.fleet_sw_instance_id IN (p.main_install_id, p.backup_install_id)
            AND s.fleet_backup_sw_instance_id IN (p.main_install_id, p.backup_install_id)
          ORDER BY s.name
          LIMIT 1",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(solution) = user_of_pair {
        return Err(ApiError::Conflict(format!(
            "solution {solution} runs on this pair — turn its redundancy off first"
        )));
    }
    sqlx::query("DELETE FROM fleet_pairs WHERE id = $1 AND holder_epoch IS NULL")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
