//! Mission aggregate root — structured operator intent over a [`TaskDag`].

use std::collections::BTreeMap;

use probe_fleet_interface::ScanReport;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::error::FleetDomainError;
use crate::ids::MissionId;
use crate::payload_moves::MovePlace;
use crate::task::{TaskDag, TaskState};

/// Lifecycle state of a [`Mission`].
///
/// ```text
/// Created -> Running -> Completed
///    |          |    -> Failed
///    +----------+-----> Cancelled
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MissionState {
    /// Accepted, tasks not yet executing.
    Created,
    /// Tasks are being allocated and executed.
    Running,
    /// Every task is completed (or cancelled).
    Completed,
    /// An unrecoverable task failure ended the mission.
    Failed,
    /// Cancelled, by its order's cancellation or by the fleet itself. See ADR-015 §10.
    Cancelled,
}

impl MissionState {
    /// Whether no further transition is possible from this state.
    #[must_use]
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }

    /// Whether `to` is a legal next state from `self`.
    #[must_use]
    pub fn can_transition_to(self, to: Self) -> bool {
        matches!(
            (self, to),
            (Self::Created, Self::Running | Self::Cancelled)
                | (
                    Self::Running,
                    Self::Completed | Self::Failed | Self::Cancelled
                )
        )
    }
}

/// The operator's original request — a name plus the raw mission JSON.
///
/// The mission never embeds robot ids, routes, or algorithms; those are
/// resolved by plugins from the task specs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MissionSpec {
    /// Human-facing mission name, in English; the console reads it when it has no words for
    /// `name_code`.
    pub name: String,
    /// The original mission JSON, preserved verbatim.
    pub source: Value,
    /// Stable code the console words the name from, in the viewer's language. `None` for a
    /// name with no words to translate (a transport is named by its payload and places) and
    /// for missions recorded before names carried one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_code: Option<String>,
    /// The values `name_code` is filled with.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub name_params: BTreeMap<String, String>,
}

impl MissionSpec {
    /// A spec with the given name and no source payload.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            source: Value::Null,
            name_code: None,
            name_params: BTreeMap::new(),
        }
    }

    /// Attach the code and values the console words the name from.
    #[must_use]
    pub fn with_name_code(mut self, code: &str, params: BTreeMap<String, String>) -> Self {
        self.name_code = Some(code.to_owned());
        self.name_params = params;
        self
    }

    /// Attach the original mission JSON.
    #[must_use]
    pub fn with_source(mut self, source: Value) -> Self {
        self.source = source;
        self
    }
}

/// Aggregate root binding a [`MissionSpec`] to its [`TaskDag`] and lifecycle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mission {
    id: MissionId,
    spec: MissionSpec,
    dag: TaskDag,
    state: MissionState,
    /// What robots read of the payloads its picks took on, the latest try of each
    /// task, in the order they were taken. See ADR-115.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    scans: Vec<TaskScan>,
    /// Which payload a person said is aboard, where reading it failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    confirmed: Option<PayloadConfirmation>,
    /// Where a person who settled the work said that its payload is, where it is known
    /// which payload that was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    settled: Option<PayloadSettlement>,
}

/// Where a person said that the payload of work they settled is. See ADR-115.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PayloadSettlement {
    /// The payload's identifier.
    #[serde(deserialize_with = "crate::persist::read_payload_id")]
    pub payload_id: String,
    /// The robot the work was held on.
    pub robot_id: Uuid,
    /// Where the payload is.
    pub place: MovePlace,
    /// Wall clock, Unix ms, the fleet took it.
    pub at_ms: u64,
}

/// Which payload a person said is aboard, where reading it failed. See ADR-115.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PayloadConfirmation {
    /// The pick that took the payload on without its identifier being read.
    pub task_id: Uuid,
    /// And its try.
    pub attempt: u32,
    /// The identifier the person entered.
    #[serde(deserialize_with = "crate::persist::read_payload_id")]
    pub payload_id: String,
    /// Who: the access token's subject. `None` where that is not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// Wall clock, Unix ms, the fleet took it.
    pub at_ms: u64,
}

