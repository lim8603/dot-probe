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
//! A pair that keeps a database per host also names each host's database: the
//! witness rejoins an old primary onto the other host's with them
//! ([`crate::fleet_pair_databases`]). Reads show the URLs with the password masked.
//!
//! What the two fleets start on — automatic failover, the database layout and the lease
//! length — is set here too, and reaches each with its next install
//! ([`crate::fleet_pair_settings`]).

use std::collections::HashMap;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, put};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use probe_fleet_interface::pair_settings::{
    DEFAULT_LEASE_TTL_SECS, MAX_SAVED_LEASE_TTL_SECS, MIN_LEASE_TTL_SECS, PairSettings,
};
use serde::{Deserialize, Serialize};
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use super::audit;
use crate::app::AppState;
use crate::auth::{AuthUser, ClientIp, require_sw_install};
use crate::error::{ApiError, ApiResult};
use crate::fleet_pair_databases::{
    HostDatabase, is_postgres_url, mask_password, parse_database, shows_a_mask,
};
use crate::fleet_pair_settings::{Sent, saved};
use crate::message_codes as codes;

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
    /// The main host's ledger database, the URL's password shown as `***`; `None` =
    /// not set.
    pub main_db: Option<HostDatabase>,
    /// The backup host's, likewise.
    pub backup_db: Option<HostDatabase>,
    /// The fleet installs of a pair made by a solution save: A is the main, which
    /// takes the first lease. `None` for a pair made through this API. See ADR-082.
    pub main_install_id: Option<Uuid>,
    pub backup_install_id: Option<Uuid>,
    /// The fleet install a person last started to go on alone while automatic failover was off:
    /// it is given the lease without the other host. `None` = none, or the other fleet has
    /// driven or was started without the lease since.
    pub alone_install_id: Option<Uuid>,
    /// The solutions that run on this pair, by name: those not retired whose
    /// fleet and backup are the pair's two installs. A pair is not removed while
    /// this is not empty; one made through this API names none.
    pub used_by: Vec<PairUser>,
    /// What both fleets are to start on; `None` = never saved, and each starts on what its
    /// host's agent holds. A saved value reaches a fleet with the next install on its host —
    /// of a new version, or of the one it runs. What a fleet runs on now is the
    /// `pair_settings` of its own `GET /status`.
    pub settings: Option<PairSettings>,
    /// What the last completed install carried of them to the main's host; `None` = nothing,
    /// or it is not known whether the last one that carried them was completed. An agent too
    /// old to pass them on ignores them, so this is not what the fleet runs on.
    pub main_sent: Option<PairSettings>,
    /// Likewise the backup's.
    pub backup_sent: Option<PairSettings>,
    /// Whether the saved settings have yet to go to a host with an install. While one of the
    /// two still awaits it, the pair may not fail over. The install starts that host's fleet
    /// again on them, also when it is of the version the fleet runs; where the two fleets may
    /// not run together until both have them, it is refused while the other one is not stopped
    /// (409 `fleet_pair.other_running` or `fleet_pair.other_unknown`). A fleet is not set to
    /// run without the lease of a pair that keeps a database per host where the other host held
    /// that lease last (409 `fleet_pair.other_held_last`): its database has the later records.
    pub main_awaits_install: bool,
    pub backup_awaits_install: bool,
    /// The lease lengths `settings.lease_ttl_secs` may be saved as, seconds, and the one a
    /// fleet given none runs on.
    pub min_lease_ttl_secs: u32,
    pub max_lease_ttl_secs: u32,
    pub default_lease_ttl_secs: u32,
    pub updated_at: DateTime<Utc>,
}

/// A solution that runs on a fleet pair.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct PairUser {
    pub id: Uuid,
    pub name: String,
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
/// Sets the hosts it names: one left out keeps what is stored, `null` clears
/// it. A caller sends only what it changes, so it does not put back what
/// another has set since it read the pair. A URL sent back as a read shows it
/// (password `***`) keeps the stored password, so `***` itself is no password
/// a setting can be given; one showing `***` that is not what the stored
/// setting reads as is refused (422), and one whose host's setting changed
/// after the save read it is refused too (409), to be loaded again.
#[derive(Debug, Deserialize, ToSchema)]
pub struct SetPairDatabases {
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<HostDatabase>)]
    pub main: Option<Option<HostDatabase>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<HostDatabase>)]
    pub backup: Option<Option<HostDatabase>>,
}

