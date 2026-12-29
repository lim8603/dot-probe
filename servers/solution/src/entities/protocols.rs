//! `protocols` — direct-communication protocols as organization-owned master
//! data. See ADR-063.
//!
//! A protocol is the equipment↔robot handshake contract: a signal map per
//! direction, a stage sequence and per-stage timeouts (body shape: ADR-061). It
//! is owned by a **customer organization** — the unit at which protocols differ
//! in the field — and the system ships **standard templates** as immutable
//! seed rows (`is_system`): read-only, clone-only, the same idiom as the
//! generic equipment types.
//!
//! Versions: a solution pins `{protocol_id, version}` in its manifest. Editing
//! a protocol whose head version a **non-draft** solution pins bumps the head
//! instead of rewriting it; otherwise the edit lands in place.
//! `protocol_versions` keeps every version's body so an old pin still
//! resolves. Deleting a protocol any solution references is 409.

use std::collections::{HashMap, HashSet};

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::message_codes as codes;
use crate::page::{
    ExactKind, ListSpec, PageParams, Paged, expected_updated_at, fetch_page, json_with_etag,
    stale_or_missing,
};

pub use probe_world::protocol::{
    BEHAVIORS, Branch, ProtocolBody, Signal, SignalMap, SignalRole, Stage, StageAction, TakenOver,
};

/// Reads go through the view so the master list can show how many solutions
/// pin each protocol without a second query per row.
const SPEC: ListSpec = ListSpec {
    table: "protocol_rows",
    sortable: &[
        "name",
        "medium",
        "template",
        "version",
        "referenced_by_count",
        "created_at",
        "updated_at",
    ],
    filter_exact: &[
        ("organization_id", ExactKind::Uuid),
        ("is_system", ExactKind::Bool),
        ("medium", ExactKind::Text),
        ("template", ExactKind::Text),
    ],
    filter_like: &["name"],
};

/// Media a protocol can run over — a property of the protocol, not of the
/// port (ADR-063). `NONE` = the equipment trades no signals with the robot: no
/// PIO module, no communication ID, and stages that are the robot's own actions
/// (ADR-085).
pub const MEDIA: [&str; 3] = ["IR", "RF", "NONE"];
/// Standard templates a protocol starts from; `custom` = authored from the
/// skeleton.
pub const TEMPLATES: [&str; 6] = [
    "transfer",
    "load",
    "bidirectional",
    "door",
    "charger",
    "custom",
];
/// Material flow of a transfer/load handshake. `both` = the port does either
/// and the equipment's answer decides which (ADR-063).
pub const DIRECTIONS: [&str; 3] = ["equipment_to_robot", "robot_to_equipment", "both"];
/// One PIO byte per direction.
const SIGNALS_PER_DIRECTION: usize = 8;

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct Protocol {
    pub id: Uuid,
    pub name: String,
    /// Owner organization; `null` only for system templates.
    pub organization_id: Option<Uuid>,
    /// Seeded standard template: read-only, clone-only.
    pub is_system: bool,
    /// One of [`MEDIA`].
    pub medium: String,
    /// One of [`TEMPLATES`].
    pub template: String,
    /// One of [`DIRECTIONS`]; `null` for door/charger/custom.
    pub direction: Option<String>,
    /// Contact level: `false` = Active High (the default).
    pub active_low: bool,
    /// Head version — what a new pin would take.
    pub version: i32,
    #[sqlx(json)]
    pub body: ProtocolBody,
    /// Solutions that reference this protocol — a manifest pin (any version) or
    /// a placed unit whose port runs it.
    pub referenced_by_count: i64,
    /// The same solutions split by lifecycle.
    #[sqlx(flatten)]
    pub referenced_by: ReferencedBy,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Who references a protocol: a **draft** does so from its overlay and pins at
/// promotion; a **live or retired** solution holds a pin (retired keeps its
/// pins for rollback). What the detail card needs before an edit — a head
/// pinned by a non-draft solution moves to a new version.
#[derive(Debug, Clone, Copy, Serialize, FromRow, ToSchema)]
pub struct ReferencedBy {
    /// Non-draft (live or retired) solutions — these hold a pin.
    #[sqlx(rename = "referenced_by_live")]
    pub live: i64,
    /// Draft solutions — these reference through the overlay only.
    #[sqlx(rename = "referenced_by_draft")]
    pub draft: i64,
}

/// One solution that references a protocol — `GET /protocols/{id}/pins`.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ProtocolReference {
    pub solution_id: Uuid,
    pub solution_name: String,
    /// `draft` | `live` | `retired`.
    pub lifecycle: String,
    pub organization_id: Option<Uuid>,
    /// The pinned version; `null` for a draft, which pins the head at
    /// promotion. Whether an edit bumps the head is exactly "some non-draft
    /// row has `version == head`".
    pub version: Option<i32>,
    /// Equipment placements in the solution's overlay that talk this protocol.
    pub placements: i64,
}

/// One frozen version of a protocol, as a manifest pin resolves it, with its
/// history facts: who saved it, whether it re-published an older version, and
/// how many non-draft solutions pin exactly it (ADR-065). Read from
/// `protocol_version_rows`.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ProtocolVersion {
    pub protocol_id: Uuid,
    pub version: i32,
    pub name: String,
    pub medium: String,
    pub active_low: bool,
    #[sqlx(json)]
    pub body: ProtocolBody,
    /// The version this one re-published, when it came from a restore.
    pub restored_from: Option<i32>,
    pub created_by: Option<Uuid>,
    pub created_by_name: Option<String>,
    pub referenced_by: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertProtocol {
    pub name: String,
    /// Required — there is no global user-authored protocol (ADR-063).
    pub organization_id: Uuid,
    pub medium: String,
    #[serde(default = "default_template")]
    pub template: String,
    pub direction: Option<String>,
    #[serde(default)]
    pub active_low: bool,
    #[serde(default)]
    pub body: ProtocolBody,
}

fn default_template() -> String {
    "custom".to_owned()
}

/// `POST /protocols/{id}/clone` — the copy takes the source's template,
/// direction, contact level and body; name and owner are the caller's.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CloneProtocol {
    pub name: String,
    pub organization_id: Uuid,
    /// Omitted = same medium as the source.
    pub medium: Option<String>,
    /// The caller's labels for a standard template's stage and branch names,
    /// stored name → label. A standard template keeps English names and the
    /// console shows them by locale label; the copy is the organization's own
    /// data and is not looked up again, so it takes the names its author read.
    /// Ignored when the source is not a standard template; a name it does not
    /// list is copied as it is.
    #[serde(default)]
    pub stage_names: HashMap<String, String>,
}

/// `/protocols` routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/protocols", get(list).post(create))
        .route("/protocols/{id}", get(get_one).put(update).delete(delete))
        .route("/protocols/{id}/clone", post(clone))
        .route("/protocols/{id}/pins", get(list_references))
        .route("/protocols/{id}/versions", get(list_versions))
        .route("/protocols/{id}/versions/{version}", get(get_version))
        .route(
            "/protocols/{id}/versions/{version}/restore",
            post(restore_version),
        )
}

fn validation(message: impl Into<String>) -> ApiError {
    ApiError::Validation(message.into())
}

/// A rule the protocol editor lets a person break: the code and the values it
/// names, beside the English sentence.
fn broken<const N: usize>(
    code: &str,
    params: [(&str, String); N],
    message: impl Into<String>,
) -> ApiError {
    ApiError::coded(StatusCode::UNPROCESSABLE_ENTITY, code, params, message)
}

/// A stage of one run: where it stands in the body, as the English sentence
/// names it, and as the editor shows it.
#[derive(Clone)]
struct Step {
    path: String,
    label: String,
}

impl Step {
    /// A rule the stage's action breaks.
    fn broken(&self, code: &str, why: &str) -> ApiError {
        broken(
            code,
            [("stage", self.label.clone())],
            format!("{}.action: {why}", self.path),
        )
    }
}

/// A stage as the editor shows it: its number, after the branch's name in a
/// branch.
fn stage_label(branch: Option<&str>, index: usize) -> String {
    match branch {
        Some(branch) => format!("{branch} · {index}"),
        None => index.to_string(),
    }
}

fn validate_medium(medium: &str) -> ApiResult<()> {
    if MEDIA.contains(&medium) {
        Ok(())
    } else {
        Err(validation(format!("medium must be one of {MEDIA:?}")))
    }
}

