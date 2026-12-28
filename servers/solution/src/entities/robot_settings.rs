//! What a robot model sets on its robots beside the deviation limits and the drive. See
//! ADR-088.
//!
//! It has a route of its own: a save of the model replaces the whole row, so a client
//! that did not know this column would clear it with every save. The two share the
//! model's version, since the departure angle here must stay under the heading deviation
//! there: whoever changed either one meanwhile is told to read again.
//!
//! What it sets of the alarms is judged by the robot's own rule over the catalog this
//! server was built with. A robot judges again by its own, as its file may grade an alarm
//! otherwise and its release may know other codes.

use std::collections::HashSet;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse as _, Response};
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use probe_fleet_interface::DeviationLimits;
use probe_fleet_interface::robot_settings::names::{self, NamedRefusal};
use probe_fleet_interface::robot_settings::{
    ModelSettings, SettingLimit, SettingRefused, defaults, limits, refusal,
};
use probe_rest::ErrorBody;
use probe_robot::alarm::AlarmTable;
use probe_robot::fleet_alarms;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgPool;
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use super::audit;
use crate::app::AppState;
use crate::auth::{AuthUser, ClientIp};
use crate::error::{ApiError, ApiResult};
use crate::message_codes as codes;
use crate::page::{expected_updated_at, json_with_etag};

/// What a robot model sets on its robots, and what it may set. Every number is in the
/// unit its name ends in.
#[derive(Debug, Serialize, ToSchema)]
pub struct RobotModelSettings {
    pub robot_model_id: Uuid,
    /// A value not there is one the model does not set: the robot runs by its own
    /// file's.
    pub settings: ModelSettings,
    /// The numbers a value may be set to, both ends included. The values with no limit
    /// here are the ones that are not numbers.
    pub limits: Vec<SettingLimit>,
    /// What a robot runs by where its file says nothing either. A value not there has no
    /// default: the file always holds it, or without it the robot does not check.
    pub defaults: ModelSettings,
    /// The model's version, which its own save shares.
    pub updated_at: DateTime<Utc>,
}

/// Body of `PUT /robot-models/{id}/robot-settings`, which replaces them all.
#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertRobotModelSettings {
    /// Read value by value, so every one that is wrong is named.
    #[schema(value_type = ModelSettings)]
    pub settings: Value,
}

/// The answer (422) for settings that cannot be set: every one of them, and why.
#[derive(Debug, Serialize, ToSchema)]
pub struct RobotModelSettingsRefused {
    #[serde(flatten)]
    pub error: ErrorBody,
    pub refused: Vec<NamedRefusal>,
}

/// The robot settings routes, under the robot model they belong to.
pub fn routes() -> Router<AppState> {
    Router::new().route(
        "/robot-models/{id}/robot-settings",
        get(get_one).put(replace),
    )
}

/// The columns of a model that these settings are read with.
#[derive(Debug, FromRow)]
struct Row {
    robot_settings: Value,
    path_deviation_mm: Option<i32>,
    heading_deviation_deg: Option<i32>,
    updated_at: DateTime<Utc>,
}

/// The limits a model sets as the fleet hands them over.
fn deviation(path_mm: Option<i32>, heading_deg: Option<i32>) -> Option<DeviationLimits> {
    let set = |value: Option<i32>| value.and_then(|value| u32::try_from(value).ok());
    DeviationLimits::of_model(set(path_mm)?, set(heading_deg)?)
}