/// Tells an explicit `null` (`Some(None)`) from an absent key (`None`, via
/// `default`).
// The three states (absent, null, value) are the contract; serde has no other
// shape for them.
#[allow(clippy::option_option)]
fn present<'de, D>(deserializer: D) -> Result<Option<Option<HostDatabase>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::<HostDatabase>::deserialize(deserializer).map(Some)
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/fleet-pairs", get(list).post(create))
        .route("/fleet-pairs/{id}", get(one).delete(remove))
        .route("/fleet-pairs/{id}/databases", put(set_databases))
        .route("/fleet-pairs/{id}/settings", put(set_settings))
}

/// Each pair's users as `(pair id, solution id, solution name)` rows: the one
/// rule both the reads and [`remove`] go by. Append a `WHERE` on `p.id` to narrow it.
const USERS: &str = "SELECT p.id, s.id, s.name FROM fleet_pairs p
                       JOIN solutions s ON s.lifecycle <> 'retired'
                        AND s.fleet_sw_instance_id IN (p.main_install_id, p.backup_install_id)
                        AND s.fleet_backup_sw_instance_id IN (p.main_install_id, p.backup_install_id)";

const COLUMNS: &str = "id, name, main_host, backup_host, holder_epoch IS NOT NULL AS held, holder_host, \
                       generation, standby_db, main_db, backup_db, main_install_id, backup_install_id, \
                       alone_install_id, \
                       ha, ha_db, lease_ttl_secs, \
                       (SELECT fleet_pair_sent FROM sw_instances WHERE id = main_install_id) AS main_sent, \
                       (SELECT fleet_pair_sent FROM sw_instances WHERE id = backup_install_id) AS backup_sent, \
                       updated_at";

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
    main_install_id: Option<Uuid>,
    backup_install_id: Option<Uuid>,
    alone_install_id: Option<Uuid>,
    ha: Option<String>,
    ha_db: Option<String>,
    lease_ttl_secs: Option<i32>,
    main_sent: Option<serde_json::Value>,
    backup_sent: Option<serde_json::Value>,
    updated_at: DateTime<Utc>,
}

fn masked(database: Option<HostDatabase>) -> Option<HostDatabase> {
    database.map(|d| HostDatabase {
        url: mask_password(&d.url),
    })
}

impl FleetPair {
    fn new(row: Row, used_by: Vec<PairUser>) -> Self {
        let settings = saved(row.ha.as_deref(), row.ha_db.as_deref(), row.lease_ttl_secs);
        let [main, backup] = [row.main_sent, row.backup_sent].map(|v| Sent::read(v.as_ref()));
        let awaits = |sent: Option<Sent>| {
            settings.is_some()
                && sent.is_none_or(|s| s.pair_id() != Some(row.id) || s.settings() != settings)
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
            main_db: masked(parse_database(row.main_db.as_ref())),
            backup_db: masked(parse_database(row.backup_db.as_ref())),
            main_install_id: row.main_install_id,
            backup_install_id: row.backup_install_id,
            alone_install_id: row.alone_install_id,
            used_by,
            settings,
            main_sent: main.and_then(|s| s.settings()),
            backup_sent: backup.and_then(|s| s.settings()),
            main_awaits_install: awaits(main),
            backup_awaits_install: awaits(backup),
            min_lease_ttl_secs: MIN_LEASE_TTL_SECS,
            max_lease_ttl_secs: MAX_SAVED_LEASE_TTL_SECS,
            default_lease_ttl_secs: DEFAULT_LEASE_TTL_SECS,
            updated_at: row.updated_at,
        }
    }
}

/// The users of every pair, or of the one `id` names, by pair, each list in name order.
async fn users(pool: &sqlx::PgPool, id: Option<Uuid>) -> ApiResult<HashMap<Uuid, Vec<PairUser>>> {
    let rows: Vec<(Uuid, Uuid, String)> = sqlx::query_as(&format!(
        "{USERS} WHERE $1::uuid IS NULL OR p.id = $1 ORDER BY s.name, s.id"
    ))
    .bind(id)
    .fetch_all(pool)
    .await?;
    let mut by_pair: HashMap<Uuid, Vec<PairUser>> = HashMap::new();
    for (pair, id, name) in rows {
        by_pair.entry(pair).or_default().push(PairUser { id, name });
    }
    Ok(by_pair)
}

