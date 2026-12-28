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

use super::audit;
use crate::app::AppState;
use crate::auth::{AuthUser, ClientIp};
use crate::config::{self, AuthConfig};
use crate::error::{ApiError, ApiResult};
use crate::message_codes as codes;
use axum::http::StatusCode;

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
/// Consecutive failed logins that lock an account.
pub const AUTH_MAX_FAILED_LOGINS: &str = "auth.max_failed_logins";
/// How long an account locked by them stays so, in seconds.
pub const AUTH_LOCK_DURATION_SECS: &str = "auth.lock_duration_secs";
/// How long an access token lasts, in seconds.
pub const AUTH_ACCESS_TTL_SECS: &str = "auth.access_ttl_secs";
/// How long a refresh token lasts, in seconds: how long a person who does not use
/// the console stays signed in.
pub const AUTH_REFRESH_TTL_SECS: &str = "auth.refresh_ttl_secs";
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
    (
        AUTH_MAX_FAILED_LOGINS,
        Shape::Whole(MAX_FAILED_LOGINS_RANGE),
    ),
    (AUTH_LOCK_DURATION_SECS, Shape::Whole(LOCK_DURATION_RANGE)),
    (AUTH_ACCESS_TTL_SECS, Shape::Whole(ACCESS_TTL_RANGE)),
    (AUTH_REFRESH_TTL_SECS, Shape::Whole(REFRESH_TTL_RANGE)),
];

/// The accepted range of a whole-number setting, and what the server runs with
/// when neither its host nor an administrator set one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
pub struct SettingRange {
    /// Smallest accepted value.
    pub min: i64,
    /// Largest accepted value.
    pub max: i64,
    /// The value when none was set.
    pub default: i64,
}

impl SettingRange {
    const fn holds(self, value: i64) -> bool {
        self.min <= value && value <= self.max
    }
}

/// Fewer would lock a person out for a slip or two; the lock is never off.
const MAX_FAILED_LOGINS_RANGE: SettingRange = SettingRange {
    min: 3,
    max: 20,
    default: config::DEFAULT_MAX_FAILED_LOGINS as i64,
};

/// From a minute, which still slows guessing down, to a day.
const LOCK_DURATION_RANGE: SettingRange = SettingRange {
    min: 60,
    max: 86_400,
    default: config::DEFAULT_LOCK_DURATION_SECS,
};

/// A changed role or a deleted account counts from the next refresh, so a token
/// lasts an hour at most.
const ACCESS_TTL_RANGE: SettingRange = SettingRange {
    min: 300,
    max: 3_600,
    default: config::DEFAULT_ACCESS_TTL_SECS,
};

/// From twice the longest access token, so a console in use always renews before
/// its session ends, to thirty days.
const REFRESH_TTL_RANGE: SettingRange = SettingRange {
    min: 2 * ACCESS_TTL_RANGE.max,
    max: 2_592_000,
    default: config::DEFAULT_REFRESH_TTL_SECS,
};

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
    /// A whole number within a range of its own.
    Whole(SettingRange),
    /// Up to [`MAX_HOSTS`] host names or addresses, trimmed, no blanks, no spaces inside.
    Hosts,
}

/// One setting; `updated_by` is the account that last wrote it, `null` for a seeded value.
///
/// An `auth.*` key nobody saved is listed too, with the value the server's host
/// gave it: both `updated_by` and `updated_at` are `null` then.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct Setting {
    pub key: String,
    pub value: Value,
    pub updated_by: Option<Uuid>,
    pub updated_at: Option<DateTime<Utc>>,
    /// The accepted range and default of an `auth.*` key; `null` for the others.
    #[sqlx(skip)]
    pub range: Option<SettingRange>,
}

impl Setting {
    /// The `auth.*` key's setting as the host gave it, or `None` for any other key.
    fn of_host(key: &str, host: &AuthConfig) -> Option<Self> {
        Some(Self {
            key: key.to_owned(),
            value: Value::from(host_value(key, host)?),
            updated_by: None,
            updated_at: None,
            range: range_of(key),
        })
    }

    fn with_range(mut self) -> Self {
        self.range = range_of(&self.key);
        self
    }
}

/// What the host gave the server for an `auth.*` key.
fn host_value(key: &str, host: &AuthConfig) -> Option<i64> {
    match key {
        AUTH_MAX_FAILED_LOGINS => Some(host.max_failed_logins.into()),
        AUTH_LOCK_DURATION_SECS => Some(host.lock_duration_secs),
        AUTH_ACCESS_TTL_SECS => Some(host.access_ttl_secs),
        AUTH_REFRESH_TTL_SECS => Some(host.refresh_ttl_secs),
        _ => None,
    }
}

/// Body of `PUT /settings/{key}`.
///
/// `value` must match the key's shape: a non-blank serial prefix of at most 40
/// characters (stored trimmed), a ratio between 0 and 1, whole milliseconds
/// between 1 and an hour, or for an `auth.*` key a whole number within the `range`
/// the setting is listed with. A saved `auth.*` value stands over the host's from
/// the next sign-in or refresh; tokens already issued keep the lifetime they have.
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