/// One reading of a payload's identifier, as the fleet keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskScan {
    /// What the robot reported.
    #[serde(flatten, deserialize_with = "crate::persist::read_scan")]
    pub report: ScanReport,
    /// The robot that reported it.
    pub robot_id: Uuid,
    /// Wall clock, Unix ms, the fleet took it.
    pub at_ms: u64,
}

impl Mission {
    /// Create a `Created` mission with a fresh [`MissionId`].
    #[must_use]
    pub fn new(spec: MissionSpec, dag: TaskDag) -> Self {
        Self {
            id: MissionId::new(),
            spec,
            dag,
            state: MissionState::Created,
            scans: Vec::new(),
            confirmed: None,
            settled: None,
        }
    }

    /// What was read of the payloads its picks took on.
    #[must_use]
    pub fn scans(&self) -> &[TaskScan] {
        &self.scans
    }

    /// Whether a reading for `report`'s try of its task, or a later one, is kept.
    #[must_use]
    pub fn has_scan(&self, report: &ScanReport) -> bool {
        self.scans.iter().any(|kept| {
            kept.report.task_id == report.task_id && kept.report.attempt >= report.attempt
        })
    }

    /// Which payload a person said is aboard, if anyone did.
    #[must_use]
    pub const fn confirmed(&self) -> Option<&PayloadConfirmation> {
        self.confirmed.as_ref()
    }

    /// Keeps a person's word of which payload is aboard.
    pub(crate) fn keep_confirmation(&mut self, confirmation: PayloadConfirmation) {
        self.confirmed = Some(confirmation);
    }

    /// Where a person who settled the work said that its payload is.
    #[must_use]
    pub const fn settled(&self) -> Option<&PayloadSettlement> {
        self.settled.as_ref()
    }

    /// Keeps where a person who settled the work said that its payload is.
    pub(crate) fn keep_settlement(&mut self, settlement: PayloadSettlement) {
        self.settled = Some(settlement);
    }

    /// Keeps `scan` in place of what was read on an earlier try of its task.
    pub(crate) fn keep_scan(&mut self, scan: TaskScan) {
        self.scans
            .retain(|kept| kept.report.task_id != scan.report.task_id);
        self.scans.push(scan);
    }

    /// Override the generated id (e.g. when rehydrating from storage).
    #[must_use]
    pub fn with_id(mut self, id: MissionId) -> Self {
        self.id = id;
        self
    }

    /// This mission's id.
    #[must_use]
    pub fn id(&self) -> MissionId {
        self.id
    }

    /// The mission spec.
    #[must_use]
    pub fn spec(&self) -> &MissionSpec {
        &self.spec
    }

    /// The task graph.
    #[must_use]
    pub fn dag(&self) -> &TaskDag {
        &self.dag
    }

    /// Mutable access to the task graph (e.g. to drive task transitions).
    #[must_use]
    pub fn dag_mut(&mut self) -> &mut TaskDag {
        &mut self.dag
    }

    /// Names the mission by the request it serves now, which was changed.
    pub(crate) fn respecify(&mut self, spec: MissionSpec) {
        self.spec = spec;
    }

    /// Current lifecycle state.
    #[must_use]
    pub fn state(&self) -> MissionState {
        self.state
    }

    /// Whether every task has reached a non-pending terminal state
    /// (`Completed` or `Cancelled`) — the precondition for [`complete`].
    ///
    /// [`complete`]: Self::complete
    #[must_use]
    pub fn is_completable(&self) -> bool {
        self.dag
            .tasks()
            .iter()
            .all(|t| matches!(t.state(), TaskState::Completed | TaskState::Cancelled))
    }

    /// Begin execution.
    ///
    /// # Errors
    /// Returns [`FleetDomainError::InvalidMissionTransition`] unless the
    /// mission is `Created`.
    pub fn start(&mut self) -> Result<(), FleetDomainError> {
        self.transition(MissionState::Running)
    }