/// A protocol over no medium maps no signals: nothing carries them, and a stage
/// that waited on one would wait until it timed out. Nor does the robot wait there for a
/// person who took it over during the transfer: nothing tells the equipment to wait too.
fn validate_medium_fits(medium: &str, body: &ProtocolBody) -> ApiResult<()> {
    let signals = &body.signals;
    if medium == "NONE"
        && !(signals.robot_to_equipment.is_empty() && signals.equipment_to_robot.is_empty())
    {
        return Err(broken(
            codes::PROTOCOL_MEDIUM_NONE_WITH_SIGNALS,
            [],
            "signals: a protocol over medium `NONE` trades no signals with the equipment",
        ));
    }
    if medium == "NONE" && !body.taken_over.is_error() {
        return Err(validation(
            "taken_over: only a protocol that trades signals can wait for a person to finish \
             the transfer",
        ));
    }
    Ok(())
}

/// Stages one run walks at most: the shared stages plus the longest branch.
///
/// A stage that times out raises the alarm coded for its number, and the
/// catalog holds one code per number up to this bound, so a longer run would
/// time out under a code that names another stage or none. See ADR-085.
pub(crate) const MAX_RUN_STAGES: usize = 16;

/// Body rules — every bit unique and within the byte, every name unique
/// within its direction, every stage naming only signals the map defines, and
/// no pause limit: that is a port's, written into the copy the port runs.
pub(crate) fn validate_body(body: &ProtocolBody) -> ApiResult<()> {
    if body.pause_limit_s.is_some() {
        return Err(validation(
            "pause_limit_s is set on the equipment port that runs the protocol, not in the protocol",
        ));
    }
    let robot_names = validate_direction(&body.signals.robot_to_equipment, "robot_to_equipment")?;
    let equipment_names =
        validate_direction(&body.signals.equipment_to_robot, "equipment_to_robot")?;
    validate_stages(&body.stages, &robot_names, &equipment_names, "stages", None)?;
    validate_branches(body, &robot_names, &equipment_names)?;
    validate_run_length(body)?;
    validate_actions(body)?;
    let mut stages = body.stages.iter();
    let mut branched = body.branches.iter().flat_map(|b| &b.stages);
    let transfers = |stage: &Stage| stage.action == Some(StageAction::Transfer);
    let moves_payload = stages.any(transfers) || branched.any(transfers);
    if !body.taken_over.is_error() && !moves_payload {
        return Err(validation(
            "taken_over: a protocol that moves no payload has no transfer to wait in",
        ));
    }
    if body.finish_midway && !moves_payload {
        return Err(validation(
            "finish_midway: a protocol that moves no payload has no transfer to finish",
        ));
    }
    if body.follow_on && !moves_payload {
        return Err(validation(
            "follow_on: a protocol that moves no payload has no transfer to follow on from",
        ));
    }
    Ok(())
}

/// Every run, the shared stages and then one branch, stays within
/// [`MAX_RUN_STAGES`]; stages are numbered along the run, a branch's after the
/// shared ones.
fn validate_run_length(body: &ProtocolBody) -> ApiResult<()> {
    let shared = body.stages.len();
    let runs: Vec<(String, usize)> = if body.branches.is_empty() {
        vec![("stages".to_owned(), shared)]
    } else {
        body.branches
            .iter()
            .enumerate()
            .map(|(i, b)| (format!("branches[{i}].stages"), shared + b.stages.len()))
            .collect()
    };
    match runs.into_iter().find(|(_, len)| *len > MAX_RUN_STAGES) {
        Some((path, len)) => Err(broken(
            codes::PROTOCOL_RUN_TOO_LONG,
            [
                ("count", len.to_string()),
                ("max", MAX_RUN_STAGES.to_string()),
            ],
            format!(
                "{path}: a run walks {len} stages, more than {MAX_RUN_STAGES} — each stage has \
                 its own timeout alarm and there are {MAX_RUN_STAGES} of them"
            ),
        )),
        None => Ok(()),
    }
}

fn validate_stages(
    stages: &[Stage],
    robot_names: &HashSet<&str>,
    equipment_names: &HashSet<&str>,
    prefix: &str,
    branch: Option<&str>,
) -> ApiResult<()> {
    for (index, stage) in stages.iter().enumerate() {
        let path = format!("{prefix}[{index}]");
        if stage.name.trim().is_empty() {
            return Err(broken(
                codes::PROTOCOL_STAGE_NAME_EMPTY,
                [("stage", stage_label(branch, index))],
                format!("{path}.name must not be empty"),
            ));
        }
        if stage.timeout_s == 0 {
            return Err(validation(format!("{path}.timeout_s must be at least 1")));
        }
        validate_stage_signals(&stage.expect, equipment_names, &format!("{path}.expect"))?;
        validate_stage_signals(
            &stage.expect_off,
            equipment_names,
            &format!("{path}.expect_off"),
        )?;
        if let Some(name) = stage.expect_off.iter().find(|n| stage.expect.contains(n)) {
            return Err(broken(
                codes::PROTOCOL_STAGE_EXPECT_ON_AND_OFF,
                [
                    ("stage", stage_label(branch, index)),
                    ("signal", name.clone()),
                ],
                format!("{path}: {name} is expected both on and off"),
            ));
        }
        validate_stage_signals(&stage.output, robot_names, &format!("{path}.output"))?;
    }
    Ok(())
}

/// Robot actions along every path a run can take: the shared stages, then
/// each branch's. Along one path each action comes at most once and in the
/// order of [`StageAction`], and the transfer is started before it is awaited,
/// so the executor never waits for a device it did not run. A path that starts
/// the transfer also awaits it: a run ends reporting the payload arrived, which
/// only the awaiting stage establishes.
///
/// A path moves a payload or charges, never both. One that closes the charge
/// contactor opens it again before it ends, and opens only what it closed: a
/// robot never drives away still wired to the charger. The contactor opens once
/// the charger's output is off, which only a signal with the `charging` role
/// says, so a body that charges carries one.
#[allow(
    clippy::too_many_lines,
    reason = "one rule per arm, walked along each run in one pass"
)]
fn validate_actions(body: &ProtocolBody) -> ApiResult<()> {
    let shared = body.stages.iter().enumerate().map(|(i, st)| {
        let at = Step {
            path: format!("stages[{i}]"),
            label: stage_label(None, i),
        };
        (at, st.action)
    });
    let paths: Vec<Vec<(Step, Option<StageAction>)>> = if body.branches.is_empty() {
        vec![shared.collect()]
    } else {
        body.branches
            .iter()
            .enumerate()
            .map(|(b, branch)| {
                shared
                    .clone()
                    .chain(branch.stages.iter().enumerate().map(move |(i, st)| {
                        let at = Step {
                            path: format!("branches[{b}].stages[{i}]"),
                            label: stage_label(Some(&branch.name), i),
                        };
                        (at, st.action)
                    }))
                    .collect()
            })
            .collect()
    };
    let mut charges = false;
    for path in paths {
        let mut last: Option<StageAction> = None;
        let mut moved = false;
        let mut unawaited: Option<Step> = None;
        let mut connected: Option<Step> = None;
        for (at, action) in path {
            let Some(action) = action else { continue };
            if last.is_some_and(|l| l >= action) {
                return Err(at.broken(
                    codes::PROTOCOL_ACTION_ORDER,
                    "a run does each of dock, transfer, transfer_done, charge_connect, \
                     charge_disconnect, undock and pass at most once and in that order",
                ));
            }
            if action == StageAction::TransferDone && last.is_none_or(|l| l < StageAction::Transfer)
            {
                return Err(at.broken(
                    codes::PROTOCOL_TRANSFER_DONE_EARLY,
                    "transfer_done waits for a transfer the run has not started",
                ));
            }
            let charging = matches!(
                action,
                StageAction::ChargeConnect | StageAction::ChargeDisconnect
            );
            if charging && moved {
                return Err(at.broken(
                    codes::PROTOCOL_MOVE_AND_CHARGE,
                    "a run moves a payload or charges, never both",
                ));
            }
            if action == StageAction::ChargeDisconnect && connected.is_none() {
                return Err(at.broken(
                    codes::PROTOCOL_DISCONNECT_UNCONNECTED,
                    "charge_disconnect opens a contactor the run has not closed",
                ));
            }
            match action {
                StageAction::Transfer => {
                    moved = true;
                    unawaited = Some(at);
                }
                StageAction::TransferDone => unawaited = None,
                StageAction::ChargeConnect => {
                    charges = true;
                    connected = Some(at);
                }
                StageAction::ChargeDisconnect => connected = None,
                StageAction::Dock | StageAction::Undock | StageAction::Pass => {}
            }
            last = Some(action);
        }
        if let Some(at) = unawaited {
            return Err(at.broken(
                codes::PROTOCOL_TRANSFER_UNAWAITED,
                "the run starts the transfer and ends without a transfer_done stage awaiting it",
            ));
        }
        if let Some(at) = connected {
            return Err(at.broken(
                codes::PROTOCOL_CHARGE_LEFT_CONNECTED,
                "the run closes the charge contactor and ends without a charge_disconnect stage \
                 opening it",
            ));
        }
    }
    if charges
        && !body
            .signals
            .equipment_to_robot
            .iter()
            .any(|s| s.role == Some(SignalRole::Charging))
    {
        return Err(broken(
            codes::PROTOCOL_CHARGE_NEEDS_CHARGING_ROLE,
            [],
            "signals.equipment_to_robot: a run that charges needs a signal with the charging \
             role — the contactor opens only once the charger's output is off",
        ));
    }
    Ok(())
}