fn range_of(key: &str) -> Option<SettingRange> {
    match shape_of(key) {
        Some(Shape::Whole(range)) => Some(range),
        _ => None,
    }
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
                let message = format!("value must be at most {max} characters");
                return Err(if matches!(shape, Shape::Prefix) {
                    ApiError::coded(
                        StatusCode::UNPROCESSABLE_ENTITY,
                        codes::SETTINGS_PREFIX_TOO_LONG,
                        [("max", max.to_string())],
                        message,
                    )
                } else {
                    ApiError::Validation(message)
                });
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
        Shape::Whole(range) => {
            let number = value.as_i64().filter(|v| range.holds(*v)).ok_or_else(|| {
                ApiError::Validation(format!(
                    "value must be a whole number between {} and {}",
                    range.min, range.max
                ))
            })?;
            Ok(Value::from(number))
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

/// `host` with the `auth.*` values saved from the console over its own. Read for
/// every sign-in and refresh, so a change applies from the next one, on every
/// server over the database. A row outside its range (written by hand) is passed
/// over: the account lock cannot be turned off through it.
///
/// # Errors
///
/// Database errors only.
pub async fn auth_in_force(pool: &PgPool, host: &AuthConfig) -> Result<AuthConfig, sqlx::Error> {
    let rows: Vec<(String, Value)> =
        sqlx::query_as("SELECT key, value FROM solution_settings WHERE key LIKE 'auth.%'")
            .fetch_all(pool)
            .await?;
    let saved = |key: &str| {
        let (_, value) = rows.iter().find(|(k, _)| k == key)?;
        value
            .as_i64()
            .filter(|v| range_of(key).is_some_and(|range| range.holds(*v)))
    };
    let mut config = host.clone();
    if let Some(count) = saved(AUTH_MAX_FAILED_LOGINS).and_then(|v| i32::try_from(v).ok()) {
        config.max_failed_logins = count;
    }
    if let Some(secs) = saved(AUTH_LOCK_DURATION_SECS) {
        config.lock_duration_secs = secs;
    }
    if let Some(secs) = saved(AUTH_ACCESS_TTL_SECS) {
        config.access_ttl_secs = secs;
    }
    if let Some(secs) = saved(AUTH_REFRESH_TTL_SECS) {
        config.refresh_ttl_secs = secs;
    }
    Ok(config)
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
    let mut settings: Vec<Setting> =
        sqlx::query_as::<_, Setting>("SELECT * FROM solution_settings")
            .fetch_all(&state.pool)
            .await?
            .into_iter()
            .map(Setting::with_range)
            .collect();
    for (key, _) in KNOWN {
        if !settings.iter().any(|s| s.key == *key) {
            settings.extend(Setting::of_host(key, &state.auth));
        }
    }
    settings.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(Json(settings))
}

async fn get_one(
    State(state): State<AppState>,
    Path(key): Path<String>,
) -> ApiResult<Json<Setting>> {
    let row = sqlx::query_as::<_, Setting>("SELECT * FROM solution_settings WHERE key = $1")
        .bind(&key)
        .fetch_optional(&state.pool)
        .await?
        .map(Setting::with_range)
        .or_else(|| Setting::of_host(&key, &state.auth))
        .ok_or(ApiError::NotFound)?;
    Ok(Json(row))
}

async fn set(
    State(state): State<AppState>,
    Path(key): Path<String>,
    user: AuthUser,
    ip: ClientIp,
    Json(body): Json<SetSetting>,
) -> ApiResult<Json<Setting>> {
    let shape = shape_of(&key).ok_or(ApiError::NotFound)?;
    let value = normalise(shape, &body.value)?;
    let mut tx = state.pool.begin().await?;
    let before: Option<Value> =
        sqlx::query_scalar("SELECT value FROM solution_settings WHERE key = $1 FOR UPDATE")
            .bind(&key)
            .fetch_optional(&mut *tx)
            .await?;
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
    .fetch_one(&mut *tx)
    .await?;
    // The one target: a setting is known by its key, which is no id.
    audit::record(
        &mut *tx,
        user.user_id,
        "setting.set",
        "setting",
        uuid::Uuid::nil(),
        serde_json::json!({ "key": key, "before": before, "after": value }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(row.with_range()))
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
    fn an_auth_value_is_a_whole_number_within_its_own_range() {
        for (key, min, max) in [
            (super::AUTH_MAX_FAILED_LOGINS, 3, 20),
            (super::AUTH_LOCK_DURATION_SECS, 60, 86_400),
            (super::AUTH_ACCESS_TTL_SECS, 300, 3_600),
            (super::AUTH_REFRESH_TTL_SECS, 7_200, 2_592_000),
        ] {
            let shape = shape_of(key).unwrap();
            for accepted in [min, max] {
                assert_eq!(
                    normalise(shape, &json!(accepted)).unwrap(),
                    json!(accepted),
                    "{key}"
                );
            }
            for refused in [
                json!(min - 1),
                json!(max + 1),
                json!(0),
                json!(-1),
                json!(null),
                json!("900"),
            ] {
                assert!(normalise(shape, &refused).is_err(), "{key} {refused}");
            }
            let default = super::range_of(key).unwrap().default;
            assert!((min..=max).contains(&default), "{key}");
        }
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