async fn list(State(state): State<AppState>) -> ApiResult<Json<Vec<FleetPair>>> {
    let rows =
        sqlx::query_as::<_, Row>(&format!("SELECT {COLUMNS} FROM fleet_pairs ORDER BY name"))
            .fetch_all(&state.pool)
            .await?;
    let mut users = users(&state.pool, None).await?;
    Ok(Json(
        rows.into_iter()
            .map(|row| {
                let used_by = users.remove(&row.id).unwrap_or_default();
                FleetPair::new(row, used_by)
            })
            .collect(),
    ))
}

async fn fetch(pool: &sqlx::PgPool, id: Uuid) -> ApiResult<FleetPair> {
    let row = sqlx::query_as::<_, Row>(&format!("SELECT {COLUMNS} FROM fleet_pairs WHERE id = $1"))
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or(ApiError::NotFound)?;
    let used_by = users(pool, Some(id)).await?.remove(&id).unwrap_or_default();
    Ok(FleetPair::new(row, used_by))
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
    if main_host.eq_ignore_ascii_case(backup_host) {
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
    Ok((StatusCode::CREATED, Json(FleetPair::new(row, Vec::new()))))
}

/// A host's new database setting, validated, and whether it took the stored URL
/// back: a masked URL that matches the stored one's mask does. The mask itself
/// (`***` in the password) is therefore no password a setting can be given.
fn incoming(
    host: &str,
    new: Option<HostDatabase>,
    stored: Option<&serde_json::Value>,
) -> ApiResult<(Option<serde_json::Value>, bool)> {
    let Some(mut new) = new else {
        return Ok((None, false));
    };
    let trimmed = new.url.trim().to_owned();
    new.url = trimmed;
    let mut taken_back = false;
    match parse_database(stored) {
        Some(stored) if new.url == stored.url => {}
        Some(stored) if new.url == mask_password(&stored.url) => {
            new.url = stored.url;
            taken_back = true;
        }
        _ if shows_a_mask(&new.url) => {
            let code = if host == "main" {
                codes::FLEET_PAIR_MAIN_PASSWORD_MASKED
            } else {
                codes::FLEET_PAIR_BACKUP_PASSWORD_MASKED
            };
            return Err(ApiError::coded(
                StatusCode::UNPROCESSABLE_ENTITY,
                code,
                [],
                format!(
                    "the {host} host's database URL shows a masked password that is not the \
                     stored one: enter the password"
                ),
            ));
        }
        _ => {}
    }
    if !is_postgres_url(&new.url) {
        return Err(ApiError::Validation(format!(
            "the {host} host's database URL must start with postgres:// or postgresql://"
        )));
    }
    let value = serde_json::to_value(new)
        .map_err(|e| ApiError::Internal(format!("cannot store the database setting: {e}")))?;
    Ok((Some(value), taken_back))
}

/// Sets the databases of the hosts the body names.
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
    let Some((stored_main, stored_backup)) = stored else {
        return Err(ApiError::NotFound);
    };
    let main = body
        .main
        .map(|new| incoming("main", new, stored_main.as_ref()))
        .transpose()?;
    let backup = body
        .backup
        .map(|new| incoming("backup", new, stored_backup.as_ref()))
        .transpose()?;
    let main_back = main.as_ref().is_some_and(|(_, back)| *back);
    let backup_back = backup.as_ref().is_some_and(|(_, back)| *back);
    // A host left out is not written at all, so a save of it running beside this
    // one stands. A URL taken back from its mask is written only while the host
    // still holds what was read, so it never puts back a setting changed since.
    let updated = sqlx::query(
        "UPDATE fleet_pairs
            SET main_db = CASE WHEN $2 THEN $3 ELSE main_db END,
                backup_db = CASE WHEN $4 THEN $5 ELSE backup_db END,
                updated_at = now()
          WHERE id = $1
            AND (NOT $6 OR main_db IS NOT DISTINCT FROM $7)
            AND (NOT $8 OR backup_db IS NOT DISTINCT FROM $9)",
    )
    .bind(id)
    .bind(main.is_some())
    .bind(main.and_then(|(value, _)| value))
    .bind(backup.is_some())
    .bind(backup.and_then(|(value, _)| value))
    .bind(main_back)
    .bind(stored_main)
    .bind(backup_back)
    .bind(stored_backup)
    .execute(&state.pool)
    .await?;
    if updated.rows_affected() == 0 {
        let exists: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM fleet_pairs WHERE id = $1")
            .bind(id)
            .fetch_optional(&state.pool)
            .await?;
        return Err(if exists.is_some() {
            ApiError::coded(
                StatusCode::CONFLICT,
                codes::FLEET_PAIR_DATABASE_CHANGED,
                [],
                "the host's database setting changed since it was read: load it again",
            )
        } else {
            ApiError::NotFound
        });
    }
    Ok(Json(fetch(&state.pool, id).await?))
}