/// Branch rules. Two of them exist so a run can always tell which way it went:
/// a branch with no `when` is never chosen, and two branches sharing a `when`
/// leave the choice ambiguous the moment the equipment answers.
///
/// The way is settled at the contact node, before the robot does anything at
/// the equipment: the shared stages carry no action, and each branch names the
/// equipment's material by the stage that starts its transfer, which is where
/// the robot reads the branch's way (on = the equipment hands the payload over).
/// See ADR-085.
#[allow(
    clippy::too_many_lines,
    reason = "one rule per arm, checked branch by branch"
)]
fn validate_branches(
    body: &ProtocolBody,
    robot_names: &HashSet<&str>,
    equipment_names: &HashSet<&str>,
) -> ApiResult<()> {
    if body.branches.is_empty() {
        return Ok(());
    }
    if let Some(index) = body.stages.iter().position(|st| st.action.is_some()) {
        return Err(broken(
            codes::PROTOCOL_SHARED_STAGE_ACTION,
            [("stage", stage_label(None, index))],
            format!(
                "stages[{index}].action: a shared stage of a bidirectional protocol does \
                 nothing at the equipment — the robot moves only once a branch has told it which \
                 way"
            ),
        ));
    }
    let material = body
        .signals
        .equipment_to_robot
        .iter()
        .find(|s| s.role == Some(SignalRole::Material))
        .ok_or_else(|| {
            broken(
                codes::PROTOCOL_NEEDS_MATERIAL_ROLE,
                [],
                "signals.equipment_to_robot: a bidirectional protocol needs the material \
                 role — the equipment's material is what says which way a branch goes",
            )
        })?;
    let mut keys = HashSet::new();
    let mut conditions: Vec<Vec<&str>> = Vec::with_capacity(body.branches.len());
    for (index, branch) in body.branches.iter().enumerate() {
        let path = format!("branches[{index}]");
        if branch.key.trim().is_empty() {
            return Err(validation(format!("{path}.key must not be empty")));
        }
        if !keys.insert(branch.key.as_str()) {
            return Err(validation(format!(
                "{path}.key `{}` is used more than once",
                branch.key
            )));
        }
        if branch.name.trim().is_empty() {
            return Err(validation(format!("{path}.name must not be empty")));
        }
        let label = [("branch", branch.name.clone())];
        if branch.when.is_empty() {
            return Err(broken(
                codes::PROTOCOL_BRANCH_NO_CONDITION,
                label,
                format!(
                    "{path}.when must name at least one equipment signal — a branch \
                     with no condition is never taken"
                ),
            ));
        }
        validate_stage_signals(&branch.when, equipment_names, &format!("{path}.when"))?;
        if branch.stages.is_empty() {
            return Err(broken(
                codes::PROTOCOL_BRANCH_NO_STAGES,
                label,
                format!("{path}.stages must not be empty"),
            ));
        }
        // Fast equipment answers past the shared stages, and that answer can only
        // pick a branch whose first stage it matches. A first stage that does not
        // expect the `when` signals leaves the branch unreachable at that moment.
        if let Some(name) = branch
            .when
            .iter()
            .find(|n| !branch.stages[0].expect.contains(n))
        {
            return Err(broken(
                codes::PROTOCOL_BRANCH_FIRST_STAGE_EXPECT,
                [("branch", branch.name.clone()), ("signal", name.clone())],
                format!(
                    "{path}.stages[0].expect must include {name} — the branch is picked on \
                     the answer its first stage expects"
                ),
            ));
        }
        validate_stages(
            &branch.stages,
            robot_names,
            equipment_names,
            &format!("{path}.stages"),
            Some(&branch.name),
        )?;
        let until_transfer = branch
            .stages
            .iter()
            .position(|st| st.action == Some(StageAction::Transfer))
            .map_or(branch.stages.len(), |i| i + 1);
        let names_material = branch.stages[..until_transfer]
            .iter()
            .any(|st| st.expect.contains(&material.name) || st.expect_off.contains(&material.name));
        if !names_material {
            return Err(broken(
                codes::PROTOCOL_BRANCH_MATERIAL_UNNAMED,
                [
                    ("branch", branch.name.clone()),
                    ("signal", material.name.clone()),
                ],
                format!(
                    "{path}.stages: expect {0} on or off by the stage that starts the transfer \
                     — whether the equipment holds the material then is the branch's way",
                    material.name
                ),
            ));
        }

        let mut condition: Vec<&str> = branch.when.iter().map(String::as_str).collect();
        condition.sort_unstable();
        if conditions.contains(&condition) {
            return Err(broken(
                codes::PROTOCOL_BRANCH_CONDITION_REPEATED,
                label,
                format!(
                    "{path}.when repeats another branch's condition — the equipment's \
                     answer would not say which branch to take"
                ),
            ));
        }
        conditions.push(condition);
    }
    Ok(())
}

fn validate_direction<'a>(signals: &'a [Signal], direction: &str) -> ApiResult<HashSet<&'a str>> {
    if signals.len() > SIGNALS_PER_DIRECTION {
        return Err(validation(format!(
            "signals.{direction} holds at most {SIGNALS_PER_DIRECTION} signals"
        )));
    }
    let mut bits = HashSet::new();
    let mut names = HashSet::new();
    let mut roles = HashSet::new();
    for signal in signals {
        let path = format!("signals.{direction}[{}]", signal.name);
        if signal.name.trim().is_empty() {
            return Err(broken(
                codes::PROTOCOL_SIGNAL_NAME_EMPTY,
                [("bit", signal.bit.to_string())],
                format!("signals.{direction}: name must not be empty"),
            ));
        }
        if usize::from(signal.bit) >= SIGNALS_PER_DIRECTION {
            return Err(validation(format!("{path}.bit must be 0..=7")));
        }
        if !BEHAVIORS.contains(&signal.behavior.as_str()) {
            return Err(validation(format!(
                "{path}.behavior must be one of {BEHAVIORS:?}"
            )));
        }
        let this_signal = [("signal", signal.name.clone())];
        if !bits.insert(signal.bit) {
            return Err(broken(
                codes::PROTOCOL_SIGNAL_BIT_TAKEN,
                [
                    ("signal", signal.name.clone()),
                    ("bit", signal.bit.to_string()),
                ],
                format!("{path}: bit {} is taken", signal.bit),
            ));
        }
        if !names.insert(signal.name.as_str()) {
            return Err(broken(
                codes::PROTOCOL_SIGNAL_NAME_DUPLICATE,
                this_signal,
                format!("{path}: duplicate signal name"),
            ));
        }
        if let Some(role) = signal.role {
            validate_role(role, signal, direction, &path)?;
            if !roles.insert(role) {
                return Err(broken(
                    codes::PROTOCOL_SIGNAL_ROLE_TAKEN,
                    this_signal,
                    format!("{path}.role: another signal of {direction} already has this role"),
                ));
            }
        }
    }
    Ok(names)
}

/// A role names a signal the executor reads by meaning, so it must sit on the
/// side that sends it and on a signal that behaves that way: the robot has
/// only its own error to send, the payload sensor, the charger's output and
/// the door's open and closed signals mirror a state, and pause and error are
/// faults.
fn validate_role(role: SignalRole, signal: &Signal, direction: &str, path: &str) -> ApiResult<()> {
    let this_signal = [("signal", signal.name.clone())];
    if direction == "robot_to_equipment" && role != SignalRole::Error {
        return Err(broken(
            codes::PROTOCOL_ROBOT_ROLE_NOT_ERROR,
            this_signal,
            format!("{path}.role: a robot signal can only be the robot's error"),
        ));
    }
    let behavior = match role {
        SignalRole::Material
        | SignalRole::Charging
        | SignalRole::DoorOpen
        | SignalRole::DoorClosed => "STATE_MIRROR",
        SignalRole::Pause | SignalRole::Error => "FAULT",
    };
    if signal.behavior != behavior {
        let code = if behavior == "FAULT" {
            codes::PROTOCOL_ROLE_NEEDS_FAULT
        } else {
            codes::PROTOCOL_ROLE_NEEDS_STATE_MIRROR
        };
        return Err(broken(
            code,
            this_signal,
            format!("{path}.role needs behavior {behavior}"),
        ));
    }
    Ok(())
}

