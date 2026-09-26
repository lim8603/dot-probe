//! `solution_settings`: server-wide key/value settings.
//!
//! Values that belong to the whole server, not to one row of master data. The table
//! stores JSON; what a key means, and what shape its value must have, lives in
//! `KNOWN`. A write to an unknown key is a 404, not a new row.

use axum::extract::{Path, State};
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgPool;
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};

/// Default serial prefix for a robot-instance batch when the caller sends none.
pub const BATCH_PREFIX_ROBOT: &str = "batch.default_prefix.robot";
/// Same for equipment instances (their `name` is the serial).
pub const BATCH_PREFIX_EQUIPMENT: &str = "batch.default_prefix.equipment";
/// Same for tracked payload instances.
pub const BATCH_PREFIX_PAYLOAD: &str = "batch.default_prefix.payload";
/// Chargers the promotion gate's `chargers_enough` check expects per assigned
/// robot, as a fraction in `0..=1`.
///
/// The seeded 0.3 assumes about 70% of the robots are at work at any moment, so the
/// chargers must take the other 30% at once.
pub const GATE_CHARGER_RATIO: &str = "gate.charger_ratio";
/// What `chargers_enough` uses when the row is missing.
pub const DEFAULT_CHARGER_RATIO: f64 = 0.3;
/// A host clock this far from the server's, either way, is a warning (TASK-194).
pub const CLOCK_WARN_MS: &str = "clock.warn_ms";
/// And this far, an error.
pub const CLOCK_ERROR_MS: &str = "clock.error_ms";
/// `ntp`: this server's host follows [`CLOCK_NTP_SERVERS`]; `self`: its own clock is the
/// reference. Either way it serves time to the hosts it keeps (ADR-080).
pub const CLOCK_SOURCE: &str = "clock.source";
/// The site NTP servers the server's host follows when [`CLOCK_SOURCE`] is `ntp`.
pub const CLOCK_NTP_SERVERS: &str = "clock.ntp_servers";
/// The values [`CLOCK_SOURCE`] takes.
pub const CLOCK_SOURCES: [&str; 2] = ["ntp", "self"];
/// This server's id, told to every agent it enrolls. Minted by the migration and never
/// written through the API (not in `KNOWN`).
pub const SERVER_ID: &str = "server.id";
/// What another server's scan shows for a host enrolled here.
pub const SERVER_NAME: &str = "server.name";
/// What the clock watch uses when a row is missing.
pub const DEFAULT_CLOCK_WARN_MS: u64 = 1_000;
pub const DEFAULT_CLOCK_ERROR_MS: u64 = 5_000;

/// Every key the server knows, with the shape its value must take.
const KNOWN: &[(&str, Shape)] = &[
    (BATCH_PREFIX_ROBOT, Shape::Prefix),
    (BATCH_PREFIX_EQUIPMENT, Shape::Prefix),
    (BATCH_PREFIX_PAYLOAD, Shape::Prefix),
    (GATE_CHARGER_RATIO, Shape::Ratio),
    (CLOCK_WARN_MS, Shape::Millis),
    (CLOCK_ERROR_MS, Shape::Millis),
    (SERVER_NAME, Shape::Name),
    (CLOCK_SOURCE, Shape::OneOf(&CLOCK_SOURCES)),
    (CLOCK_NTP_SERVERS, Shape::Hosts),
];

/// Longest serial prefix accepted — a serial has to stay readable on a label.
const MAX_PREFIX_LEN: usize = 40;
/// Longest server name.
const MAX_NAME_LEN: usize = 80;
/// Most NTP servers a site lists; chrony and w32time both take a handful.
const MAX_HOSTS: usize = 8;
/// Largest duration setting: an hour.
const MAX_MILLIS: u64 = 3_600_000;