/// `(ha, ha_db, lease_ttl_secs, main_install_id)` of a pair.
type StoredSettings = (Option<String>, Option<String>, Option<i32>, Option<Uuid>);

/// `PUT /fleet-pairs/{id}/settings`: what both fleets of the pair are to start on.
///
/// Saved whole, for both fleets at once, and judged by the rule the fleets boot by. Nothing
/// is restarted here: the values go with the next install on each host. Refused (409) for a
/// pair that names no installs, whose fleets no install of this server reaches.
#[utoipa::path(
    put, path = "/api/v1/fleet-pairs/{id}/settings",
    params(("id" = Uuid, Path, description = "Pair id")),
    request_body = PairSettings,
    responses(
        (status = 200, description = "The pair with its new settings", body = FleetPair),
        (status = 404, description = "No such pair"),
        (status = 409, description = "The pair names no fleet installs"),
        (status = 422, description = "A value no fleet starts on, or past the longest lease that is saved"),
    ),
    tag = "fleet-pairs"
)]
async fn set_settings(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Path(id): Path<Uuid>,
    Json(settings): Json<PairSettings>,
) -> ApiResult<Json<FleetPair>> {
    require_sw_install(&user)?;
    settings.check_saved().map_err(|why| {
        ApiError::coded(
            StatusCode::UNPROCESSABLE_ENTITY,
            codes::FLEET_PAIR_SETTINGS_REFUSED,
            [
                ("reason", why.clone()),
                ("min", MIN_LEASE_TTL_SECS.to_string()),
                ("max", MAX_SAVED_LEASE_TTL_SECS.to_string()),
            ],
            why,
        )
    })?;
    let mut tx = state.pool.begin().await?;
    let stored: Option<StoredSettings> = sqlx::query_as(
        "SELECT ha, ha_db, lease_ttl_secs, main_install_id FROM fleet_pairs
          WHERE id = $1 FOR NO KEY UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((ha, ha_db, lease_ttl_secs, install)) = stored else {
        return Err(ApiError::NotFound);
    };
    if install.is_none() {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::FLEET_PAIR_NO_INSTALLS,
            [],
            "this pair names no fleet installs, so its settings would reach no fleet — choose \
             the two fleets in a solution",
        ));
    }
    let before = saved(ha.as_deref(), ha_db.as_deref(), lease_ttl_secs);
    let secs = i32::try_from(settings.lease_ttl_secs)
        .map_err(|e| ApiError::Internal(format!("lease length: {e}")))?;
    sqlx::query(
        "UPDATE fleet_pairs SET ha = $2, ha_db = $3, lease_ttl_secs = $4, updated_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .bind(settings.ha.as_str())
    .bind(settings.ha_db.as_str())
    .bind(secs)
    .execute(&mut *tx)
    .await?;
    audit::record(
        &mut *tx,
        user.user_id,
        "fleet_pair.settings",
        "fleet_pair",
        id,
        serde_json::json!({ "before": before, "after": settings }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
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
            return Err(ApiError::coded(
                StatusCode::CONFLICT,
                codes::FLEET_PAIR_LEASE_HELD,
                [],
                "a fleet of this pair holds the lease — stop the pair first",
            ));
        }
        Some(false) => {}
    }
    // A solution save would only make the pair again.
    let user_of_pair: Option<(Uuid, Uuid, String)> =
        sqlx::query_as(&format!("{USERS} WHERE p.id = $1 ORDER BY s.name LIMIT 1"))
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    if let Some((_, _, solution)) = user_of_pair {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::FLEET_PAIR_USED_BY_SOLUTION,
            [("solution", solution.clone())],
            format!("solution {solution} runs on this pair — turn its redundancy off first"),
        ));
    }
    crate::solution_fleets::undo(&mut tx, &[id]).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