fn validate_stage_signals(
    referenced: &[String],
    known: &HashSet<&str>,
    path: &str,
) -> ApiResult<()> {
    let mut seen = HashSet::new();
    for name in referenced {
        if !known.contains(name.as_str()) {
            return Err(validation(format!("{path}: unknown signal {name}")));
        }
        if !seen.insert(name.as_str()) {
            return Err(validation(format!("{path}: duplicate signal {name}")));
        }
    }
    Ok(())
}

fn validate(body: &UpsertProtocol) -> ApiResult<()> {
    if body.name.trim().is_empty() {
        return Err(validation("name must not be empty"));
    }
    validate_medium(&body.medium)?;
    if !TEMPLATES.contains(&body.template.as_str()) {
        return Err(validation(format!("template must be one of {TEMPLATES:?}")));
    }
    if let Some(direction) = &body.direction
        && !DIRECTIONS.contains(&direction.as_str())
    {
        return Err(validation(format!(
            "direction must be one of {DIRECTIONS:?}"
        )));
    }
    // Branches and `both` are the same statement made twice — a body that forks
    // without saying so reads as one-way on every list and grid.
    let is_both = body.direction.as_deref() == Some("both");
    if is_both && body.body.branches.is_empty() {
        return Err(validation(
            "direction `both` needs branches — which way an exchange went is \
             the equipment's answer, and nothing here reads it",
        ));
    }
    if !is_both && !body.body.branches.is_empty() {
        return Err(validation("branches are only for direction `both`"));
    }
    validate_medium_fits(&body.medium, &body.body)?;
    validate_body(&body.body)?;
    validate_door_template(&body.template, &body.body)
}

/// A door's protocol drives the robot through it, and only a door's does: the
/// robot runs the stages before the pass in front of the door and the ones
/// after it past the door, so a door template without one has no place to
/// open from, and a pass anywhere else has no door. Passing a door is all a
/// door's run does: once, with no other action. See ADR-102.
fn validate_door_template(template: &str, body: &ProtocolBody) -> ApiResult<()> {
    let actions: Vec<StageAction> = body
        .stages
        .iter()
        .chain(body.branches.iter().flat_map(|b| &b.stages))
        .filter_map(|st| st.action)
        .collect();
    let passes = actions.iter().filter(|a| **a == StageAction::Pass).count();
    match (template == "door", passes) {
        (true, 1) if actions.len() == 1 => Ok(()),
        (false, 0) => Ok(()),
        (true, 1) => Err(broken(
            codes::PROTOCOL_DOOR_DOES_MORE,
            [],
            "stages: a door's run passes the door and does nothing else — no other action",
        )),
        (true, _) => Err(broken(
            codes::PROTOCOL_DOOR_NEEDS_ONE_PASS,
            [],
            "stages: a door's protocol has exactly one stage with the pass action — \
             the robot opens the door before it and closes it after it",
        )),
        (false, _) => Err(broken(
            codes::PROTOCOL_PASS_ONLY_FOR_DOOR,
            [],
            "stages: only a door's protocol has a stage with the pass action",
        )),
    }
}

async fn fetch(state: &AppState, id: Uuid) -> ApiResult<Option<Protocol>> {
    Ok(
        sqlx::query_as::<_, Protocol>("SELECT * FROM protocol_rows WHERE id = $1")
            .bind(id)
            .fetch_optional(&state.pool)
            .await?,
    )
}

/// Whether a non-draft solution pins `id` at its head version — the case where
/// an edit must become a new version rather than rewrite the pinned one.
///
/// Locks the head row inside `tx` and decides under the lock. Promotion locks the
/// heads it pins for share before it publishes the pins, so an edit either waits
/// for the promotion and then finds its pin, or commits first and the promotion
/// sees the rewrite. Deciding before the lock would let a pin land between the
/// decision and the rewrite of the pinned version. See ADR-065.
async fn head_pinned_by_non_draft(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
) -> ApiResult<bool> {
    let version: i32 = sqlx::query_scalar("SELECT version FROM protocols WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or(ApiError::NotFound)?;
    let pin = json!([{ "protocol_id": id, "version": version }]);
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT 1 FROM solutions
            WHERE lifecycle <> 'draft' AND protocol_pins @> $1::jsonb
         )",
    )
    .bind(pin)
    .fetch_one(&mut **tx)
    .await?)
}

/// Write (or refresh) the snapshot row of `version` inside `tx` — content plus
/// who saved it and, for a restore, which version it re-published.
async fn snapshot(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
    version: i32,
    user: Uuid,
    restored_from: Option<i32>,
) -> ApiResult<()> {
    sqlx::query(
        "INSERT INTO protocol_versions
            (protocol_id, version, name, medium, active_low, body, created_by, restored_from)
         SELECT id, $2, name, medium, active_low, body, $3, $4 FROM protocols WHERE id = $1
         ON CONFLICT (protocol_id, version) DO UPDATE SET
            name = EXCLUDED.name, medium = EXCLUDED.medium,
            active_low = EXCLUDED.active_low, body = EXCLUDED.body,
            created_by = EXCLUDED.created_by, restored_from = EXCLUDED.restored_from,
            created_at = now()",
    )
    .bind(id)
    .bind(version)
    .bind(user)
    .bind(restored_from)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<Protocol>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    let row = fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
    Ok(json_with_etag(row.updated_at, row))
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<UpsertProtocol>,
) -> ApiResult<(StatusCode, Json<Protocol>)> {
    validate(&body)?;
    let mut tx = state.pool.begin().await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO protocols
            (name, organization_id, medium, template, direction, active_low, body)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         RETURNING id",
    )
    .bind(body.name.trim())
    .bind(body.organization_id)
    .bind(&body.medium)
    .bind(&body.template)
    .bind(&body.direction)
    .bind(body.active_low)
    .bind(sqlx::types::Json(&body.body))
    .fetch_one(&mut *tx)
    .await?;
    snapshot(&mut tx, id, 1, user.user_id, None).await?;
    tx.commit().await?;
    let row = fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    user: AuthUser,
    Json(body): Json<UpsertProtocol>,
) -> ApiResult<Response> {
    let expected = expected_updated_at(&headers)?;
    validate(&body)?;
    let current = fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
    if current.is_system {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::PROTOCOL_STANDARD_READONLY,
            [],
            "standard template is read-only — clone it",
        ));
    }
    // A pinned head must stay what the non-draft solution pinned: the edit
    // becomes the next version. An unpinned head is rewritten in place.
    let mut tx = state.pool.begin().await?;
    let bump = i32::from(head_pinned_by_non_draft(&mut tx, id).await?);
    let updated: Option<i32> = sqlx::query_scalar(
        "UPDATE protocols SET
            name = $2, organization_id = $3, medium = $4, template = $5, direction = $6,
            active_low = $7, body = $8, version = version + $9, updated_at = now()
         WHERE id = $1 AND ($10::timestamptz IS NULL OR updated_at = $10)
         RETURNING version",
    )
    .bind(id)
    .bind(body.name.trim())
    .bind(body.organization_id)
    .bind(&body.medium)
    .bind(&body.template)
    .bind(&body.direction)
    .bind(body.active_low)
    .bind(sqlx::types::Json(&body.body))
    .bind(bump)
    .bind(expected)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(version) = updated else {
        tx.rollback().await?;
        return Err(stale_or_missing(&state.pool, SPEC.table, id).await);
    };
    snapshot(&mut tx, id, version, user.user_id, None).await?;
    tx.commit().await?;
    let row = fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
    Ok(json_with_etag(row.updated_at, row))
}