#[derive(Debug, Clone, Copy)]
enum Shape {
    /// Non-blank string, trimmed, at most [`MAX_PREFIX_LEN`] characters.
    Prefix,
    /// A number in `0..=1`.
    Ratio,
    /// Whole milliseconds, `1..=`[`MAX_MILLIS`].
    Millis,
    /// Non-blank string, trimmed, at most [`MAX_NAME_LEN`] characters.
    Name,
    /// One of the listed words.
    OneOf(&'static [&'static str]),
    /// Up to [`MAX_HOSTS`] host names or addresses, trimmed, no blanks, no spaces inside.
    Hosts,
}

/// One stored setting; `updated_by` is the account that last wrote it, `null` for a seeded value.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct Setting {
    pub key: String,
    pub value: Value,
    pub updated_by: Option<Uuid>,
    pub updated_at: DateTime<Utc>,
}

/// Body of `PUT /settings/{key}`.
///
/// `value` must match the key's shape: a non-blank serial prefix of at most 40
/// characters (stored trimmed), a ratio between 0 and 1, or whole milliseconds
/// between 1 and an hour.
#[derive(Debug, Deserialize, ToSchema)]
pub struct SetSetting {
    pub value: Value,
}

/// `/settings` routes. Reads are open to every authenticated role; writes need
/// Administrator or above, enforced by the master-data group's middleware.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/settings", get(list))
        .route("/settings/{key}", get(get_one).put(set))
}

fn shape_of(key: &str) -> Option<Shape> {
    KNOWN
        .iter()
        .find(|(known, _)| *known == key)
        .map(|(_, shape)| *shape)
}

/// Normalise a value for its key, or say why it cannot be stored.
fn normalise(shape: Shape, value: &Value) -> ApiResult<Value> {
    match shape {
        Shape::Prefix | Shape::Name => {
            let max = if matches!(shape, Shape::Prefix) {
                MAX_PREFIX_LEN
            } else {
                MAX_NAME_LEN
            };
            let text = value
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    ApiError::Validation("value must be a non-empty string".to_owned())
                })?;
            if text.chars().count() > max {
                return Err(ApiError::Validation(format!(
                    "value must be at most {max} characters"
                )));
            }
            Ok(Value::String(text.to_owned()))
        }
        Shape::Ratio => {
            let ratio = value
                .as_f64()
                .filter(|v| (0.0..=1.0).contains(v))
                .ok_or_else(|| {
                    ApiError::Validation("value must be a number between 0 and 1".to_owned())
                })?;
            Ok(Value::from(ratio))
        }
        Shape::Millis => {
            let millis = value
                .as_u64()
                .filter(|v| (1..=MAX_MILLIS).contains(v))
                .ok_or_else(|| {
                    ApiError::Validation(format!(
                        "value must be whole milliseconds between 1 and {MAX_MILLIS}"
                    ))
                })?;
            Ok(Value::from(millis))
        }
        Shape::OneOf(words) => {
            let word = value
                .as_str()
                .filter(|w| words.contains(w))
                .ok_or_else(|| {
                    ApiError::Validation(format!("value must be one of {}", words.join(" / ")))
                })?;
            Ok(Value::from(word))
        }
        Shape::Hosts => {
            let refuse = || {
                ApiError::Validation(format!(
                    "value must be a list of at most {MAX_HOSTS} host names or addresses"
                ))
            };
            let list = value.as_array().ok_or_else(refuse)?;
            if list.len() > MAX_HOSTS {
                return Err(refuse());
            }
            let hosts = list
                .iter()
                .map(|h| {
                    h.as_str()
                        .map(str::trim)
                        .filter(|h| !h.is_empty() && !h.contains(char::is_whitespace))
                        .map(str::to_owned)
                        .ok_or_else(refuse)
                })
                .collect::<ApiResult<Vec<_>>>()?;
            Ok(Value::from(hosts))
        }
    }
}

/// The charger ratio the gate uses — the stored value, or
/// [`DEFAULT_CHARGER_RATIO`] when the row was deleted by hand.
///
/// # Errors
///
/// Database errors only.
pub async fn charger_ratio(pool: &PgPool) -> ApiResult<f64> {
    let value: Option<Value> =
        sqlx::query_scalar("SELECT value FROM solution_settings WHERE key = $1")
            .bind(GATE_CHARGER_RATIO)
            .fetch_optional(pool)
            .await?;
    Ok(value
        .and_then(|v| v.as_f64())
        .unwrap_or(DEFAULT_CHARGER_RATIO))
}