fn answer(id: Uuid, settings: ModelSettings, updated_at: DateTime<Utc>) -> Response {
    json_with_etag(
        updated_at,
        RobotModelSettings {
            robot_model_id: id,
            settings,
            limits: limits::ALL.to_vec(),
            defaults: defaults(),
            updated_at,
        },
    )
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    let row: Row = sqlx::query_as(
        "SELECT robot_settings, path_deviation_mm, heading_deviation_deg, updated_at
           FROM robot_models WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or(ApiError::NotFound)?;
    Ok(answer(id, stored(&row.robot_settings, id), row.updated_at))
}

/// Replaces what the model sets. With `If-Match`, only over the version the caller saw.
async fn replace(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<UpsertRobotModelSettings>,
) -> ApiResult<Response> {
    let expected = expected_updated_at(&headers)?;
    let mut tx = state.pool.begin().await?;
    // Held to the end of the save: the limits the departure angle is judged by stay
    // those of the row that is written.
    let row: Row = sqlx::query_as(
        "SELECT robot_settings, path_deviation_mm, heading_deviation_deg, updated_at
           FROM robot_models WHERE id = $1 FOR NO KEY UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ApiError::NotFound)?;
    if expected.is_some_and(|seen| seen != row.updated_at) {
        return Err(ApiError::PreconditionFailed);
    }
    let limits = deviation(row.path_deviation_mm, row.heading_deviation_deg);
    let (settings, refused) = judged(&body.settings, limits);
    if !refused.is_empty() {
        return Ok(refusal_answer(&refused));
    }
    let after = serde_json::to_value(&settings)
        .map_err(|e| ApiError::Internal(format!("robot settings: {e}")))?;
    let updated_at: DateTime<Utc> = sqlx::query_scalar(
        "UPDATE robot_models SET robot_settings = $2, updated_at = now()
          WHERE id = $1 RETURNING updated_at",
    )
    .bind(id)
    .bind(&after)
    .fetch_one(&mut *tx)
    .await?;
    audit::record(
        &mut *tx,
        user.user_id,
        "robot_model.robot_settings",
        "robot_model",
        id,
        json!({ "before": row.robot_settings, "after": after }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    // They travel with the model's robots in the roster.
    crate::fleet_client::resync_running_solutions(&state.pool, crate::fleet_client::Scope::Robots)
        .await;
    Ok(answer(id, settings, updated_at))
}

/// The settings `sent` holds, and all of it that cannot be set: what is not read, what no
/// reader takes, and what a robot would not take of its alarms. A value is named once.
pub(super) fn judged(
    sent: &Value,
    limits: Option<DeviationLimits>,
) -> (ModelSettings, Vec<SettingRefused>) {
    let (mut settings, mut refused) = read(sent);
    // Asked before a code is taken out for a number past its limit: what else is wrong
    // with it would go unsaid until the next save.
    let own = AlarmTable::catalog();
    let codes = settings.alarms.iter().flat_map(|alarms| &alarms.codes);
    let of_alarms: Vec<SettingRefused> = codes
        .filter(|alarm| !alarm.code.is_empty())
        .flat_map(|alarm| fleet_alarms::refused(&own, alarm))
        .collect();
    refused.extend(settings.take_refused(limits));
    let mut named: HashSet<String> = refused.iter().map(|why| why.path.clone()).collect();
    refused.extend(
        of_alarms
            .into_iter()
            .filter(|why| named.insert(why.path.clone())),
    );
    (settings, refused)
}

/// `settings` written before, as this build reads them. A value it does not read, as a
/// newer server may have written, is left out and logged rather than costing the model
/// the rest.
#[must_use]
pub fn stored(settings: &Value, model: Uuid) -> ModelSettings {
    let (settings, unread) = read(settings);
    if !unread.is_empty() {
        tracing::warn!(robot_model = %model, ?unread, "stored robot settings not read");
    }
    settings
}

/// What each of `models` sets on its robots, by model id.
///
/// # Errors
/// The database's message.
pub async fn of_models(
    pool: &PgPool,
    models: &[Uuid],
) -> Result<std::collections::HashMap<Uuid, ModelSettings>, String> {
    let rows: Vec<(Uuid, Value)> =
        sqlx::query_as("SELECT id, robot_settings FROM robot_models WHERE id = ANY($1)")
            .bind(models)
            .fetch_all(pool)
            .await
            .map_err(|e| format!("could not read the robot models' settings: {e}"))?;
    Ok(rows
        .into_iter()
        .map(|(id, settings)| (id, stored(&settings, id)))
        .collect())
}

/// Refuses deviation limits a model's stored departure angle would not stay under: a
/// robot turning off its leg by that angle on purpose would stop for it, so the fleet
/// would leave the model's precise drive out of what it hands over.
///
/// # Errors
/// 422, with the smallest heading deviation that would do.
pub(crate) fn check_departure(
    settings: &Value,
    path_mm: Option<i32>,
    heading_deg: Option<i32>,
) -> ApiResult<()> {
    let (mut settings, _) = read(settings);
    let depart = settings.precise_drive.and_then(|drive| drive.depart_urad);
    let refused = settings.take_refused(deviation(path_mm, heading_deg));
    let conflict = SettingRefused::new(limits::DEPART_URAD.path, refusal::CONFLICTS);
    let Some(depart) = depart.filter(|_| refused.contains(&conflict)) else {
        return Ok(());
    };
    let over =
        |deg: &i32| deviation(path_mm, Some(*deg)).is_some_and(|d| d.heading_mrad * 1_000 > depart);
    let least = (1..=180).find(over).unwrap_or(180);
    let depart_deg = (f64::from(depart) / 1e6).to_degrees();
    Err(ApiError::coded(
        StatusCode::UNPROCESSABLE_ENTITY,
        codes::ROBOT_MODEL_HEADING_DEVIATION_WITHIN_DEPARTURE,
        [
            ("depart", format!("{depart_deg:.1}")),
            ("least", least.to_string()),
        ],
        format!(
            "heading_deviation_deg must be at least {least}: the model's settings let a robot \
             depart {depart_deg:.1} degrees off its heading"
        ),
    ))
}

/// The refusal of `refused`, as many of its names in the sentence as fit one.
fn refusal_answer(refused: &[SettingRefused]) -> Response {
    const NAMED: usize = 6;
    let mut names: Vec<&str> = refused
        .iter()
        .take(NAMED)
        .map(|refused| refused.path.as_str())
        .collect();
    if refused.len() > NAMED {
        names.push("…");
    }
    let names = names.join(", ");
    let mut error = ErrorBody::coded(
        codes::ROBOT_MODEL_SETTINGS_REFUSED,
        format!("robot settings refused: {names}"),
    );
    error.reason_params = Some(
        [
            ("count".to_owned(), refused.len().to_string()),
            ("names".to_owned(), names),
        ]
        .into(),
    );
    let body = RobotModelSettingsRefused {
        error,
        refused: refused.iter().map(NamedRefusal::from).collect(),
    };
    (StatusCode::UNPROCESSABLE_ENTITY, Json(body)).into_response()
}

/// How many values one answer names. Past it the body is no console's, and reading it
/// again for each would hold the server.
const MOST_NAMED: usize = 200;

/// The settings `sent` holds, and what of it cannot be read: a key there is none of, a
/// value of another type, one of a set missing. Each is taken out and the rest read
/// again, since reading stops at the first.
fn read(sent: &Value) -> (ModelSettings, Vec<SettingRefused>) {
    // A list would be read as the groups in their order.
    if !sent.is_object() {
        let whole = SettingRefused::new("settings", refusal::OUT_OF_RANGE);
        return (ModelSettings::default(), vec![whole]);
    }
    let mut left = sent.clone();
    let mut refused: Vec<SettingRefused> = Vec::new();
    while refused.len() < MOST_NAMED {
        let steps = match serde_path_to_error::deserialize::<_, ModelSettings>(&left) {
            Ok(settings) => return (settings, refused),
            Err(e) => steps_to(e.path()),
        };
        let why = unread(&left, &steps);
        // What is wrong only because a value of it was taken out is not named again.
        let part_named = refused.iter().any(|named| {
            named
                .path
                .strip_prefix(&why.path)
                .is_some_and(|rest| rest.starts_with('.'))
        });
        if !part_named && !refused.contains(&why) {
            refused.push(why);
        }
        take_out(&mut left, &steps);
    }
    (ModelSettings::default(), refused)
}

/// The keys and indices from the settings down to where reading stopped.
fn steps_to(path: &serde_path_to_error::Path) -> Vec<String> {
    use serde_path_to_error::Segment;

    path.iter()
        .filter_map(|step| match step {
            Segment::Seq { index } => Some(index.to_string()),
            Segment::Map { key } => Some(key.clone()),
            Segment::Enum { variant } => Some(variant.clone()),
            Segment::Unknown => None,
        })
        .collect()
}

/// The value at `steps` of `settings`, named as the check names it, and why it is not
/// read.
fn unread(settings: &Value, steps: &[String]) -> SettingRefused {
    let steps: Vec<&str> = steps.iter().map(String::as_str).collect();
    let path = match steps.as_slice() {
        ["alarms", "codes", index, value @ ..] => {
            let code = settings["alarms"]["codes"]
                .get(index.parse().unwrap_or(usize::MAX))
                .and_then(|alarm| alarm["code"].as_str())
                .filter(|code| !code.is_empty());
            match (code, value) {
                (None, _) | (_, ["code"]) => "alarms.codes".to_owned(),
                (Some(code), value) => ["alarms", code]
                    .into_iter()
                    .chain(value.iter().copied())
                    .collect::<Vec<_>>()
                    .join("."),
            }
        }
        steps => steps
            .iter()
            .filter(|step| step.parse::<usize>().is_err())
            .copied()
            .collect::<Vec<_>>()
            .join("."),
    };
    let reason = if names::named(&path).0 == names::UNKNOWN {
        refusal::UNSUPPORTED
    } else if matches!(steps.as_slice(), [set] if settings[*set].is_object()) {
        // Of a group that reads as a group, only a value it cannot be without.
        refusal::CONFLICTS
    } else {
        refusal::OUT_OF_RANGE
    };
    SettingRefused::new(path, reason)
}

/// Takes the value at `steps` out of `settings`, or the nearest above it that is there.
fn take_out(settings: &mut Value, steps: &[String]) {
    let mut steps = steps;
    while let Some((last, above)) = steps.split_last() {
        let holder = above.iter().try_fold(&mut *settings, |at, step| match at {
            Value::Object(map) => map.get_mut(step),
            Value::Array(list) => list.get_mut(step.parse::<usize>().ok()?),
            _ => None,
        });
        let taken = match holder {
            Some(Value::Object(map)) => map.remove(last),
            Some(Value::Array(list)) => last
                .parse()
                .ok()
                .filter(|at| *at < list.len())
                .map(|at| list.remove(at)),
            _ => None,
        };
        if taken.is_some() {
            return;
        }
        steps = above;
    }
    *settings = json!({});
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What of `sent` is not read, and what is left.
    fn unread_of(sent: &Value) -> (Vec<(String, String)>, Value) {
        let (settings, refused) = read(sent);
        let refused = refused.into_iter().map(|r| (r.path, r.reason)).collect();
        (refused, json!(settings))
    }

    /// Every value that is wrong is named, whatever is wrong with it, and what is right
    /// is still read.
    #[test]
    fn every_value_that_cannot_be_read_is_named() {
        let (refused, left) = unread_of(&json!({
            "start_warning": { "warning_ms": "2 s", "standstill_ms": -1 },
            "panel": { "long_press_ms": 10_000, "colour": "red" },
            "charge_bands": { "low": 20 },
            "docking": { "position_um": 5_000 },
            "battery_temperature": { "warning_c": 50.5, "danger_c": 55, "low_c": "cold" },
            "fork": { "leave": { "within_mm": true }, "wait_ms": 30_000 },
            "alarms": { "codes": [
                { "code": "MOTOR_STALL", "grade": "Loud", "stop": "slowly", "debounce_ms": 5 },
                { "code": "BRAKE_FAULT", "tone": 1 },
                "MOTOR_STALL"
            ] },
            "faces": { "transfer_mrad": [0, "left", 3], "charge_mrad": 3 }
        }));
        let mut named: Vec<(&str, &str)> = refused
            .iter()
            .map(|(path, reason)| (path.as_str(), reason.as_str()))
            .collect();
        named.sort_unstable();
        assert_eq!(
            named,
            [
                ("alarms.BRAKE_FAULT.tone", "unsupported"),
                ("alarms.MOTOR_STALL.grade", "out_of_range"),
                ("alarms.MOTOR_STALL.stop", "out_of_range"),
                ("alarms.codes", "out_of_range"),
                ("battery_temperature.low_c", "out_of_range"),
                ("battery_temperature.warning_c", "out_of_range"),
                ("charge_bands", "unsupported"),
                ("docking", "conflicts"),
                ("faces.charge_mrad", "out_of_range"),
                ("faces.transfer_mrad", "out_of_range"),
                ("fork.leave.within_mm", "out_of_range"),
                ("panel.colour", "unsupported"),
                ("start_warning.standstill_ms", "out_of_range"),
                ("start_warning.warning_ms", "out_of_range"),
            ]
        );
        assert_eq!(left["panel"], json!({ "long_press_ms": 10_000 }));
        assert_eq!(left["fork"]["wait_ms"], 30_000);
        assert_eq!(left["alarms"]["codes"][0]["debounce_ms"], 5);
    }

    #[test]
    fn what_is_no_settings_at_all_is_refused_as_a_whole() {
        for sent in [json!(null), json!([1]), json!("on")] {
            let (refused, left) = unread_of(&sent);
            assert_eq!(
                refused,
                [("settings".to_owned(), "out_of_range".to_owned())]
            );
            assert_eq!(left, json!({}));
        }
        assert_eq!(unread_of(&json!({})), (Vec::new(), json!({})));
    }

    /// A body that is wrong without end is answered, not read without end.
    #[test]
    fn a_body_of_nothing_but_wrong_keys_is_given_up_on() {
        let keys: serde_json::Map<String, Value> = (0..MOST_NAMED * 2)
            .map(|n| (format!("key-{n}"), json!(n)))
            .collect();
        assert_eq!(read(&Value::Object(keys)).1.len(), MOST_NAMED);
    }

    /// The departure angle is judged by the limits as the fleet makes them of whole
    /// degrees: 5 degrees are 87 mrad there, a little under what they are.
    #[test]
    fn a_heading_deviation_no_wider_than_the_departure_angle_is_refused() {
        let settings = json!({ "precise_drive": { "depart_urad": 87_000 } });
        let refused = |heading| match check_departure(&settings, Some(500), heading) {
            Ok(()) => None,
            Err(ApiError::Refused(refusal)) => Some(refusal.params["least"].clone()),
            Err(other) => panic!("{other}"),
        };
        assert_eq!(refused(Some(5)), Some("6".to_owned()));
        assert_eq!(refused(Some(6)), None);
        assert_eq!(refused(None), None, "no limit, nothing to stay under");
        assert!(check_departure(&json!({}), Some(500), Some(1)).is_ok());
    }
}