/// `POST /protocols/{id}/versions/{version}/restore` — the old snapshot's
/// content becomes the head again (ADR-065): a pinned head moves to
/// `head + 1`, an unpinned one is rewritten in place; either way the resulting
/// snapshot says `restored_from`. No body. Pins do not move; owner, template
/// and direction stay the head's. 409 for a standard template or when
/// `version` is already the head.
async fn restore_version(
    State(state): State<AppState>,
    Path((id, version)): Path<(Uuid, i32)>,
    user: AuthUser,
) -> ApiResult<Response> {
    let current = fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
    if current.is_system {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::PROTOCOL_STANDARD_READONLY,
            [],
            "standard template is read-only — clone it",
        ));
    }
    if version == current.version {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::PROTOCOL_ALREADY_HEAD,
            [],
            "this is already the head version — nothing to restore",
        ));
    }
    let from = sqlx::query_as::<_, ProtocolVersion>(
        "SELECT * FROM protocol_version_rows WHERE protocol_id = $1 AND version = $2",
    )
    .bind(id)
    .bind(version)
    .fetch_optional(&state.pool)
    .await?
    .ok_or(ApiError::NotFound)?;
    let mut tx = state.pool.begin().await?;
    let bump = i32::from(head_pinned_by_non_draft(&mut tx, id).await?);
    let new_version: i32 = sqlx::query_scalar(
        "UPDATE protocols SET
            name = $2, medium = $3, active_low = $4, body = $5,
            version = version + $6, updated_at = now()
         WHERE id = $1
         RETURNING version",
    )
    .bind(id)
    .bind(&from.name)
    .bind(&from.medium)
    .bind(from.active_low)
    .bind(sqlx::types::Json(&from.body))
    .bind(bump)
    .fetch_one(&mut *tx)
    .await?;
    snapshot(&mut tx, id, new_version, user.user_id, Some(version)).await?;
    tx.commit().await?;
    let row = fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
    Ok(json_with_etag(row.updated_at, row))
}

async fn delete(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    let expected = expected_updated_at(&headers)?;
    let current = fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
    if current.is_system {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::PROTOCOL_STANDARD_UNDELETABLE,
            [],
            "standard template cannot be deleted",
        ));
    }
    if current.referenced_by_count > 0 {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::PROTOCOL_REFERENCED,
            [("count", current.referenced_by_count.to_string())],
            format!(
                "protocol is referenced by {} solution(s)",
                current.referenced_by_count
            ),
        ));
    }
    let result = sqlx::query(
        "DELETE FROM protocols
         WHERE id = $1 AND ($2::timestamptz IS NULL OR updated_at = $2)",
    )
    .bind(id)
    .bind(expected)
    .execute(&state.pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(stale_or_missing(&state.pool, SPEC.table, id).await);
    }
    Ok(StatusCode::NO_CONTENT)
}

/// `body` with each stage and branch name `labels` lists replaced by its label
/// (trimmed); the rest of the body is untouched.
fn labelled_stage_names(body: &ProtocolBody, labels: &HashMap<String, String>) -> ProtocolBody {
    let label = |name: &mut String| {
        if let Some(text) = labels.get(name.as_str()) {
            text.trim().clone_into(name);
        }
    };
    let mut renamed = body.clone();
    for stage in &mut renamed.stages {
        label(&mut stage.name);
    }
    for branch in &mut renamed.branches {
        label(&mut branch.name);
        for stage in &mut branch.stages {
            label(&mut stage.name);
        }
    }
    renamed
}

/// Clone — how a standard template becomes an organization's own protocol
/// (ADR-063), and how any protocol is forked. The copy starts at version 1.
async fn clone(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    user: AuthUser,
    Json(body): Json<CloneProtocol>,
) -> ApiResult<(StatusCode, Json<Protocol>)> {
    if body.name.trim().is_empty() {
        return Err(validation("name must not be empty"));
    }
    if let Some(medium) = &body.medium {
        validate_medium(medium)?;
    }
    let source = fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
    let medium = body.medium.unwrap_or(source.medium);
    validate_medium_fits(&medium, &source.body)?;
    let copied = if source.is_system && !body.stage_names.is_empty() {
        let renamed = labelled_stage_names(&source.body, &body.stage_names);
        validate_body(&renamed)?;
        renamed
    } else {
        source.body
    };
    let mut tx = state.pool.begin().await?;
    // The copy is the row that was checked: reading the source again here would
    // copy an edit that landed after the check, past the medium's rule.
    let new_id: Uuid = sqlx::query_scalar(
        "INSERT INTO protocols
            (name, organization_id, medium, template, direction, active_low, body)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         RETURNING id",
    )
    .bind(body.name.trim())
    .bind(body.organization_id)
    .bind(&medium)
    .bind(&source.template)
    .bind(&source.direction)
    .bind(source.active_low)
    .bind(sqlx::types::Json(&copied))
    .fetch_one(&mut *tx)
    .await?;
    snapshot(&mut tx, new_id, 1, user.user_id, None).await?;
    tx.commit().await?;
    let row = fetch(&state, new_id).await?.ok_or(ApiError::NotFound)?;
    Ok((StatusCode::CREATED, Json(row)))
}