/// The clock tolerance as `(warn, error)` milliseconds, each falling back to its default
/// when its row is missing.
///
/// # Errors
///
/// Database errors only.
pub async fn clock_tolerance(pool: &PgPool) -> ApiResult<(u64, u64)> {
    let rows: Vec<(String, Value)> =
        sqlx::query_as("SELECT key, value FROM solution_settings WHERE key = ANY($1)")
            .bind([CLOCK_WARN_MS, CLOCK_ERROR_MS])
            .fetch_all(pool)
            .await?;
    let read = |key: &str, fallback: u64| {
        rows.iter()
            .find(|(k, _)| k == key)
            .and_then(|(_, v)| v.as_u64())
            .unwrap_or(fallback)
    };
    Ok((
        read(CLOCK_WARN_MS, DEFAULT_CLOCK_WARN_MS),
        read(CLOCK_ERROR_MS, DEFAULT_CLOCK_ERROR_MS),
    ))
}

/// How this server keeps time: `(source, ntp servers)`. A missing row reads as `self` with
/// no servers, the reference being this host's own clock.
///
/// # Errors
///
/// Database errors only.
pub async fn clock_source(pool: &PgPool) -> Result<(String, Vec<String>), sqlx::Error> {
    let rows: Vec<(String, Value)> =
        sqlx::query_as("SELECT key, value FROM solution_settings WHERE key = ANY($1)")
            .bind([CLOCK_SOURCE, CLOCK_NTP_SERVERS])
            .fetch_all(pool)
            .await?;
    let find = |key: &str| rows.iter().find(|(k, _)| k == key).map(|(_, v)| v);
    let source = find(CLOCK_SOURCE)
        .and_then(Value::as_str)
        .filter(|s| CLOCK_SOURCES.contains(s))
        .unwrap_or("self")
        .to_owned();
    let servers = find(CLOCK_NTP_SERVERS)
        .and_then(Value::as_array)
        .map(|l| {
            l.iter()
                .filter_map(|h| h.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    Ok((source, servers))
}

/// `server.id` once read: it is minted by a migration and never changes.
static SERVER_ID_CACHE: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// This server's id if [`server_identity`] has read it; the agent connection puts it on every
/// call. The server reads it at start, so it is there before the first command.
#[must_use]
pub fn cached_server_id() -> Option<&'static str> {
    SERVER_ID_CACHE.get().map(String::as_str)
}

/// This server's `(id, name)` as its agents know it.
///
/// # Errors
///
/// Database errors, or a missing `server.id` row: enrolling under an invented id would split
/// the site's hosts between two identities.
pub async fn server_identity(pool: &PgPool) -> Result<(String, String), sqlx::Error> {
    let rows: Vec<(String, Value)> =
        sqlx::query_as("SELECT key, value FROM solution_settings WHERE key = ANY($1)")
            .bind([SERVER_ID, SERVER_NAME])
            .fetch_all(pool)
            .await?;
    let read = |key: &str| {
        rows.iter()
            .find(|(k, _)| k == key)
            .and_then(|(_, v)| v.as_str().map(str::to_owned))
    };
    let id = read(SERVER_ID).ok_or(sqlx::Error::RowNotFound)?;
    let _ = SERVER_ID_CACHE.set(id.clone());
    Ok((id, read(SERVER_NAME).unwrap_or_default()))
}

/// The stored value of a prefix key: what a batch uses when its body sends no
/// `serial_prefix`. A missing row (a site that deleted it by hand) reads as empty,
/// and [`super::batch::SerialSpec::serials`] then refuses a batch without a prefix
/// of its own.
///
/// # Errors
///
/// Database errors only.
pub async fn batch_prefix(pool: &PgPool, key: &str) -> ApiResult<String> {
    let value: Option<Value> =
        sqlx::query_scalar("SELECT value FROM solution_settings WHERE key = $1")
            .bind(key)
            .fetch_optional(pool)
            .await?;
    Ok(value
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default())
}

async fn list(State(state): State<AppState>) -> ApiResult<Json<Vec<Setting>>> {
    Ok(Json(
        sqlx::query_as::<_, Setting>("SELECT * FROM solution_settings ORDER BY key")
            .fetch_all(&state.pool)
            .await?,
    ))
}

async fn get_one(
    State(state): State<AppState>,
    Path(key): Path<String>,
) -> ApiResult<Json<Setting>> {
    let row = sqlx::query_as::<_, Setting>("SELECT * FROM solution_settings WHERE key = $1")
        .bind(&key)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(Json(row))
}

async fn set(
    State(state): State<AppState>,
    Path(key): Path<String>,
    user: AuthUser,
    Json(body): Json<SetSetting>,
) -> ApiResult<Json<Setting>> {
    let shape = shape_of(&key).ok_or(ApiError::NotFound)?;
    let value = normalise(shape, &body.value)?;
    let row = sqlx::query_as::<_, Setting>(
        "INSERT INTO solution_settings (key, value, updated_by, updated_at)
         VALUES ($1, $2, $3, now())
         ON CONFLICT (key) DO UPDATE
             SET value = EXCLUDED.value, updated_by = EXCLUDED.updated_by, updated_at = now()
         RETURNING *",
    )
    .bind(&key)
    .bind(&value)
    .bind(user.user_id)
    .fetch_one(&state.pool)
    .await?;
    Ok(Json(row))
}

#[cfg(test)]
mod tests {
    use super::{Shape, normalise, shape_of};
    use serde_json::json;

    #[test]
    fn only_known_keys_have_a_shape() {
        assert!(shape_of("batch.default_prefix.robot").is_some());
        assert!(shape_of("server.name").is_some());
        assert!(shape_of("server.id").is_none(), "the id is never written");
        assert!(shape_of("batch.default_prefix.anything").is_none());
    }

    #[test]
    fn a_prefix_is_a_trimmed_non_empty_short_string() {
        assert_eq!(
            normalise(Shape::Prefix, &json!("  AMR- ")).unwrap(),
            json!("AMR-")
        );
        assert!(normalise(Shape::Prefix, &json!("   ")).is_err());
        assert!(normalise(Shape::Prefix, &json!(42)).is_err());
        assert!(normalise(Shape::Prefix, &json!("x".repeat(41))).is_err());
    }

    #[test]
    fn the_clock_source_is_a_known_word_and_the_servers_a_short_clean_list() {
        let source = Shape::OneOf(&super::CLOCK_SOURCES);
        assert_eq!(normalise(source, &json!("ntp")).unwrap(), json!("ntp"));
        assert!(normalise(source, &json!("gps")).is_err());
        assert_eq!(
            normalise(Shape::Hosts, &json!([" 10.0.0.1 ", "ntp.site"])).unwrap(),
            json!(["10.0.0.1", "ntp.site"])
        );
        assert_eq!(normalise(Shape::Hosts, &json!([])).unwrap(), json!([]));
        assert!(normalise(Shape::Hosts, &json!(["a b"])).is_err());
        assert!(normalise(Shape::Hosts, &json!([""])).is_err());
        assert!(normalise(Shape::Hosts, &json!("10.0.0.1")).is_err());
        assert!(normalise(Shape::Hosts, &json!(vec!["h"; 9])).is_err());
    }

    #[test]
    fn a_duration_is_whole_positive_milliseconds_up_to_an_hour() {
        assert_eq!(normalise(Shape::Millis, &json!(1000)).unwrap(), json!(1000));
        assert!(normalise(Shape::Millis, &json!(0)).is_err());
        assert!(normalise(Shape::Millis, &json!(1.5)).is_err());
        assert!(normalise(Shape::Millis, &json!(-1)).is_err());
        assert!(normalise(Shape::Millis, &json!(3_600_001)).is_err());
        assert!(normalise(Shape::Millis, &json!("1000")).is_err());
    }
}