    /// Complete a `Running` mission once all tasks are completed or cancelled.
    ///
    /// # Errors
    /// - [`FleetDomainError::InvalidMissionTransition`] unless the mission is
    ///   `Running`.
    /// - [`FleetDomainError::MissionNotCompletable`] if any task is still
    ///   outstanding.
    pub fn complete(&mut self) -> Result<(), FleetDomainError> {
        if self.state != MissionState::Running {
            return Err(FleetDomainError::InvalidMissionTransition {
                from: self.state,
                to: MissionState::Completed,
            });
        }
        if !self.is_completable() {
            return Err(FleetDomainError::MissionNotCompletable);
        }
        self.state = MissionState::Completed;
        Ok(())
    }

    /// Fail a `Running` mission (unrecoverable task failure).
    ///
    /// # Errors
    /// Returns [`FleetDomainError::InvalidMissionTransition`] unless the
    /// mission is `Running`.
    pub fn fail(&mut self) -> Result<(), FleetDomainError> {
        self.transition(MissionState::Failed)
    }

    /// Cancel a `Created` or `Running` mission (operator request).
    ///
    /// # Errors
    /// Returns [`FleetDomainError::InvalidMissionTransition`] if the mission is
    /// already terminal.
    pub fn cancel(&mut self) -> Result<(), FleetDomainError> {
        self.transition(MissionState::Cancelled)
    }

    fn transition(&mut self, to: MissionState) -> Result<(), FleetDomainError> {
        if self.state.can_transition_to(to) {
            self.state = to;
            Ok(())
        } else {
            Err(FleetDomainError::InvalidMissionTransition {
                from: self.state,
                to,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task::Task;

    fn single_task_dag() -> TaskDag {
        TaskDag::new(vec![Task::new("navigate")]).unwrap()
    }

    #[test]
    fn mission_starts_and_completes() {
        let mut mission = Mission::new(MissionSpec::new("pick-and-place"), single_task_dag());
        assert_eq!(mission.state(), MissionState::Created);
        mission.start().unwrap();
        assert_eq!(mission.state(), MissionState::Running);

        // Drive the sole task to completion.
        let task_id = mission.dag().tasks()[0].id();
        let task = mission.dag_mut().task_mut(task_id).unwrap();
        task.assign().unwrap();
        task.dispatch().unwrap();
        task.start().unwrap();
        task.complete().unwrap();

        mission.complete().unwrap();
        assert_eq!(mission.state(), MissionState::Completed);
        assert!(mission.state().is_terminal());
    }

    #[test]
    fn complete_blocked_until_tasks_resolved() {
        let mut mission = Mission::new(MissionSpec::new("m"), single_task_dag());
        mission.start().unwrap();
        // Task still Pending.
        assert!(!mission.is_completable());
        assert_eq!(
            mission.complete().unwrap_err(),
            FleetDomainError::MissionNotCompletable
        );
    }

    #[test]
    fn cannot_complete_before_start() {
        let mut mission = Mission::new(MissionSpec::new("m"), single_task_dag());
        assert_eq!(
            mission.complete().unwrap_err(),
            FleetDomainError::InvalidMissionTransition {
                from: MissionState::Created,
                to: MissionState::Completed,
            }
        );
    }

    #[test]
    fn running_mission_can_fail() {
        let mut mission = Mission::new(MissionSpec::new("m"), single_task_dag());
        mission.start().unwrap();
        mission.fail().unwrap();
        assert_eq!(mission.state(), MissionState::Failed);
    }

    #[test]
    fn cancelled_tasks_count_as_completable() {
        let mut mission = Mission::new(MissionSpec::new("m"), single_task_dag());
        mission.start().unwrap();
        let task_id = mission.dag().tasks()[0].id();
        let task = mission.dag_mut().task_mut(task_id).unwrap();
        task.assign().unwrap();
        task.cancel().unwrap();
        assert!(mission.is_completable());
        mission.complete().unwrap();
        assert_eq!(mission.state(), MissionState::Completed);
    }

    #[test]
    fn mission_serde_roundtrip() {
        let mission = Mission::new(
            MissionSpec::new("m").with_source(serde_json::json!({"k": 1})),
            single_task_dag(),
        );
        let json = serde_json::to_string(&mission).unwrap();
        let parsed: Mission = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, mission);
    }
}