/// `GET /protocols/{id}/pins` — every solution that references the protocol,
/// live first, then retired, then drafts, each group by name. A solution
/// counts when its manifest pins the protocol or its overlay places a unit
/// whose port runs it.
async fn list_references(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<ProtocolReference>>> {
    fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
    // `jsonb_array_elements` raises on a non-array, so the overlay's
    // `equipments` is guarded with CASE rather than a WHERE the planner may
    // reorder. A placement reaches the protocol through the unit's ports
    // (ADR-063) — one placement counts once however many of its ports run the
    // protocol.
    let rows = sqlx::query_as::<_, ProtocolReference>(
        "WITH placements AS (
            SELECT o.solution_id, count(*) AS placements
              FROM overlays o,
                   jsonb_array_elements(CASE WHEN jsonb_typeof(o.data->'equipments') = 'array'
                                             THEN o.data->'equipments' ELSE '[]'::jsonb END) e
              JOIN equipments eq ON eq.id = (e->>'equipment_id')::uuid
             WHERE EXISTS (
                   SELECT 1 FROM jsonb_array_elements(
                            CASE WHEN jsonb_typeof(eq.ports) = 'array'
                                 THEN eq.ports ELSE '[]'::jsonb END) port
                    WHERE port->'direct_comm'->>'protocol_id' = $1::text)
             GROUP BY o.solution_id
         )
         SELECT s.id AS solution_id,
                s.name AS solution_name,
                s.lifecycle,
                s.organization_id,
                (SELECT (pin->>'version')::int FROM jsonb_array_elements(s.protocol_pins) pin
                  WHERE pin->>'protocol_id' = $1::text LIMIT 1) AS version,
                coalesce(pl.placements, 0) AS placements
           FROM solutions s
           LEFT JOIN placements pl ON pl.solution_id = s.id
          WHERE pl.solution_id IS NOT NULL
             OR s.protocol_pins @> jsonb_build_array(jsonb_build_object('protocol_id', $1::text))
          ORDER BY (s.lifecycle = 'live') DESC, (s.lifecycle = 'retired') DESC, s.name",
    )
    .bind(id)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

async fn list_versions(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<ProtocolVersion>>> {
    fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
    let rows = sqlx::query_as::<_, ProtocolVersion>(
        "SELECT * FROM protocol_version_rows WHERE protocol_id = $1 ORDER BY version",
    )
    .bind(id)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

/// `GET /protocols/{id}/versions/{version}` — what a manifest pin resolves to.
async fn get_version(
    State(state): State<AppState>,
    Path((id, version)): Path<(Uuid, i32)>,
) -> ApiResult<Json<ProtocolVersion>> {
    let row = sqlx::query_as::<_, ProtocolVersion>(
        "SELECT * FROM protocol_version_rows WHERE protocol_id = $1 AND version = $2",
    )
    .bind(id)
    .bind(version)
    .fetch_optional(&state.pool)
    .await?
    .ok_or(ApiError::NotFound)?;
    Ok(Json(row))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signal(bit: u8, name: &str) -> Signal {
        Signal {
            bit,
            name: name.to_owned(),
            behavior: "LEVEL_HOLD".to_owned(),
            role: None,
        }
    }

    fn body(stages: Vec<Stage>) -> ProtocolBody {
        ProtocolBody {
            signals: SignalMap {
                robot_to_equipment: vec![signal(0, "VALID"), signal(1, "TR_REQ")],
                equipment_to_robot: vec![signal(0, "L_REQ"), signal(1, "U_REQ")],
            },
            stages,
            branches: Vec::new(),
            pause_limit_s: None,
            taken_over: TakenOver::Error,
            finish_midway: false,
            follow_on: false,
        }
    }

    fn stage(expect: &[&str], output: &[&str]) -> Stage {
        Stage {
            name: "s".to_owned(),
            expect: expect.iter().map(|s| (*s).to_owned()).collect(),
            expect_off: Vec::new(),
            output: output.iter().map(|s| (*s).to_owned()).collect(),
            timeout_s: 10,
            action: None,
        }
    }

    fn acting(action: StageAction) -> Stage {
        Stage {
            action: Some(action),
            ..stage(&[], &["VALID"])
        }
    }

    fn with_roles() -> ProtocolBody {
        let mut b = body(vec![stage(&[], &["VALID"])]);
        b.signals.equipment_to_robot.push(Signal {
            bit: 4,
            name: "MAT".to_owned(),
            behavior: "STATE_MIRROR".to_owned(),
            role: Some(SignalRole::Material),
        });
        b.signals.equipment_to_robot.push(Signal {
            bit: 5,
            name: "PAUSE".to_owned(),
            behavior: "FAULT".to_owned(),
            role: Some(SignalRole::Pause),
        });
        b.signals.robot_to_equipment.push(Signal {
            bit: 7,
            name: "ERROR".to_owned(),
            behavior: "FAULT".to_owned(),
            role: Some(SignalRole::Error),
        });
        b
    }

    /// The pause limit belongs to a port; an authored body that names one,
    /// even 0 s, is refused rather than carried to every port that runs it.
    #[test]
    fn an_authored_body_names_no_pause_limit() {
        let mut limited = with_roles();
        limited.pause_limit_s = Some(0);
        let refused = validate_body(&limited).unwrap_err();
        assert!(refused.to_string().contains("pause_limit_s"), "{refused}");
        limited.pause_limit_s = Some(90);
        assert!(validate_body(&limited).is_err());
    }

    /// A role is how the executor finds the payload sensor and the fault
    /// signals, so a role on the wrong side, on a signal that does not behave
    /// that way, or on two signals at once would mislead it.
    #[test]
    fn a_role_sits_once_on_the_side_and_behaviour_it_means() {
        assert!(validate_body(&with_roles()).is_ok());

        let mut wrong_behaviour = with_roles();
        wrong_behaviour.signals.equipment_to_robot[2].behavior = "LEVEL_HOLD".to_owned();
        assert!(validate_body(&wrong_behaviour).is_err());

        let mut robot_material = with_roles();
        robot_material.signals.robot_to_equipment[2].role = Some(SignalRole::Material);
        robot_material.signals.robot_to_equipment[2].behavior = "STATE_MIRROR".to_owned();
        assert!(validate_body(&robot_material).is_err());

        let mut twice = with_roles();
        twice.signals.equipment_to_robot[3].role = Some(SignalRole::Material);
        twice.signals.equipment_to_robot[3].behavior = "STATE_MIRROR".to_owned();
        assert!(validate_body(&twice).is_err());
    }

    #[test]
    fn expect_off_names_equipment_signals_the_stage_does_not_expect_on() {
        let mut ok = with_roles();
        ok.stages[0].expect_off = vec!["MAT".to_owned()];
        assert!(validate_body(&ok).is_ok());

        let mut robot_signal = with_roles();
        robot_signal.stages[0].expect_off = vec!["VALID".to_owned()];
        assert!(validate_body(&robot_signal).is_err());

        let mut both_ways = with_roles();
        both_ways.stages[0].expect = vec!["MAT".to_owned()];
        both_ways.stages[0].expect_off = vec!["MAT".to_owned()];
        assert!(validate_body(&both_ways).is_err());
    }

    /// Every path a run can take does each action at most once, in order, and
    /// never awaits a transfer it has not started.
    #[test]
    fn actions_come_once_and_in_order_along_every_path() {
        use StageAction::{Dock, Transfer, TransferDone, Undock};
        let ordered = body(vec![
            acting(Dock),
            acting(Transfer),
            acting(TransferDone),
            acting(Undock),
        ]);
        assert!(validate_body(&ordered).is_ok());
        assert!(validate_body(&body(vec![acting(Undock), acting(Dock)])).is_err());
        assert!(validate_body(&body(vec![acting(Dock), acting(Dock)])).is_err());
        assert!(validate_body(&body(vec![acting(Dock), acting(TransferDone)])).is_err());

        // Each branch is a path of its own after the shared stages.
        let mut forked = forked();
        for b in &mut forked.branches {
            b.stages.extend([
                acting(Dock),
                acting(Transfer),
                acting(TransferDone),
                acting(Undock),
            ]);
        }
        assert!(validate_body(&forked).is_ok());

        let mut docks_twice = forked;
        docks_twice.branches[1].stages.insert(1, acting(Dock));
        assert!(validate_body(&docks_twice).is_err());
    }

    /// A body that charges, with the charger's output marked by its role.
    fn charging(stages: Vec<Stage>) -> ProtocolBody {
        let mut b = body(stages);
        b.signals.equipment_to_robot.push(Signal {
            bit: 2,
            name: "CHARGING".to_owned(),
            behavior: "STATE_MIRROR".to_owned(),
            role: Some(SignalRole::Charging),
        });
        b
    }

    /// A run that closes the charge contactor opens it before it ends, opens
    /// only what it closed, never also moves a payload, and knows the charger's
    /// output by its role: a robot never leaves still wired to the charger, nor
    /// breaks a live current.
    #[test]
    fn a_run_that_charges_opens_what_it_closed_and_moves_no_payload() {
        use StageAction::{ChargeConnect, ChargeDisconnect, Dock, Transfer, TransferDone, Undock};
        let ordered = || {
            vec![
                acting(Dock),
                acting(ChargeConnect),
                acting(ChargeDisconnect),
                acting(Undock),
            ]
        };
        assert!(validate_body(&charging(ordered())).is_ok());

        assert!(
            refusal(&charging(vec![acting(Dock), acting(ChargeConnect)]))
                .contains("without a charge_disconnect")
        );
        assert!(refusal(&charging(vec![acting(ChargeDisconnect)])).contains("has not closed"));
        assert!(
            validate_body(&charging(vec![
                acting(ChargeDisconnect),
                acting(ChargeConnect)
            ]))
            .is_err()
        );
        assert!(
            refusal(&charging(vec![
                acting(Transfer),
                acting(TransferDone),
                acting(ChargeConnect),
                acting(ChargeDisconnect),
            ]))
            .contains("never both")
        );
        assert!(refusal(&body(ordered())).contains("charging role"));

        let mut robot_side = charging(ordered());
        robot_side.signals.equipment_to_robot.pop();
        robot_side.signals.robot_to_equipment.push(Signal {
            bit: 2,
            name: "CHARGING".to_owned(),
            behavior: "STATE_MIRROR".to_owned(),
            role: Some(SignalRole::Charging),
        });
        assert!(validate_body(&robot_side).is_err());
        let mut level = charging(ordered());
        level.signals.equipment_to_robot[2].behavior = "LEVEL_HOLD".to_owned();
        assert!(refusal(&level).contains("STATE_MIRROR"));
    }

    /// A path that starts the transfer awaits it before the run ends, or the run
    /// would report the payload arrived while the device still runs. Stages that
    /// only exchange signals after the transfer do not stand in for the awaiting
    /// one, and a protocol that never transfers is not asked.
    #[test]
    fn a_started_transfer_is_awaited_on_every_path() {
        use StageAction::{Dock, Transfer, TransferDone, Undock};
        const UNAWAITED: &str = "without a transfer_done";
        assert!(refusal(&body(vec![acting(Dock), acting(Transfer)])).contains(UNAWAITED));
        let signals_after = body(vec![
            acting(Dock),
            acting(Transfer),
            stage(&[], &["VALID"]),
            acting(Undock),
        ]);
        assert!(refusal(&signals_after).contains(UNAWAITED));
        assert!(validate_body(&body(vec![stage(&["L_REQ"], &["VALID"])])).is_ok());
        assert!(validate_body(&body(vec![acting(Dock), acting(Undock)])).is_ok());

        let mut transfer = seeded("Probe standard transfer IR");
        let awaited = transfer
            .stages
            .iter()
            .position(|st| st.action == Some(TransferDone))
            .unwrap();
        transfer.stages.truncate(awaited);
        assert!(refusal(&transfer).contains(UNAWAITED));

        let mut forked = forked();
        for b in &mut forked.branches {
            b.stages.extend([acting(Transfer), acting(TransferDone)]);
        }
        assert!(validate_body(&forked).is_ok());
        forked.branches[1].stages.pop();
        let refused = refusal(&forked);
        assert!(
            refused.contains("branches[1]") && refused.contains(UNAWAITED),
            "{refused}"
        );
    }

    /// A bidirectional run knows its way only once the equipment has picked a
    /// branch, so nothing moves at the equipment before that: no docking and no
    /// transfer in the shared stages.
    #[test]
    fn a_bidirectional_robot_acts_only_inside_a_branch() {
        use StageAction::{Dock, Transfer, TransferDone};
        let mut docks_first = forked();
        docks_first.stages.push(acting(Dock));
        assert!(refusal(&docks_first).contains("shared stage"));

        let mut transfers_first = forked();
        transfers_first.stages.push(acting(Transfer));
        assert!(refusal(&transfers_first).contains("shared stage"));

        // One-way protocols keep their actions in the only stages they have.
        let one_way = body(vec![acting(Dock), acting(Transfer), acting(TransferDone)]);
        assert!(validate_body(&one_way).is_ok());
    }

    /// The robot reads a branch's way from the equipment's material up to the
    /// transfer, so a branch that leaves it unnamed there has no way at all.
    #[test]
    fn each_branch_names_the_equipments_material_by_its_transfer() {
        let mut no_role = forked();
        no_role.signals.equipment_to_robot[2].role = None;
        assert!(refusal(&no_role).contains("material role"));

        let mut unnamed = forked();
        unnamed.branches[1].stages[0].expect.retain(|n| n != "MAT");
        assert!(refusal(&unnamed).starts_with("branches[1].stages: expect MAT"));

        // Named at the stage that starts the transfer is still before it moves.
        let mut at_transfer = unnamed.clone();
        at_transfer.branches[1].stages.push(Stage {
            expect: vec!["MAT".to_owned()],
            ..acting(StageAction::Transfer)
        });
        at_transfer.branches[1]
            .stages
            .push(acting(StageAction::TransferDone));
        assert!(validate_body(&at_transfer).is_ok());

        // Named only after the transfer says nothing about the way.
        let mut after_transfer = unnamed;
        after_transfer.branches[1]
            .stages
            .push(acting(StageAction::Transfer));
        after_transfer.branches[1].stages.push(Stage {
            expect: vec!["MAT".to_owned()],
            ..acting(StageAction::TransferDone)
        });
        assert!(refusal(&after_transfer).starts_with("branches[1].stages: expect MAT"));
    }

    /// Each stage of a run times out under its own alarm code, so a run never
    /// walks more stages than there are codes. A branch counts after the shared
    /// stages, and the standard bodies stay within the bound.
    #[test]
    fn a_run_walks_no_more_stages_than_it_has_timeout_alarms() {
        let filler = || stage(&[], &["VALID"]);
        assert!(validate_body(&body(vec![filler(); MAX_RUN_STAGES])).is_ok());
        let long = refusal(&body(vec![filler(); MAX_RUN_STAGES + 1]));
        let over = format!("a run walks {} stages", MAX_RUN_STAGES + 1);
        assert!(long.starts_with(&format!("stages: {over}")), "{long}");

        let mut forked = forked();
        forked.stages.extend(vec![filler(); MAX_RUN_STAGES - 2]);
        assert!(validate_body(&forked).is_ok());
        forked.branches[1].stages.push(filler());
        let branch = refusal(&forked);
        assert!(
            branch.starts_with(&format!("branches[1].stages: {over}")),
            "{branch}"
        );

        for name in TRANSFERS
            .iter()
            .chain(&["Probe standard signal-less transfer"])
        {
            assert!(validate_run_length(&seeded(name)).is_ok(), "{name}");
        }
    }

    /// The standard transfer, load and bidirectional templates; the radio ones
    /// carry the same bodies.
    const TRANSFERS: [&str; 3] = [
        "Probe standard transfer IR",
        "Probe standard load IR",
        "Probe standard bidirectional IR",
    ];

    /// The system protocol `name` as the migrations leave it.
    fn seeded(name: &str) -> ProtocolBody {
        const SEED: &str = probe_world::seeded::SOLUTION_MIGRATIONS;
        probe_world::protocol::seeded_body(SEED, name).unwrap()
    }

    fn refusal(body: &ProtocolBody) -> String {
        match validate_body(body) {
            Err(error @ (ApiError::Validation(_) | ApiError::Refused(_))) => error.to_string(),
            other => panic!("expected a validation refusal, got {other:?}"),
        }
    }

    /// The code and the values a rule the editor lets a person break answers with.
    fn coded(body: &ProtocolBody) -> (String, Vec<(String, String)>) {
        match validate_body(body) {
            Err(ApiError::Refused(refusal)) => (refusal.code, refusal.params.into_iter().collect()),
            other => panic!("expected a coded refusal, got {other:?}"),
        }
    }

    #[test]
    fn a_rule_the_editor_can_break_answers_with_its_code_and_stage() {
        let unnamed = body(vec![stage(&[], &[]), stage(&[], &[])]);
        let mut unnamed = unnamed;
        unnamed.stages[1].name = " ".to_owned();
        assert_eq!(
            coded(&unnamed),
            (
                codes::PROTOCOL_STAGE_NAME_EMPTY.to_owned(),
                vec![("stage".to_owned(), "1".to_owned())]
            )
        );

        let mut twice = body(vec![stage(&[], &[])]);
        let first = twice.signals.robot_to_equipment[0].clone();
        twice.signals.robot_to_equipment.push(first.clone());
        assert_eq!(
            coded(&twice),
            (
                codes::PROTOCOL_SIGNAL_BIT_TAKEN.to_owned(),
                vec![
                    ("bit".to_owned(), first.bit.to_string()),
                    ("signal".to_owned(), first.name)
                ]
            )
        );
    }

    #[test]
    fn stages_may_only_name_mapped_signals_of_their_direction() {
        assert!(validate_body(&body(vec![stage(&["L_REQ"], &["VALID", "TR_REQ"])])).is_ok());
        // `VALID` is a robot→equipment signal — not something the robot expects.
        assert!(validate_body(&body(vec![stage(&["VALID"], &[])])).is_err());
        assert!(validate_body(&body(vec![stage(&[], &["NOPE"])])).is_err());
        assert!(validate_body(&body(vec![stage(&[], &["VALID", "VALID"])])).is_err());
    }

    #[test]
    fn signal_map_rejects_bit_collisions_and_unknown_behaviours() {
        let mut collided = body(vec![]);
        collided.signals.robot_to_equipment[1].bit = 0;
        assert!(validate_body(&collided).is_err());

        let mut out_of_byte = body(vec![]);
        out_of_byte.signals.robot_to_equipment[1].bit = 8;
        assert!(validate_body(&out_of_byte).is_err());

        let mut odd_behaviour = body(vec![]);
        odd_behaviour.signals.equipment_to_robot[0].behavior = "PULSE".to_owned();
        assert!(validate_body(&odd_behaviour).is_err());

        let mut zero_timeout = body(vec![stage(&[], &[])]);
        zero_timeout.stages[0].timeout_s = 0;
        assert!(validate_body(&zero_timeout).is_err());
    }

    /// A branch whose first stage expects `when` and names the equipment's
    /// material: on when the equipment `holds` the payload, off otherwise.
    fn branch(key: &str, when: &[&str], holds: bool) -> Branch {
        let mut first = stage(when, &["VALID"]);
        if holds {
            first.expect.push("MAT".to_owned());
        } else {
            first.expect_off.push("MAT".to_owned());
        }
        Branch {
            key: key.to_owned(),
            name: key.to_owned(),
            when: when.iter().map(|s| (*s).to_owned()).collect(),
            stages: vec![first],
        }
    }

    /// The standard fork: loading onto empty equipment, or taking from full.
    fn forked() -> ProtocolBody {
        let mut b = with_roles();
        b.branches = vec![
            branch("load", &["L_REQ"], false),
            branch("transfer", &["U_REQ"], true),
        ];
        b
    }

    /// A branch is only worth having if a run can tell it was taken. Both ways
    /// of losing that are refused.
    #[test]
    fn a_branch_must_be_distinguishable_by_the_equipments_answer() {
        let forked = forked();
        assert!(validate_body(&forked).is_ok());

        // No condition — nothing sends a run down this branch.
        let mut unconditional = forked.clone();
        unconditional.branches[1].when.clear();
        assert!(validate_body(&unconditional).is_err());

        // The same condition twice — the answer no longer says which.
        let mut ambiguous = forked.clone();
        ambiguous.branches[1].when = vec!["L_REQ".to_owned()];
        ambiguous.branches[1].stages[0].expect = vec!["L_REQ".to_owned(), "MAT".to_owned()];
        assert!(validate_body(&ambiguous).is_err());

        // Order within `when` is not what makes two branches different.
        let mut reordered = forked.clone();
        reordered.branches[0].when = vec!["L_REQ".to_owned(), "U_REQ".to_owned()];
        reordered.branches[1].when = vec!["U_REQ".to_owned(), "L_REQ".to_owned()];
        reordered.branches[0].stages[0].expect = vec!["L_REQ".to_owned(), "U_REQ".to_owned()];
        reordered.branches[1].stages[0].expect =
            vec!["U_REQ".to_owned(), "L_REQ".to_owned(), "MAT".to_owned()];
        assert!(validate_body(&reordered).is_err());

        // A first stage that does not expect the branch's condition can never be
        // picked on a fast equipment's answer.
        let mut unpickable = forked.clone();
        unpickable.branches[0].stages[0].expect.clear();
        assert!(validate_body(&unpickable).is_err());

        let mut duplicate_key = forked.clone();
        duplicate_key.branches[1].key = "load".to_owned();
        assert!(validate_body(&duplicate_key).is_err());

        // Branch stages obey the same rules as any other stage.
        let mut robot_signal_expected = forked.clone();
        robot_signal_expected.branches[0].stages[0].expect = vec!["VALID".to_owned()];
        assert!(validate_body(&robot_signal_expected).is_err());

        let mut empty = forked;
        empty.branches[0].stages.clear();
        assert!(validate_body(&empty).is_err());
    }

    /// The standard templates are written by a migration, which no handler
    /// validates, so the bodies it writes are held to the same rules here.
    #[test]
    fn the_seeded_standard_bodies_pass_the_body_rules() {
        for name in TRANSFERS {
            let body = seeded(name);
            validate_body(&body).unwrap();
            assert!(
                body.stages
                    .iter()
                    .chain(body.branches.iter().flat_map(|b| &b.stages))
                    .any(|st| st.action == Some(StageAction::Dock))
            );
        }
    }

    fn upsert(direction: Option<&str>, protocol_body: ProtocolBody) -> UpsertProtocol {
        UpsertProtocol {
            name: "p".to_owned(),
            organization_id: Uuid::nil(),
            medium: "RF".to_owned(),
            template: "bidirectional".to_owned(),
            direction: direction.map(str::to_owned),
            active_low: false,
            body: protocol_body,
        }
    }

    /// `both` and `branches` say the same thing; one without the other leaves
    /// every list and stage grid reading the protocol as one-way.
    #[test]
    fn branches_and_the_both_direction_imply_each_other() {
        let forked = forked();
        assert!(validate(&upsert(Some("both"), forked.clone())).is_ok());

        assert!(validate(&upsert(Some("robot_to_equipment"), forked)).is_err());
        assert!(validate(&upsert(Some("both"), body(vec![stage(&[], &["VALID"])]))).is_err());
    }

    /// The standard protocol over no medium passes the body rules and maps no
    /// signals, and a body that maps any is refused over that medium.
    #[test]
    fn a_protocol_over_no_medium_maps_no_signals() {
        let seeded = seeded("Probe standard signal-less transfer");
        let none = |protocol_body: ProtocolBody| UpsertProtocol {
            medium: "NONE".to_owned(),
            template: "custom".to_owned(),
            ..upsert(None, protocol_body)
        };
        validate(&none(seeded.clone())).unwrap();
        let actions: Vec<_> = seeded.stages.iter().filter_map(|st| st.action).collect();
        assert_eq!(
            actions,
            [
                StageAction::Dock,
                StageAction::Transfer,
                StageAction::TransferDone,
                StageAction::Undock
            ]
        );

        let signalled = body(vec![stage(&[], &[])]);
        assert!(validate(&none(signalled.clone())).is_err());
        assert!(validate_medium_fits("RF", &signalled).is_ok());
        assert!(validate_medium_fits("RF", &seeded).is_ok());
    }

    /// Waiting for a person to finish the transfer is a signalled transfer's to choose. A
    /// body saved before there was the choice reads as the error, and is written back as
    /// it was.
    #[test]
    fn only_a_signalled_transfer_waits_for_a_person_to_finish_it() {
        let waits = |name| ProtocolBody {
            taken_over: TakenOver::Wait,
            ..seeded(name)
        };
        let transfer = waits("Probe standard transfer IR");
        validate(&upsert(None, transfer.clone())).unwrap();
        assert!(validate_medium_fits("RF", &transfer).is_ok());

        let signal_less = waits("Probe standard signal-less transfer");
        let refused = validate_medium_fits("NONE", &signal_less).unwrap_err();
        assert!(refused.to_string().contains("taken_over"), "{refused}");
        let door = ProtocolBody {
            taken_over: TakenOver::Wait,
            ..probe_world::seeded::standard_body("Probe standard door RF")
        };
        let refused = validate_body(&door).unwrap_err();
        assert!(refused.to_string().contains("taken_over"), "{refused}");

        let written = serde_json::to_value(&transfer).unwrap();
        assert_eq!(written["taken_over"], "wait");
        let old = seeded("Probe standard transfer IR");
        assert_eq!(old.taken_over, TakenOver::Error);
        assert!(
            serde_json::to_value(&old)
                .unwrap()
                .get("taken_over")
                .is_none()
        );
    }

    /// Finishing a transfer from midway is for a protocol that has one, signalled or not. A
    /// body saved before there was the choice reads as not, and is written back as it was.
    #[test]
    fn only_a_protocol_that_transfers_finishes_midway() {
        let midway = |body| ProtocolBody {
            finish_midway: true,
            ..body
        };
        for name in [
            "Probe standard transfer IR",
            "Probe standard signal-less transfer",
        ] {
            assert!(validate_body(&midway(seeded(name))).is_ok(), "{name}");
        }
        let door = midway(probe_world::seeded::standard_body("Probe standard door RF"));
        let refused = validate_body(&door).unwrap_err();
        assert!(refused.to_string().contains("finish_midway"), "{refused}");
        let old = serde_json::to_value(seeded("Probe standard transfer IR")).unwrap();
        assert!(old.get("finish_midway").is_none());
        let read: ProtocolBody = serde_json::from_value(old).unwrap();
        assert!(!read.finish_midway);
    }

    /// Following on from a transfer with the robot still docked is for a protocol that has
    /// one. A body saved before there was the choice reads as not, and is written back as
    /// it was.
    #[test]
    fn only_a_protocol_that_transfers_follows_on() {
        let follows = |name| ProtocolBody {
            follow_on: true,
            ..probe_world::seeded::standard_body(name)
        };
        let refused = validate_body(&follows("Probe standard door RF")).unwrap_err();
        assert!(refused.to_string().contains("follow_on"), "{refused}");
        let transfer = follows("Probe standard transfer IR");
        assert!(validate_body(&transfer).is_ok());
        assert_eq!(serde_json::to_value(&transfer).unwrap()["follow_on"], true);
        let old = serde_json::to_value(seeded("Probe standard transfer IR")).unwrap();
        assert!(old.get("follow_on").is_none());
        let read: ProtocolBody = serde_json::from_value(old).unwrap();
        assert!(!read.follow_on);
    }

    /// The standard door as the migration after the baseline writes it passes
    /// the rules: one pass and nothing else, which only a door's protocol
    /// carries.
    #[test]
    fn a_door_passes_once_and_only_a_door_passes() {
        let door = probe_world::seeded::standard_body("Probe standard door RF");
        let as_template = |template: &str, protocol_body: ProtocolBody| UpsertProtocol {
            template: template.to_owned(),
            ..upsert(None, protocol_body)
        };
        validate(&as_template("door", door.clone())).unwrap();
        let actions: Vec<_> = door.stages.iter().filter_map(|st| st.action).collect();
        assert_eq!(actions, [StageAction::Pass]);

        assert!(validate(&as_template("custom", door.clone())).is_err());
        let mut no_pass = door.clone();
        no_pass.stages[4].action = None;
        assert!(validate(&as_template("door", no_pass)).is_err());

        let refused =
            |protocol_body: ProtocolBody| match validate(&as_template("door", protocol_body)) {
                Err(error @ ApiError::Refused(_)) => error.to_string(),
                other => panic!("expected a coded refusal, got {other:?}"),
            };
        let mut docked = door.clone();
        docked.stages[1].action = Some(StageAction::Dock);
        assert!(refused(docked).contains("does nothing else"));
        let mut twice = door;
        twice.stages[6].action = Some(StageAction::Pass);
        assert!(refused(twice).contains("at most once"));
    }
}
