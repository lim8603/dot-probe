//! `conduit` — Probe's native, full-fidelity robot interface adapter (ADR-052).
//!
//! Where VDA5050 is the compatibility floor (any standard AGV attaches), conduit is
//! the full-fidelity ceiling: its adapters declare [`capability::FULL_FIDELITY_STATE`]
//! and the wire round-trips the robot's executing task and mission — the execution
//! state a VDA5050 projection drops (ADR-051 §D2). That fidelity is what lets the
//! fleet recover in-flight work from the robot's report after a restart, with no
//! store (the fleet's `recovery_policy_for` keys on the capability).
//!
//! The `pb` contract rides MQTT + protobuf (ADR-052 §D6). [`MqttConduitAdapter`]
//! and [`MqttConduitRobot`] both dial a broker, so the connection direction is
//! robot→broker and a roaming robot on a shifting IP stays reachable. Dispatch,
//! interrupts, state, task endings and their replies ride per-robot topics under
//! `/tenants/{robot}/`, the prefix an embedded broker
//! ([`rumqttd`](https://docs.rs/rumqttd)) confines each robot's certificate to.
//! The adapter drives its event loop on a dedicated I/O thread, so the sync port
//! methods enqueue and wait on a channel instead of blocking a fleet tick on a
//! runtime. mTLS (ADR-041) rides a `rustls::ClientConfig` built by `probe-tls`.
//! A fleet that embeds the broker does not dial it: with the `embedded-broker`
//! feature, `ConduitHub` holds an in-process link that reaches every robot's
//! topics. See ADR-053.

use std::sync::{Mutex, mpsc};

use probe_fleet_interface::error::AdapterError;
use probe_fleet_interface::state::{
    AlarmCategory, AlarmGrade, AlarmRecovery, EmergencyStopRelease, ReleaseHeld, ReportedAlarm,
    RobotFaultState, RobotModeState, RobotRunState, RobotStateUpdated, RobotTaskEvent, SlotLoad,
    SpeedCapHeld,
};
use probe_fleet_interface::types::{
    AboardPayload, AdapterAck, Capabilities, Interrupt, LoadAboard, TaskBinding, TaskSpec,
    capability,
};
use probe_fleet_interface::{
    CountersCommand, CountersReceipt, DispatchReceipt, FleetInterfacePort, LinkMedium, LinkSample,
    RobotCounters, RobotSettingsReport,
};
use tokio::sync::watch;
use uuid::Uuid;

/// The prost-generated `conduit` protocol messages.
///
/// Exempt from the workspace's clippy lints because it is generated code.
#[allow(clippy::all, clippy::pedantic, clippy::nursery, missing_docs)]
pub mod pb {
    include!(concat!(env!("OUT_DIR"), "/conduit.rs"));
}

/// How often a conduit robot repeats its state while nothing changes.
///
/// The fleet tells a lost robot from an idle one by this beat alone, so its
/// offline threshold stays a few beats above it.
pub const STATE_HEARTBEAT: std::time::Duration = std::time::Duration::from_secs(1);

/// The largest MQTT packet a conduit link carries, bytes: what the fleet's broker
/// takes, and what its clients, the robot's and the fleet's own, send and take.
/// One number for all of them, so a message one side may send the other may
/// carry and take.
pub const MAX_PACKET_BYTES: usize = 1024 * 1024;

mod counters_cmd;
use counters_cmd::CountersReplies;
pub use counters_cmd::{
    CHAIN_REPLY_BYTES, CHAIN_ROWS_PER_REPLY, COUNTERS_REPLY_TIMEOUT, chain_fetch_limit,
    chain_reply, counters_answer_from_pb, counters_command_from_pb, counters_command_to_pb,
    failed_reply, refused_reply, unsupported_reply, written_reply, wrong_controller_reply,
};
mod dispatch_acks;
pub use dispatch_acks::DispatchAcks;
mod drive_report;
pub use drive_report::{drive_limits_from_pb, drive_limits_to_pb};
mod equipment;
pub use equipment::{
    door_failure_to_pb, doors_from_pb, doors_left_open_to_pb, doors_to_pb, equipment_from_pb,
    equipment_to_pb, handshake_to_pb, load_to_pb,
};
mod handover;
pub use handover::{
    CONTRACT_VERSION, announce_from_pb, announce_to_pb, init_from_pb, init_to_pb, layout_from_pb,
    layout_to_pb, mode_from_pb, mode_to_pb, report_from_pb, run_state_from_pb, run_state_to_pb,
    settings_from_pb, settings_to_pb, slot_to_pb, sync_from_pb, sync_to_pb,
};
mod one_reply;
mod pose_cmd;
pub use pose_cmd::PoseReplies;
mod port_work;
use port_work::{Outcome, PortWork};
mod release_cmd;
pub use release_cmd::ReleaseReplies;
mod reports;
pub use reports::{ReportStreams, RobotReports};
mod robot_settings;
pub use robot_settings::{
    model_settings_from_pb, model_settings_to_pb, settings_report_from_pb, settings_report_to_pb,
    settings_topic,
};
mod route;
pub use route::{
    failed_event, held_route_from_pb, held_route_report_from_pb, held_route_report_to_pb,
    held_route_to_pb, release_from_pb, release_to_pb, route_report_event, route_report_from_pb,
    route_report_to_pb,
};
mod scan;
pub use scan::{scan_from_pb, scan_report_to_pb, scan_to_pb};
mod self_check;
/// How the MQTT stand-in robot's simulated equipment behaves at a port.
pub use probe_handshake::Scenario as EquipmentScenario;
pub use self_check::{self_check_from_pb, self_check_to_pb};
mod system_reset;
pub use system_reset::system_reset_refusals_to_pb;

pub mod test_port;

#[cfg(feature = "embedded-broker")]
mod hub;
#[cfg(feature = "embedded-broker")]
pub use hub::{ConduitHub, HubConduitAdapter};

/// Takes the messages `eventloop` had read when its connection failed, in the order they
/// came. Call it on every failed poll, and handle them before polling again.
///
/// Messages read together with the connection's end stay queued in the event loop, which
/// hands them out only after it has connected again: a robot would first report itself
/// without the task an old fleet had just sent it, and a fleet starting over would give
/// that task to another robot. See ADR-051.
pub fn read_before_the_end(eventloop: &mut EventLoop) -> Vec<rumqttc::Publish> {
    std::mem::take(&mut eventloop.state.events)
        .into_iter()
        .filter_map(|event| match event {
            Event::Incoming(Packet::Publish(message)) => Some(message),
            _ => None,
        })
        .collect()
}

/// Build the wire [`pb::DispatchRequest`] from a [`TaskSpec`].
///
/// This carries the full mission fidelity a flat VDA5050 Order cannot (ADR-052
/// §4): the mission grouping, the DAG dependencies (fan-in/out that VDA5050's
/// linear sequence drops), the verbatim mission source, the upstream order's
/// external id (the order-wrapper identity VDA5050 collapses), and the work at an
/// equipment port with the protocol body the robot runs there (ADR-085). It is the
/// transport-neutral half of the contract, so the dialing adapter and the hub
/// both build it here.
#[must_use]
pub fn to_pb_dispatch(task: &TaskSpec) -> pb::DispatchRequest {
    pb::DispatchRequest {
        task_id: task.task_id.to_string(),
        task_type: task.task_type.clone(),
        mission_id: task.mission_id.map(|m| m.to_string()).unwrap_or_default(),
        mission_source: task
            .mission_source
            .as_ref()
            .map(ToString::to_string)
            .unwrap_or_default(),
        depends_on: task.depends_on.iter().map(Uuid::to_string).collect(),
        external_id: task.external_id.clone().unwrap_or_default(),
        equipment: task.equipment.as_ref().map(equipment_to_pb),
        target: task.target.as_ref().map(target_to_pb),
        attempt: task.attempt,
        route: task.route.clone(),
        layout: task.layout.as_ref().map(layout_to_pb),
        stay_docked: task.stay_docked,
        starts_on_link: task.starts_on_link,
        rejoin: task.rejoin,
        doors: equipment::doors_to_pb(&task.doors),
        released_until: task.released_until,
        released_beyond_mm: task.released_beyond_mm,
        load: load_aboard_to_pb(&task.load),
        scan: task.scan.as_ref().map(scan_to_pb),
    }
}

/// The wire form of what a task starts with aboard; `None` for
/// [`LoadAboard::Unknown`], which the field's absence says.
fn load_aboard_to_pb(load: &LoadAboard) -> Option<pb::LoadAboard> {
    let (state, payloads, unknown_slots): (_, &[AboardPayload], &[String]) = match load {
        LoadAboard::Unknown => return None,
        LoadAboard::Empty => (pb::LoadState::Empty, &[], &[]),
        LoadAboard::Laden(payloads) => (pb::LoadState::Laden, payloads, &[]),
        // A robot that does not read the unknown slots goes by the state, which must then
        // not say empty.
        LoadAboard::PartlyKnown(slots) => (
            if slots.payloads().is_empty() {
                pb::LoadState::Unknown
            } else {
                pb::LoadState::Laden
            },
            slots.payloads(),
            slots.unknown_slots(),
        ),
    };
    Some(pb::LoadAboard {
        state: state.into(),
        payloads: payloads
            .iter()
            .map(|p| pb::AboardPayload {
                payload: p.payload.clone().unwrap_or_default(),
                slot: p.slot.clone().unwrap_or_default(),
            })
            .collect(),
        unknown_slots: unknown_slots.to_vec(),
    })
}

/// A wire string whose empty value means not said.
pub(crate) fn said(text: &str) -> Option<String> {
    (!text.is_empty()).then(|| text.to_owned())
}

/// A robot's reading of what a dispatch says it starts with aboard. Absent, a
/// state this build does not know, payloads on a state other than laden and unknown
/// slots on an empty one all read as [`LoadAboard::Unknown`]: a damaged field must never
/// read as an empty robot. Laden with no payload says nothing of any slot, whichever it
/// names as unknown.
#[must_use]
pub fn load_aboard_from_pb(load: Option<&pb::LoadAboard>) -> LoadAboard {
    let Some(load) = load else {
        return LoadAboard::Unknown;
    };
    let aboard = !load.payloads.is_empty();
    let unknown = !load.unknown_slots.is_empty();
    match pb::LoadState::try_from(load.state) {
        Ok(pb::LoadState::Empty) if !aboard && !unknown => LoadAboard::Empty,
        Ok(pb::LoadState::Laden) if !aboard => LoadAboard::Laden(Vec::new()),
        Ok(pb::LoadState::Laden) => LoadAboard::of_slots(
            load.payloads
                .iter()
                .map(|p| AboardPayload::new(said(&p.payload), said(&p.slot)))
                .collect(),
            load.unknown_slots.clone(),
        ),
        Ok(pb::LoadState::Unknown) if !aboard && unknown => {
            LoadAboard::of_slots(Vec::new(), load.unknown_slots.clone())
        }
        _ => LoadAboard::Unknown,
    }
}

/// The wire form of a task's typed target.
fn target_to_pb(target: &TaskBinding) -> pb::TaskTarget {
    pb::TaskTarget {
        place: Some(match target {
            TaskBinding::Node { node_id } => pb::task_target::Place::NodeId(node_id.clone()),
            TaskBinding::Port { equipment_id, port } => {
                pb::task_target::Place::Port(pb::PortTarget {
                    port: port.clone(),
                    equipment_id: equipment_id.clone().unwrap_or_default(),
                })
            }
        }),
    }
}

/// A robot's reading of a dispatch's typed target. `None` when the target names
/// no place.
#[must_use]
pub fn target_from_pb(target: &pb::TaskTarget) -> Option<TaskBinding> {
    match target.place.as_ref()? {
        pb::task_target::Place::NodeId(node_id) => Some(TaskBinding::node(node_id.clone())),
        pb::task_target::Place::Port(port) => Some(TaskBinding::Port {
            equipment_id: (!port.equipment_id.is_empty()).then(|| port.equipment_id.clone()),
            port: port.port.clone(),
        }),
    }
}

/// Map a wire [`pb::RobotState`] to the port's [`RobotStateUpdated`], carrying
/// the full-fidelity execution state through: the executing task and mission the
/// fleet re-pins bindings from, and the completed-task frontier it reconstructs
/// mission progress from after a restart (ADR-051 D2).
///
/// Empty or unparsable id strings map to `None` / nothing — an idle robot reports
/// nothing to reconcile. The run state is the robot's own; a robot that does not
/// report one reads as `Navigating` with an executing task, otherwise `Idle`. A
/// robot that names no operating mode reads as `Unknown`, not as automatic.
#[must_use]
pub fn from_pb_state(msg: &pb::RobotState) -> RobotStateUpdated {
    // The robot alarm codes that are an emergency stop on the fault axis: the
    // wired E-Stop input and a software E-Stop request. Every other alarm that
    // stops a robot (a flat battery, a BMS trip, a path deviation) stops that
    // robot only; read as an emergency stop, it would stop the whole fleet. See
    // ADR-015.
    const EMERGENCY_STOP_CODES: [&str; 2] = ["INTERLOCK_ESTOP_INPUT", "ESTOP_REQUESTED"];
    // The robot alarm codes of a protective field breached: what VDA5050 reports
    // as `fieldViolation`, an observation and no fault.
    const PROTECTIVE_FIELD_CODES: [&str; 2] =
        ["SAFETY_FIELD_SW_PROTECTIVE", "SAFETY_FIELD_HW_PROTECTIVE"];
    let robot_id = Uuid::parse_str(&msg.robot_id).unwrap_or_default();
    let mut state = RobotStateUpdated::new(robot_id, msg.x, msg.y, msg.theta, RobotRunState::Idle);
    state.executing_task = Uuid::parse_str(&msg.executing_task).ok();
    state.executing_mission = Uuid::parse_str(&msg.executing_mission).ok();
    state.completed_tasks = msg
        .completed_tasks
        .iter()
        .filter_map(|s| Uuid::parse_str(s).ok())
        .collect();
    state.route_next = msg.route_next;
    state.release = msg.release.as_ref().map(release_from_pb);
    state.route_offset_mm = msg.route_offset_mm;
    state.awaits_route = msg.awaits_route.unwrap_or(false);
    state.held_route = msg.held_route.as_ref().map(held_route_report_from_pb);
    // An empty name is a robot that names no map.
    state.map_id = msg.map_id.clone().filter(|map| !map.is_empty());
    state.z = msg.z;
    state.speed_cap = msg.speed_cap.map(|held| SpeedCapHeld {
        revision: held.revision,
        speed_mmps: held.speed_mmps,
    });
    if let Some(v) = &msg.velocity {
        state.velocity = v.vx.hypot(v.vy);
    }
    state.velocity_unsaid = msg.velocity.is_none();
    state.alarms = msg.alarms.iter().map(alarm_from_pb).collect();
    // Derive the one-bit fault summary from the robot's own alarm report: an alarm
    // that stops the robot sets it, so a robot that reports an E-stop cannot read as
    // "Ready" downstream. An emergency stop is one asked for (released at the
    // vehicle, or remotely when the recovery is automatic), as VDA5050
    // `activeEmergencyStop`; any other Emergency or a Critical is a fault of that
    // robot. Below a stop the robot still runs, slowed or paused: it is not
    // faulted, and whether it takes work is each alarm's own word (see
    // ADR-079).
    if let Some(estop) = state.alarms.iter().find(|a| {
        a.grade == AlarmGrade::Emergency && EMERGENCY_STOP_CODES.contains(&a.code.as_str())
    }) {
        state.fault = RobotFaultState::EmergencyStop;
        state.estop_release = Some(match estop.recovery {
            AlarmRecovery::Auto => EmergencyStopRelease::Remote,
            _ => EmergencyStopRelease::Manual,
        });
    } else if state
        .alarms
        .iter()
        .any(|a| a.grade >= AlarmGrade::Emergency)
    {
        state.fault = RobotFaultState::Fault;
    }
    state.field_violation = state
        .alarms
        .iter()
        .any(|a| PROTECTIVE_FIELD_CODES.contains(&a.code.as_str()));
    if let Some(run) = run_state_from_pb(msg.run_state) {
        state.run_state = run;
    } else if state.executing_task.is_some() {
        state.run_state = RobotRunState::Navigating;
    }
    // A paused robot keeps its run state: it is still on the task.
    state.paused = msg.paused;
    state.load = equipment::load_from_pb(msg.load);
    state.slot_loads = msg
        .slot_loads
        .iter()
        .map(|s| SlotLoad::new(s.slot.clone(), equipment::load_from_pb(s.load)))
        .collect();
    state.doors_left_open = equipment::doors_left_open_from_pb(&msg.doors_left_open);
    state.last_scan = msg.last_scan.as_ref().and_then(scan::scan_report_from_pb);
    state.system_reset_refusals =
        system_reset::system_reset_refusals_from_pb(&msg.system_reset_refusals);
    state.ending_for_system_reset = msg.ending_for_system_reset;
    // A frame that names no mode is a robot that has not said it is in automatic:
    // it reads as Unknown, which keeps it out of work, not as the port
    // constructor's automatic.
    state.mode = mode_from_pb(msg.mode).unwrap_or(RobotModeState::Unknown);
    // Not the constructor's full battery: what the robot does not say is not
    // known, and a number that is none says nothing either.
    state.battery = msg
        .battery
        .filter(|soc| soc.is_finite())
        .map(|soc| soc.clamp(0.0, 1.0));
    // Not the constructor's asserted pose either: a frame that leaves its pose out
    // reads as the origin, a real place on the floor.
    state.localized = msg.localized.unwrap_or(false);
    state.self_check = msg.self_check.as_ref().map(self_check_from_pb);
    state.drive_limits = msg.drive_limits.as_ref().map(drive_limits_from_pb);
    state.field_stand_reach_m = msg.field_stand_reach_mm.map(|mm| f64::from(mm) / 1000.0);
    state.link = msg.link.as_ref().map(link_from_pb);
    state.handover = report_from_pb(msg);
    state
}

/// Map a wire [`pb::LinkReport`] to the port's [`LinkSample`]. An empty string
/// is a value the robot did not read.
fn link_from_pb(link: &pb::LinkReport) -> LinkSample {
    let text = |s: &str| (!s.is_empty()).then(|| s.to_owned());
    LinkSample {
        medium: match pb::LinkMedium::try_from(link.medium) {
            Ok(pb::LinkMedium::Wifi) => LinkMedium::Wifi,
            Ok(pb::LinkMedium::Cellular) => LinkMedium::Cellular,
            _ => LinkMedium::Unknown,
        },
        signal_dbm: link.signal_dbm,
        quality_db: link.quality_db,
        rsrq_db: link.rsrq_db,
        attach_id: text(&link.attach_id),
        band: text(&link.band),
        retries: link.retries,
        failures: link.failures,
        attach_changes: link.attach_changes,
    }
}

/// Build the wire [`pb::InterruptRequest`] for `interrupt`, tagged with a fresh
/// `request_id` the robot's reply is matched by.
///
/// Returns `None` for an interrupt the conduit contract has no kind for — a variant
/// the port gained before the wire did. The adapter refuses that one rather than
/// claim the robot took it.
#[must_use]
pub fn to_pb_interrupt(interrupt: &Interrupt) -> Option<pb::InterruptRequest> {
    let mut req = pb::InterruptRequest {
        request_id: Uuid::new_v4().to_string(),
        ..Default::default()
    };
    let kind = match interrupt {
        Interrupt::CancelTask { task_id } => {
            req.task_id = task_id.to_string();
            pb::InterruptKind::CancelTask
        }
        Interrupt::EmergencyStop => pb::InterruptKind::EmergencyStop,
        Interrupt::Pause => pb::InterruptKind::Pause,
        Interrupt::Resume => pb::InterruptKind::Resume,
        Interrupt::Release {
            task_id,
            attempt,
            revision,
            released_until,
            released_beyond_mm,
            route_hash,
        } => {
            req.task_id = task_id.to_string();
            req.attempt = *attempt;
            req.revision = *revision;
            req.released_until = *released_until;
            req.released_beyond_mm = *released_beyond_mm;
            req.route_hash.clone_from(route_hash);
            pb::InterruptKind::Release
        }
        Interrupt::SayRoute => pb::InterruptKind::SayRoute,
        Interrupt::SpeedCap {
            task_id,
            attempt,
            revision,
            speed_cap_mmps,
        } => {
            req.task_id = task_id.to_string();
            req.attempt = *attempt;
            req.revision = *revision;
            req.speed_cap_mmps = *speed_cap_mmps;
            pb::InterruptKind::SpeedCap
        }
        _ => return None,
    };
    req.kind = kind.into();
    Some(req)
}

/// The answer to an interrupt the conduit contract cannot carry.
fn not_in_contract(interrupt: &Interrupt) -> AdapterAck {
    AdapterAck::Rejected {
        reason: format!("conduit has no interrupt for {interrupt:?}"),
    }
}

/// Passes each of one robot's task failures on once, whether it came as its
/// event or in a state frame's `last_failure`: the frames repeat it until the
/// robot's next dispatch, and the event may come too, before or after them.
///
/// The fleet still reads a failure it has already settled as nothing new: a
/// gate starts empty with each adapter, so after a reconnect or a fleet restart
/// the failure a frame still carries is passed on once more.
#[derive(Debug, Default)]
pub(crate) struct FailureGate(Mutex<Option<(String, u32)>>);

impl FailureGate {
    /// The port's event for what the robot published on its event topic: a task
    /// failure goes through the gate, an answer about its route as it is.
    pub(crate) fn pass_event(
        &self,
        robot_id: Uuid,
        msg: &pb::RobotEvent,
    ) -> Option<RobotTaskEvent> {
        match msg.event.as_ref()? {
            pb::robot_event::Event::TaskFailed(failed) => self.pass(robot_id, failed),
            pb::robot_event::Event::RouteReport(report) => route_report_from_pb(robot_id, report),
        }
    }

    /// Notes that the robot runs `task_id`. One that does not number its tries and failed
    /// that task before is on another try of it, whose failure is a new one.
    pub(crate) fn note_running(&self, task_id: &str) {
        let mut last = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        last.take_if(|(task, attempt)| *attempt == 0 && task == task_id);
    }

    /// The port's event for `msg`, unless this failure was passed on already.
    pub(crate) fn pass(&self, robot_id: Uuid, msg: &pb::TaskFailed) -> Option<RobotTaskEvent> {
        let key = (msg.task_id.clone(), msg.attempt);
        let mut last = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if last.as_ref() == Some(&key) {
            return None;
        }
        let event = task_failed_from_pb(robot_id, msg)?;
        *last = Some(key);
        Some(event)
    }
}

/// Map a robot's [`pb::TaskFailed`] to the port's task event. A task id that does
/// not parse names nothing the fleet holds, so it maps to nothing.
fn task_failed_from_pb(robot_id: Uuid, msg: &pb::TaskFailed) -> Option<RobotTaskEvent> {
    Uuid::parse_str(&msg.task_id)
        .ok()
        .map(|task_id| RobotTaskEvent::TaskFailed {
            robot_id,
            task_id,
            error: msg.error.clone(),
            handshake: msg.handshake.as_ref().map(equipment::handshake_from_pb),
            door: msg
                .door
                .as_ref()
                .map(|failure| Box::new(equipment::door_failure_from_pb(failure))),
            attempt: msg.attempt,
        })
}

/// Map a robot's [`pb::RobotCounters`] to the port's row, for `robot_id`: the
/// robot the channel belongs to, whatever the message names. A message with no
/// row maps to nothing.
fn counters_from_pb(robot_id: Uuid, msg: &pb::RobotCounters) -> Option<RobotCounters> {
    let row = msg.head.as_ref()?;
    Some(counters_cmd::chain_row_from_pb(robot_id, row))
}

/// The software features a stand-in robot announces: the counters commands when
/// it keeps a chain.
fn counters_features(keeps_chain: bool) -> Vec<String> {
    if keeps_chain {
        vec![probe_fleet_interface::handover::features::COUNTERS_CHAIN_AFTER.to_owned()]
    } else {
        Vec::new()
    }
}

/// The receiver `slot` holds, handed out once: a port subscription is taken
/// exactly once, and `name` names it when a caller takes it again.
#[expect(
    clippy::expect_used,
    reason = "one-shot receiver handles behind a Mutex<Option<_>>: a poisoned lock means a thread panicked while taking or draining them, and the adapter has no consistent stream left to hand back. The trait's error type describes transport faults, not that."
)]
pub(crate) fn take_once<T>(slot: &Mutex<Option<T>>, name: &str) -> T {
    let taken = slot.lock().expect("poisoned").take();
    taken.unwrap_or_else(|| panic!("{name} called twice (exactly-once contract)"))
}

/// The port's acknowledgment for a robot's yes or no.
fn ack_of(accepted: bool, reason: String) -> AdapterAck {
    if accepted {
        AdapterAck::Accepted
    } else {
        AdapterAck::Rejected { reason }
    }
}

/// How long `interrupt` waits for the robot's reply before reporting it
/// undelivered. Shorter than a dispatch's: an emergency stop or a traffic hold is
/// worth more failing fast than succeeding late, and the robot's session waits on
/// it meanwhile.
const INTERRUPT_ACK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);

/// The alarm code a conduit robot latches on an emergency stop from the fleet.
const ESTOP_ALARM: &str = "ESTOP_REQUESTED";

/// The alarm a stand-in robot reports while stopped by the fleet: Emergency grade,
/// released at the vehicle or by a `RELEASE_STOP`.
fn estop_alarm() -> pb::Alarm {
    pb::Alarm {
        code: ESTOP_ALARM.to_owned(),
        grade: "Emergency".to_owned(),
        message: "emergency stop from the fleet".to_owned(),
        recovery: "Manual".to_owned(),
        blocks_work: None,
        category: pb::AlarmCategory::SafetySensor.into(),
        params: std::collections::HashMap::new(),
    }
}

/// Parse a conduit `Alarm` into the contract's [`ReportedAlarm`] (ADR-054).
///
/// Grade and recovery ride as strings on the wire (the schema is public, so it
/// stays language-neutral). Unknown values take the same conservative fallbacks the
/// fleet uses for its own wire alarms: an unrecognised grade is a `Warning`, an
/// unrecognised recovery is `Auto`.
fn alarm_from_pb(a: &pb::Alarm) -> ReportedAlarm {
    let grade = match a.grade.as_str() {
        "Caution" => AlarmGrade::Caution,
        "Danger" => AlarmGrade::Danger,
        "Emergency" => AlarmGrade::Emergency,
        "Critical" => AlarmGrade::Critical,
        _ => AlarmGrade::Warning,
    };
    let recovery = match a.recovery.as_str() {
        "Manual" => AlarmRecovery::Manual,
        "None" => AlarmRecovery::None,
        _ => AlarmRecovery::Auto,
    };
    let category = match a.category() {
        pb::AlarmCategory::Unspecified => None,
        pb::AlarmCategory::Power => Some(AlarmCategory::Power),
        pb::AlarmCategory::Drive => Some(AlarmCategory::Drive),
        pb::AlarmCategory::SafetySensor => Some(AlarmCategory::SafetySensor),
        pb::AlarmCategory::Communication => Some(AlarmCategory::Communication),
        pb::AlarmCategory::Localization => Some(AlarmCategory::Localization),
        pb::AlarmCategory::Payload => Some(AlarmCategory::Payload),
        pb::AlarmCategory::System => Some(AlarmCategory::System),
        pb::AlarmCategory::Other => Some(AlarmCategory::Other),
    };
    ReportedAlarm {
        code: a.code.clone(),
        grade,
        message: a.message.clone(),
        recovery,
        blocks_work: a.blocks_work,
        category,
        params: a
            .params
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
    }
}

/// The wall clock, Unix ms, UTC.
fn wall_clock_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

// ── MQTT transport (ADR-052 §D6) ─────────────────────────────────────────
//
// The fleet and the robot both dial a broker, so the fleet never needs the
// robot's address: a roaming robot on a shifting IP (5G / Wi-Fi, a DHCP Class-B
// subnet) stays reachable because it connects out and the fleet never dials in.
//
// Topics are per robot: the fleet publishes a dispatch to
// `/tenants/{robot}/conduit/cmd` and subscribes to `/tenants/{robot}/conduit/state`;
// the robot mirrors it. protobuf is the payload (prost-encoded `pb` messages).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError};

use prost::Message as _;
use rumqttc::{
    AsyncClient, Event, EventLoop, MqttOptions, Packet, QoS, SubscribeFilter, TlsConfiguration,
    Transport,
};

/// The broker tenant of a robot: its id without hyphens.
///
/// An embedded broker reads the tenant from the Organization of the robot's client
/// certificate and refuses any topic of that connection outside `/tenants/{tenant}/`,
/// so every conduit topic starts there. `probe_tls::issue::robot_tenant` writes the
/// same string into the certificate.
#[must_use]
pub fn tenant(robot_id: Uuid) -> String {
    robot_id.simple().to_string()
}

/// The topic the fleet dispatches to and the robot subscribes to.
#[must_use]
pub fn cmd_topic(robot_id: Uuid) -> String {
    format!("/tenants/{}/conduit/cmd", tenant(robot_id))
}

/// The topic the robot reports state on and the fleet subscribes to.
#[must_use]
pub fn state_topic(robot_id: Uuid) -> String {
    format!("/tenants/{}/conduit/state", tenant(robot_id))
}

/// The topic the robot acks a dispatch on and the fleet subscribes to: over
/// MQTT's pub/sub the accept/reject comes back here, correlated by `task_id`.
#[must_use]
pub fn ack_topic(robot_id: Uuid) -> String {
    format!("/tenants/{}/conduit/ack", tenant(robot_id))
}

/// The topic the fleet sends interrupts to and the robot subscribes to.
#[must_use]
pub fn interrupt_topic(robot_id: Uuid) -> String {
    format!("/tenants/{}/conduit/interrupt", tenant(robot_id))
}

/// The topic the robot answers an interrupt on, correlated by `request_id`.
#[must_use]
pub fn interrupt_ack_topic(robot_id: Uuid) -> String {
    format!("/tenants/{}/conduit/interrupt_ack", tenant(robot_id))
}

/// The topic the robot reports a task it ended without completing on.
#[must_use]
pub fn event_topic(robot_id: Uuid) -> String {
    format!("/tenants/{}/conduit/event", tenant(robot_id))
}

/// The topic the robot announces itself on, retained: the fleet may subscribe
/// after the robot connected.
#[must_use]
pub fn announce_topic(robot_id: Uuid) -> String {
    format!("/tenants/{}/conduit/announce", tenant(robot_id))
}

/// The topic the robot reports its lifetime counters on, retained: the newest row
/// of its report chain (ADR-091).
#[must_use]
pub fn counters_topic(robot_id: Uuid) -> String {
    format!("/tenants/{}/conduit/counters", tenant(robot_id))
}

/// The topic the fleet sends a robot commands on its lifetime counters to. Not
/// retained: a command is asked again rather than kept for a robot away.
#[must_use]
pub fn counters_cmd_topic(robot_id: Uuid) -> String {
    format!("/tenants/{}/conduit/counters_cmd", tenant(robot_id))
}

/// The topic the robot answers a counters command on, correlated by `request_id`.
#[must_use]
pub fn counters_reply_topic(robot_id: Uuid) -> String {
    format!("/tenants/{}/conduit/counters_reply", tenant(robot_id))
}

/// The topic the fleet hands a robot its handover on. Not retained: the fleet
/// answers every announcement with a whole handover, and a robot announces on
/// every connection, so a robot that was away gets the current one as it comes
/// back.
#[must_use]
pub fn init_topic(robot_id: Uuid) -> String {
    format!("/tenants/{}/conduit/init", tenant(robot_id))
}

/// The topic the fleet sends a robot one scope of what changes on. Not retained,
/// for the reason [`init_topic`] gives.
#[must_use]
pub fn sync_topic(robot_id: Uuid) -> String {
    format!("/tenants/{}/conduit/sync", tenant(robot_id))
}

/// Waits up to `timeout` for the reply `verdict` recognises, skipping replies to
/// earlier requests.
///
/// Over MQTT's pub/sub the robot's reply comes back on a topic of its own,
/// matched to the request by an id. A request that timed out
/// can still be answered later; its reply is skipped here.
fn await_reply<T>(
    rx: &mpsc::Receiver<T>,
    timeout: std::time::Duration,
    what: &str,
    verdict: impl Fn(T) -> Option<AdapterAck>,
) -> Result<AdapterAck, AdapterError> {
    let deadline = std::time::Instant::now() + timeout;
    let no_reply = || AdapterError::NotConnected(format!("{what}: no reply from the robot"));
    loop {
        let remaining = deadline
            .checked_duration_since(std::time::Instant::now())
            .ok_or_else(no_reply)?;
        match rx.recv_timeout(remaining) {
            Ok(reply) => {
                if let Some(ack) = verdict(reply) {
                    return Ok(ack);
                }
            }
            Err(_) => return Err(no_reply()),
        }
    }
}

/// How much longer a receipt waits than the bound its adapter puts on the
/// robot's answer, so the adapter's own verdict (an error, say) reaches it.
const RECEIPT_SLACK: std::time::Duration = std::time::Duration::from_secs(1);

/// Whether the fleet waits for the robot's answer to `interrupt` over MQTT. It
/// does not for a release or a speed cap: one goes out at every node a robot
/// passes or each time the cap moves, and the robot's state frame says what it
/// holds, so the fleet reads that and sends the latest again while the robot
/// holds an older one (ADR-103). Nor for a question about its route: the answer
/// is an event the fleet asks for again until it comes (ADR-113).
#[must_use]
pub fn awaits_ack(interrupt: &Interrupt) -> bool {
    !matches!(
        interrupt,
        Interrupt::Release { .. } | Interrupt::SpeedCap { .. } | Interrupt::SayRoute
    )
}

/// Drops the answers no one waits for any more: those to releases, and late ones
/// past a wait that gave up. Interrupts go out one at a time, so none of them is
/// still awaited here.
fn drop_unawaited_acks(rx: &mpsc::Receiver<pb::InterruptAck>) {
    while rx.try_recv().is_ok() {}
}

/// Waits for the robot's answer to the interrupt `request_id`.
fn await_interrupt_ack(
    rx: &mpsc::Receiver<pb::InterruptAck>,
    request_id: &str,
) -> Result<AdapterAck, AdapterError> {
    await_reply(rx, INTERRUPT_ACK_TIMEOUT, "interrupt", |ack| {
        (ack.request_id == request_id).then(|| ack_of(ack.accepted, ack.reason))
    })
}

/// A conduit robot adapter that dials the broker as the robot does — the fleet's
/// [`FleetInterfacePort`] when the broker runs outside its process. A fleet that
/// embeds the broker holds `ConduitHub` instead. See ADR-053.
///
/// `connect` establishes the session and its subscriptions before returning
/// (failing fast); a **dedicated I/O thread** with its own
/// current-thread runtime then drives the MQTT event loop, forwarding state reports
/// into the channel `subscribe_state` hands out and dispatch acks into `ack_rx`,
/// which `dispatch` blocks on.
///
/// The event loop lives on one thread of its own (not on a shared multi-thread
/// runtime), so a fleet fielding many robots pays one I/O thread per channel
/// rather than a runtime's worth each, and the sync port methods never block a
/// fleet tick on network I/O — they enqueue to that thread and wait on a channel.
pub struct MqttConduitAdapter {
    adapter_id: Uuid,
    robot_id: Uuid,
    capabilities: Capabilities,
    client: AsyncClient,
    state_rx: Mutex<Option<mpsc::Receiver<RobotStateUpdated>>>,
    event_rx: Mutex<Option<mpsc::Receiver<RobotTaskEvent>>>,
    /// Dispatch acks the I/O thread decodes off the ack topic, handed to the
    /// dispatch each answers.
    acks: DispatchAcks,
    /// Interrupt replies, which `interrupt` blocks on the same way.
    interrupt_ack_rx: Mutex<mpsc::Receiver<pb::InterruptAck>>,
    announce_rx: Mutex<Option<mpsc::Receiver<probe_fleet_interface::RobotAnnounce>>>,
    counters_rx: Mutex<Option<mpsc::Receiver<RobotCounters>>>,
    /// Counters replies the I/O thread decodes, handed to the command each answers.
    counters_replies: CountersReplies,
    pose_replies: PoseReplies,
    release_replies: ReleaseReplies,
    settings_rx: Mutex<Option<mpsc::Receiver<RobotSettingsReport>>>,
    /// Dropped when the adapter drops — the I/O thread selects on it and stops,
    /// so the event loop does not linger reconnecting after the adapter is gone.
    _shutdown: tokio::sync::oneshot::Sender<()>,
}

/// How long `dispatch` waits for the robot's ack over MQTT before giving up: a
/// pub/sub reply has no bound of its own.
pub const DISPATCH_ACK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// How long `connect` waits for the session to establish (`ConnAck` + `SubAck`)
/// on the I/O thread before giving up — the fail-fast bound the handshake needs.
const CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// The robot topics the fleet's dialing adapter listens on.
fn report_filters(robot_id: Uuid) -> [SubscribeFilter; 8] {
    [
        state_topic(robot_id),
        ack_topic(robot_id),
        interrupt_ack_topic(robot_id),
        event_topic(robot_id),
        announce_topic(robot_id),
        counters_topic(robot_id),
        counters_reply_topic(robot_id),
        settings_topic(robot_id),
    ]
    .map(|topic| SubscribeFilter::new(topic, QoS::AtLeastOnce))
}

impl std::fmt::Debug for MqttConduitAdapter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MqttConduitAdapter")
            .field("adapter_id", &self.adapter_id)
            .field("robot_id", &self.robot_id)
            .finish_non_exhaustive()
    }
}

impl MqttConduitAdapter {
    /// Connect to the broker at `broker_host:broker_port` in plaintext and
    /// subscribe to the robot's report topics. The adapter always declares [`capability::FULL_FIDELITY_STATE`] — that is what a
    /// conduit channel *is* — merging further robot abilities on top of
    /// `extra_caps`.
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError::NotConnected`] if the broker is unreachable, the
    /// runtime cannot start, or the initial subscription fails.
    pub fn connect(
        broker_host: String,
        broker_port: u16,
        robot_id: Uuid,
        extra_caps: Capabilities,
    ) -> Result<Self, AdapterError> {
        Self::connect_inner(broker_host, broker_port, robot_id, extra_caps, None)
    }

    /// Connect to the broker over mTLS with `tls` — the production transport
    /// posture (ADR-041): the fleet dials the broker out and both sides present
    /// certificates. Build `tls` from a [`probe_tls::ClientTlsMaterial`] with
    /// [`probe_tls::rustls_client_config`] (site CA to verify the broker, plus this
    /// fleet's client identity). Otherwise identical to [`connect`](Self::connect).
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError::NotConnected`] if the broker is unreachable, the
    /// TLS handshake fails (e.g. the broker rejects a missing/untrusted client
    /// certificate), or the initial subscription fails.
    pub fn connect_mtls(
        broker_host: String,
        broker_port: u16,
        robot_id: Uuid,
        extra_caps: Capabilities,
        tls: Arc<rustls::ClientConfig>,
    ) -> Result<Self, AdapterError> {
        Self::connect_inner(broker_host, broker_port, robot_id, extra_caps, Some(tls))
    }

    fn connect_inner(
        broker_host: String,
        broker_port: u16,
        robot_id: Uuid,
        extra_caps: Capabilities,
        tls: Option<Arc<rustls::ClientConfig>>,
    ) -> Result<Self, AdapterError> {
        let mut opts = MqttOptions::new(format!("fleet-{robot_id}"), broker_host, broker_port);
        opts.set_keep_alive(std::time::Duration::from_secs(5));
        opts.set_max_packet_size(MAX_PACKET_BYTES, MAX_PACKET_BYTES);
        if let Some(tls) = tls {
            opts.set_transport(Transport::tls_with_config(TlsConfiguration::Rustls(tls)));
        }
        let (client, mut eventloop) = AsyncClient::new(opts, 32);

        // Enqueue the subscriptions now; the I/O thread's event loop sends them
        // once connected and the same loop reports the SubAck back through `ready`.
        client
            .try_subscribe_many(report_filters(robot_id))
            .map_err(|e| AdapterError::NotConnected(format!("subscribe: {e}")))?;

        let (reports, streams) = RobotReports::open(robot_id);
        // `ready` carries the handshake outcome back to `connect`: `Ok` on the
        // first SubAck (connected + subscribed), `Err` if the event loop dies
        // before that (unreachable broker, TLS rejected). `_shutdown` stops the
        // thread when the adapter drops.
        let (ready_tx, ready_rx) = mpsc::channel();
        let (shutdown_tx, mut shutdown_rx) = tokio::sync::oneshot::channel();

        // The dedicated I/O thread: one current-thread runtime whose only job is
        // to drive this channel's event loop for the adapter's whole lifetime.
        std::thread::Builder::new()
            .name(format!("conduit-mqtt-{robot_id}"))
            .spawn(move || {
                let rt = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt,
                    Err(e) => {
                        let _ = ready_tx.send(Err(format!("runtime: {e}")));
                        return;
                    }
                };
                rt.block_on(async move {
                    let mut ready_sent = false;
                    loop {
                        let polled = tokio::select! {
                            biased;
                            // The adapter dropped its `_shutdown`; stop the loop so
                            // the event loop does not linger reconnecting.
                            _ = &mut shutdown_rx => break,
                            polled = eventloop.poll() => polled,
                        };
                        match polled {
                            Ok(Event::Incoming(Packet::SubAck(_))) => {
                                if !ready_sent {
                                    let _ = ready_tx.send(Ok(()));
                                    ready_sent = true;
                                }
                            }
                            Ok(Event::Incoming(Packet::Publish(p))) => {
                                if let Some((_, leaf)) = p.topic.rsplit_once("/conduit/") {
                                    reports.deliver(leaf, &p.payload);
                                }
                            }
                            Ok(_) => {}
                            Err(e) => {
                                // Report the failure to a still-waiting `connect`;
                                // once connected, a later error just ends the loop.
                                if !ready_sent {
                                    let _ = ready_tx.send(Err(format!("connect: {e}")));
                                }
                                break;
                            }
                        }
                    }
                });
            })
            .map_err(|e| AdapterError::NotConnected(format!("io thread: {e}")))?;

        // Fail fast: block until the session is
        // established and subscribed, so no state report or ack can be missed by a
        // dispatch that follows.
        match ready_rx.recv_timeout(CONNECT_TIMEOUT) {
            Ok(Ok(())) => {}
            Ok(Err(e)) => return Err(AdapterError::NotConnected(e)),
            Err(_) => {
                return Err(AdapterError::NotConnected(
                    "connect: timed out before the broker acknowledged the subscription"
                        .to_string(),
                ));
            }
        }

        let mut capabilities = extra_caps;
        capabilities.add(capability::FULL_FIDELITY_STATE);

        Ok(Self {
            adapter_id: Uuid::new_v4(),
            robot_id,
            capabilities,
            client,
            state_rx: Mutex::new(Some(streams.state)),
            event_rx: Mutex::new(Some(streams.event)),
            acks: streams.acks,
            interrupt_ack_rx: Mutex::new(streams.interrupt_ack),
            announce_rx: Mutex::new(Some(streams.announce)),
            counters_rx: Mutex::new(Some(streams.counters)),
            counters_replies: streams.counters_replies,
            pose_replies: streams.pose_replies,
            release_replies: streams.release_replies,
            settings_rx: Mutex::new(Some(streams.settings)),
            _shutdown: shutdown_tx,
        })
    }
}

#[expect(
    clippy::expect_used,
    reason = "one-shot receiver handles behind a Mutex<Option<_>>: a poisoned lock means a thread panicked while taking or draining them, and the adapter has no consistent stream left to hand back. The trait's error type describes transport faults, not that."
)]
impl FleetInterfacePort for MqttConduitAdapter {
    fn adapter_id(&self) -> Uuid {
        self.adapter_id
    }

    fn robot_id(&self) -> Uuid {
        self.robot_id
    }

    fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    fn dispatch(&mut self, task: &TaskSpec) -> Result<AdapterAck, AdapterError> {
        self.send_dispatch(task).wait()
    }

    /// Enqueues the publish to the I/O thread's event loop (no blocking on a
    /// runtime here) and returns; the robot's ack comes on the receipt.
    /// `QoS::AtLeastOnce` guarantees broker delivery both ways.
    fn send_dispatch(&mut self, task: &TaskSpec) -> DispatchReceipt {
        let answer = self.acks.expect(task.task_id);
        let payload = to_pb_dispatch(task).encode_to_vec();
        if let Err(e) =
            self.client
                .try_publish(cmd_topic(self.robot_id), QoS::AtLeastOnce, false, payload)
        {
            self.acks.forget(task.task_id);
            return DispatchReceipt::answered(Err(AdapterError::NotConnected(format!(
                "dispatch: {e}"
            ))));
        }
        DispatchReceipt::due(answer, std::time::Instant::now() + DISPATCH_ACK_TIMEOUT)
    }

    fn interrupt(&mut self, interrupt: &Interrupt) -> Result<AdapterAck, AdapterError> {
        let Some(req) = to_pb_interrupt(interrupt) else {
            return Ok(not_in_contract(interrupt));
        };
        let request_id = req.request_id.clone();
        let acks = self.interrupt_ack_rx.lock().expect("poisoned");
        drop_unawaited_acks(&acks);
        self.client
            .try_publish(
                interrupt_topic(self.robot_id),
                QoS::AtLeastOnce,
                false,
                req.encode_to_vec(),
            )
            .map_err(|e| AdapterError::NotConnected(format!("interrupt: {e}")))?;
        if !awaits_ack(interrupt) {
            return Ok(AdapterAck::Accepted);
        }
        await_interrupt_ack(&acks, &request_id)
    }

    fn send_counters(&mut self, command: &CountersCommand) -> CountersReceipt {
        let (client, robot_id) = (&self.client, self.robot_id);
        self.counters_replies.send(command, |payload| {
            client
                .try_publish(
                    counters_cmd_topic(robot_id),
                    QoS::AtLeastOnce,
                    false,
                    payload,
                )
                .map_err(|e| AdapterError::NotConnected(format!("counters: {e}")))
        })
    }

    fn takes_pose(&self) -> Option<bool> {
        None
    }

    fn send_pose(
        &mut self,
        given: &probe_fleet_interface::PoseGiven,
    ) -> Result<probe_fleet_interface::PoseReceipt, AdapterError> {
        let (client, robot_id) = (&self.client, self.robot_id);
        self.pose_replies.send(given, |request| {
            client
                .try_publish(
                    interrupt_topic(robot_id),
                    QoS::AtLeastOnce,
                    false,
                    request.encode_to_vec(),
                )
                .map_err(|e| AdapterError::NotConnected(format!("pose: {e}")))
        })
    }

    fn release_stop(&mut self) -> Result<probe_fleet_interface::ReleaseReceipt, AdapterError> {
        let (client, robot_id) = (&self.client, self.robot_id);
        self.release_replies.send(|request| {
            client
                .try_publish(
                    interrupt_topic(robot_id),
                    QoS::AtLeastOnce,
                    false,
                    request.encode_to_vec(),
                )
                .map_err(|e| AdapterError::NotConnected(format!("release: {e}")))
        })
    }

    fn subscribe_state(&self) -> mpsc::Receiver<RobotStateUpdated> {
        take_once(&self.state_rx, "subscribe_state")
    }

    fn subscribe_events(&self) -> mpsc::Receiver<RobotTaskEvent> {
        take_once(&self.event_rx, "subscribe_events")
    }

    fn subscribe_announce(&self) -> Option<mpsc::Receiver<probe_fleet_interface::RobotAnnounce>> {
        Some(take_once(&self.announce_rx, "subscribe_announce"))
    }

    fn subscribe_counters(&self) -> Option<mpsc::Receiver<RobotCounters>> {
        Some(take_once(&self.counters_rx, "subscribe_counters"))
    }

    fn subscribe_settings(&self) -> Option<mpsc::Receiver<RobotSettingsReport>> {
        Some(take_once(&self.settings_rx, "subscribe_settings"))
    }

    /// Accepted once the broker has it: the robot takes it by reporting the boot
    /// back in its state.
    fn init(
        &mut self,
        init: &probe_fleet_interface::InitRobot,
    ) -> Result<AdapterAck, AdapterError> {
        self.client
            .try_publish(
                init_topic(self.robot_id),
                QoS::AtLeastOnce,
                false,
                init_to_pb(init).encode_to_vec(),
            )
            .map_err(|e| AdapterError::NotConnected(format!("init: {e}")))?;
        Ok(AdapterAck::Accepted)
    }

    fn sync(
        &mut self,
        sync: &probe_fleet_interface::SyncRobot,
    ) -> Result<AdapterAck, AdapterError> {
        self.client
            .try_publish(
                sync_topic(self.robot_id),
                QoS::AtLeastOnce,
                false,
                sync_to_pb(sync).encode_to_vec(),
            )
            .map_err(|e| AdapterError::NotConnected(format!("sync: {e}")))?;
        Ok(AdapterAck::Accepted)
    }
}

/// The robot's live execution frontier (ADR-051 D2): the task and mission it is
/// on now and the tasks of that mission it already finished. A plain dispatch
/// advances it; on reconnect the robot re-announces it so a restarted fleet
/// reconciles the binding instead of re-dispatching. Empty = idle.
#[derive(Default, Clone)]
struct Frontier {
    executing_task: String,       // uuid or empty
    executing_mission: String,    // uuid or empty
    completed_tasks: Vec<String>, // uuids
}

impl Frontier {
    /// Advance the frontier as the robot takes `task` within `mission`: within the
    /// same mission the task it was on becomes a finished leg; a new mission resets
    /// the finished-leg list. This is how accepted dispatches build the frontier a
    /// reconnect re-announces.
    fn advance(&mut self, task: String, mission: String) {
        if self.executing_mission == mission {
            if !self.executing_task.is_empty() {
                let done = std::mem::take(&mut self.executing_task);
                self.completed_tasks.push(done);
            }
        } else {
            self.completed_tasks.clear();
        }
        self.executing_task = task;
        self.executing_mission = mission;
    }

    /// Whether `task` of `mission` is already on the frontier, running or done. A
    /// dispatch can arrive twice: MQTT delivers at least once, and the fleet offers
    /// a task again when its ack came too late. A copy is answered, not taken up —
    /// taking it up would list the running task as finished and start it over.
    fn holds(&self, task: &str, mission: &str) -> bool {
        !task.is_empty()
            && self.executing_mission == mission
            && (self.executing_task == task || self.completed_tasks.iter().any(|t| t == task))
    }
}

/// The route of a dispatch the stand-in took, as the fleet sent it: what it says
/// it holds in every state frame and, with the nodes, when the fleet asks. The
/// hash is the port's [`route_hash`](probe_fleet_interface::route_hash), so the
/// stand-in and the fleet name the same route alike. See ADR-113.
#[derive(Debug, Clone)]
struct TakenRoute {
    /// The task the route came with.
    task: String,
    route: pb::HeldRoute,
    /// The route's node ids in order.
    nodes: Vec<String>,
}

impl TakenRoute {
    fn of(req: &pb::DispatchRequest) -> Self {
        Self {
            task: req.task_id.clone(),
            route: pb::HeldRoute {
                attempt: req.attempt,
                hash: hash_of(req),
                layout: req.layout.clone(),
                starts_on_link: req.starts_on_link,
                rejoin: req.rejoin,
            },
            nodes: req.route.clone(),
        }
    }
}

/// The port's [`route_hash`](probe_fleet_interface::route_hash) of the route
/// `req` dispatches. A layout reference that names nothing counts as none, as
/// the fleet reads it.
fn hash_of(req: &pb::DispatchRequest) -> String {
    let layout = req.layout.as_ref().and_then(layout_from_pb);
    probe_fleet_interface::route_hash(layout.as_ref(), req.starts_on_link, req.rejoin, &req.route)
}

/// What the MQTT robot reports and re-announces on every reconnect: its execution
/// frontier, whether a Pause holds it, and its standing alarms; and the handshake
/// it is running at an equipment port, if any.
#[derive(Default)]
struct Live {
    frontier: Frontier,
    paused: bool,
    alarms: Vec<pb::Alarm>,
    /// The handshake of the executing task, while it runs.
    work: Option<PortWork>,
    /// The load sensor, once a handshake has given the robot one to read. A robot
    /// that never worked a port reports it unknown.
    load: Option<bool>,
    /// How long a task without a handshake takes, when the robot carries such
    /// tasks out at all ([`MqttConduitRobot::driving`]).
    drive_ms: Option<u64>,
    /// What is left of the executing task's drive, in ms.
    drive_left_ms: Option<u64>,
    /// The attempt of the dispatch the robot is on, given back when it ends it.
    attempt: u32,
    /// How far the executing task's route is released: the window it was
    /// dispatched with, grown by each release taken; `None` for a task
    /// dispatched whole. The stand-in drives no route, so it only holds the
    /// number and says it back, as a robot does, or the fleet would send the
    /// latest release again for as long as the task runs.
    release: Option<pb::ReleaseHeld>,
    /// The flow cap the fleet last set for the executing task.
    speed_cap: Option<pb::SpeedCapHeld>,
    /// The route of the last dispatch taken; the stand-in holds it only while it
    /// is on that dispatch's task ([`Self::held_route`]).
    route: Option<TakenRoute>,
    /// Whether the stand-in announces its boot, as a robot of the contract does.
    /// One that does not stands in for a robot of no contract: its frames name
    /// no boot and say nothing of the route it holds, so the fleet neither
    /// waits for its announcement nor asks it for a route.
    announces: bool,
    /// This boot.
    boot_id: String,
    /// The boot of the last handover the robot took.
    handover_boot: Option<String>,
    /// The layout switched on, when the robot is given one.
    layout: Option<pb::LayoutRef>,
    /// System resets refused and not reported yet; the next report takes them.
    system_reset_refusals: Vec<pb::SystemResetRefusal>,
    /// The report chain the robot answers counters commands from; `None` = it
    /// keeps no counters.
    counters_chain: Option<Vec<pb::CounterChainRow>>,
    /// What it makes of the settings its model sets; `None` = it takes none.
    settings_verdict: Option<SettingsVerdict>,
    /// The settings it holds and the hash they came under; empty before any.
    settings: (probe_fleet_interface::RobotSettings, String),
}

/// How a task the robot carries out ended. A completion rides the state report
/// alone; a failure is also an ending to publish.
enum Ended {
    Completed,
    Failed(pb::TaskFailed),
}

impl Live {
    /// Carries out one interrupt. Returns the task it ended, if any, or why the
    /// robot will not take it.
    fn interrupt(&mut self, req: &pb::InterruptRequest) -> Result<Option<pb::TaskFailed>, String> {
        match pb::InterruptKind::try_from(req.kind) {
            Ok(pb::InterruptKind::CancelTask) => {
                // A task the robot is not on is already gone: nothing to end.
                let on_it = !req.task_id.is_empty() && self.frontier.executing_task == req.task_id;
                Ok(on_it.then(|| self.abandon(probe_fleet_interface::CANCELLED)))
            }
            Ok(pb::InterruptKind::EmergencyStop) => {
                if !self.alarms.iter().any(|a| a.code == ESTOP_ALARM) {
                    self.alarms.push(estop_alarm());
                }
                let busy = !self.frontier.executing_task.is_empty();
                Ok(busy.then(|| self.abandon(probe_fleet_interface::EMERGENCY_STOP)))
            }
            Ok(pb::InterruptKind::Pause) => {
                self.paused = true;
                Ok(None)
            }
            Ok(pb::InterruptKind::Resume) => {
                self.paused = false;
                Ok(None)
            }
            Ok(pb::InterruptKind::Release) => self.take_release(req).map(|()| None),
            Ok(pb::InterruptKind::SpeedCap) => self.take_speed_cap(req).map(|()| None),
            // Taken here; the answer goes out on the event topic
            // ([`Self::route_report`]).
            Ok(pb::InterruptKind::SayRoute) => Ok(None),
            Ok(pb::InterruptKind::ReleaseStop) => {
                self.alarms.retain(|a| a.code != ESTOP_ALARM);
                self.paused = true;
                Ok(None)
            }
            Ok(pb::InterruptKind::SetPose) => Err("pose_not_supported".to_owned()),
            Ok(pb::InterruptKind::Unspecified) | Err(_) => Err("unknown interrupt kind".to_owned()),
        }
    }

    /// Whether `req` is for the task and try the robot is on.
    fn is_for_this_try(&self, req: &pb::InterruptRequest) -> bool {
        !req.task_id.is_empty()
            && self.frontier.executing_task == req.task_id
            && req.attempt == self.attempt
    }

    /// Whether the stand-in says what route it holds: one that announces its
    /// boot does, as a robot of the contract. Not while it is on a task it was
    /// seeded with and has taken no dispatch yet: it was given no route for that
    /// task to say, and a robot of the contract never runs a task with none, so
    /// it says nothing rather than that it holds none.
    fn says_route(&self) -> bool {
        self.announces && (self.route.is_some() || self.frontier.executing_task.is_empty())
    }

    /// The route the stand-in holds: that of the dispatch it took, while it is on
    /// that dispatch's task. A task over, or one it was seeded with and never
    /// sent, holds none.
    fn held_route(&self) -> Option<&TakenRoute> {
        self.route.as_ref().filter(|taken| {
            !self.frontier.executing_task.is_empty() && taken.task == self.frontier.executing_task
        })
    }

    /// Whether `req` dispatches the task under way with another route than the one
    /// held. Taken as a copy, it would leave the stand-in on the old route while
    /// the fleet reads the new one.
    fn route_differs(&self, req: &pb::DispatchRequest) -> bool {
        self.held_route()
            .is_some_and(|taken| taken.task == req.task_id && taken.route.hash != hash_of(req))
    }

    /// The answer to a question about the route held: the task, what the state
    /// frame says of the route, and its nodes; all empty when none is held.
    fn route_report(&self) -> pb::RouteReport {
        let taken = self.held_route();
        pb::RouteReport {
            task_id: taken.map(|t| t.task.clone()).unwrap_or_default(),
            route: taken.map(|t| t.route.clone()),
            nodes: taken.map(|t| t.nodes.clone()).unwrap_or_default(),
        }
    }

    /// Takes a release of more of the route; one that reaches no further than held,
    /// by node and then by distance, is taken and changes nothing, as a repeat is,
    /// whatever its revision. One that ends between nodes is refused: the stand-in
    /// announces no robot that stops there. So is one past the last node of the
    /// route held, as a robot refuses it. One that names another route than the
    /// one held is dropped without a word, as a robot drops it: its index counts
    /// in a route the stand-in does not drive, and the frame goes on saying the
    /// release held, so the fleet sends its own again. A route dispatched whole
    /// has nothing left to release.
    fn take_release(&mut self, req: &pb::InterruptRequest) -> Result<(), String> {
        if !self.is_for_this_try(req) {
            return Err("release: not for the task and try the robot is on".to_owned());
        }
        let Some(taken) = self
            .held_route()
            .filter(|taken| taken.route.hash == req.route_hash)
        else {
            return Ok(());
        };
        if usize::try_from(req.released_until).map_or(true, |until| until >= taken.nodes.len()) {
            return Err(format!(
                "release: released_until {} is past the route's last node",
                req.released_until
            ));
        }
        if req.released_beyond_mm > 0 {
            return Err("release: this robot stands on nodes, not between them".to_owned());
        }
        if let Some(held) = &mut self.release
            && req.released_until > held.until
        {
            *held = pb::ReleaseHeld {
                revision: req.revision,
                until: req.released_until,
                beyond_mm: 0,
            };
        }
        Ok(())
    }

    /// Takes a flow cap. The stand-in drives no route, so it only holds the cap
    /// and says it back; one numbered no higher than the cap held is dropped.
    fn take_speed_cap(&mut self, req: &pb::InterruptRequest) -> Result<(), String> {
        if !self.is_for_this_try(req) {
            return Err("speed cap: not for the task and try the robot is on".to_owned());
        }
        if self
            .speed_cap
            .is_none_or(|held| req.revision > held.revision)
        {
            self.speed_cap = Some(pb::SpeedCapHeld {
                revision: req.revision,
                speed_mmps: req.speed_cap_mmps,
            });
        }
        Ok(())
    }

    /// Leaves the task and its mission, back to idle, and names the task ended.
    fn abandon(&mut self, error: &str) -> pb::TaskFailed {
        self.work = None;
        self.drive_left_ms = None;
        self.release = None;
        self.speed_cap = None;
        pb::TaskFailed {
            task_id: std::mem::take(&mut self.frontier).executing_task,
            error: error.to_owned(),
            handshake: None,
            door: None,
            attempt: self.attempt,
        }
    }

    /// The `RobotState` report — idle when the frontier is empty, executing or
    /// recovering otherwise. Carries the mission frontier (`executing_mission` +
    /// finished tasks, ADR-051 D2 — the fidelity a flat VDA5050 State drops), the
    /// pose, the hold and any standing alarms (ADR-054), and takes the system
    /// resets refused since the last report.
    fn report(&mut self, robot_id: Uuid, (x, y, theta): (f64, f64, f64)) -> pb::RobotState {
        pb::RobotState {
            robot_id: robot_id.to_string(),
            x,
            y,
            theta,
            executing_task: self.frontier.executing_task.clone(),
            executing_mission: self.frontier.executing_mission.clone(),
            completed_tasks: self.frontier.completed_tasks.clone(),
            alarms: self.alarms.clone(),
            paused: self.paused,
            load: load_to_pb(self.load).into(),
            boot_id: if self.announces {
                self.boot_id.clone()
            } else {
                String::new()
            },
            handover_boot_id: self.handover_boot.clone().unwrap_or_default(),
            wall_clock_ms: Some(wall_clock_ms()),
            layout_active: self
                .layout
                .clone()
                .map(|l| pb::LayoutSlot { layout: Some(l) }),
            system_reset_refusals: std::mem::take(&mut self.system_reset_refusals),
            release: self.release,
            speed_cap: self.speed_cap,
            held_route: self.says_route().then(|| pb::HeldRouteReport {
                route: self.held_route().map(|taken| taken.route.clone()),
            }),
            // A frame that names no mode reads as Unknown, out of work, and one that
            // does not say it is localized as not.
            mode: pb::OperatingMode::Automatic.into(),
            localized: Some(true),
            robot_settings_hash: self.settings_verdict.map(|_| self.settings.1.clone()),
            ..Default::default()
        }
    }

    /// What the robot makes of the settings it holds; `None` from one that takes none.
    fn settings_report(&self) -> Option<RobotSettingsReport> {
        let verdict = self.settings_verdict?;
        let (settings, hash) = &self.settings;
        Some(RobotSettingsReport {
            boot_id: self.boot_id.clone(),
            hash: hash.clone(),
            ..verdict(&settings.model)
        })
    }

    /// The robot's announcement of this boot.
    fn announcement(&self, robot_id: Uuid) -> pb::RobotAnnounce {
        pb::RobotAnnounce {
            robot_id: robot_id.to_string(),
            boot_id: self.boot_id.clone(),
            software_version: env!("CARGO_PKG_VERSION").to_owned(),
            contract_version: CONTRACT_VERSION,
            model: "conduit-stand-in".to_owned(),
            capabilities: Vec::new(),
            announced_at_ms: wall_clock_ms(),
            drive: None,
            hardware: None,
            software_features: counters_features(self.counters_chain.is_some())
                .into_iter()
                .chain(
                    self.settings_verdict.map(|_| {
                        probe_fleet_interface::handover::features::SETTINGS_MODEL.to_owned()
                    }),
                )
                .collect(),
            // A stand-in writes no rows, so no command that writes is ever for it.
            counters_chain_id: String::new(),
            host_id: String::new(),
            slots: Vec::new(),
        }
    }

    /// Takes up an accepted task: its handshake when it carries one, else its
    /// drive when the robot carries tasks out, and the release it was dispatched
    /// with.
    fn take_up(&mut self, work: Option<PortWork>, released: Option<u32>) {
        self.drive_left_ms = if work.is_none() { self.drive_ms } else { None };
        self.work = work;
        self.release = released.map(|until| release_to_pb(&ReleaseHeld::dispatched(until)));
        self.speed_cap = None;
    }

    /// Runs a cycle of the executing task's handshake or drive. Returns `None`
    /// while there is none or it runs on; otherwise how the task ended. A pause
    /// holds the drive.
    fn cycle(&mut self) -> Option<Ended> {
        if let Some(left) = self.drive_left_ms {
            let left = if self.paused {
                left
            } else {
                left.saturating_sub(port_work::CYCLE_MS)
            };
            if left > 0 {
                self.drive_left_ms = Some(left);
                return None;
            }
            self.drive_left_ms = None;
            return Some(self.complete());
        }
        let work = self.work.as_mut()?;
        let outcome = work.cycle(self.paused);
        self.load = Some(work.loaded());
        match outcome {
            Outcome::Running => None,
            Outcome::Done => {
                self.work = None;
                Some(self.complete())
            }
            Outcome::Failed(handshake) => {
                let mut ended = self.abandon(probe_fleet_interface::HANDSHAKE);
                ended.handshake = Some(handshake);
                Some(Ended::Failed(ended))
            }
        }
    }

    /// Lists the executing task among the finished ones, the way the Fleet reads a
    /// completion; the mission stays, for its next task.
    fn complete(&mut self) -> Ended {
        let done = std::mem::take(&mut self.frontier.executing_task);
        self.frontier.completed_tasks.push(done);
        self.release = None;
        self.speed_cap = None;
        Ended::Completed
    }
}

/// A minimal conduit robot over MQTT, used by the tests and the `conduit-robot`
/// binary.
///
/// It connects to the broker, subscribes to its command and interrupt topics, and
/// on each dispatch acks it (accept or reject) on the ack topic; on accept it also
/// reports that task as its `executing_task` on the state topic. That is the
/// whole point being proven over MQTT: the accept/reject reply and the
/// full-fidelity execution state both survive the hop, so the fleet learns the
/// verdict and recovers the binding from the report.
///
/// It never moves. A Pause shows as `paused` in its report, a cancel or an
/// emergency stop as the task it drops (and, for the stop, a latched
/// `ESTOP_REQUESTED` alarm). Not a production robot — a loopback stand-in.
///
/// A task that carries a protocol at an equipment port is the exception: the robot
/// runs its own handshake executor for it against simulated equipment, a simulated
/// drive and transfer device, and reports the task completed when the handshake
/// ends well or failed, with the structured failure, when it does not. That is the
/// first path a handshake travels from the Fleet to a robot and back (ADR-085).
pub struct MqttConduitRobot {
    robot_id: Uuid,
    /// When set, the robot rejects every dispatch with this reason instead of
    /// accepting — the tracer hook that exercises the reject path over MQTT.
    reject_reason: Option<String>,
    /// When set, the robot refuses every interrupt with this reason.
    interrupt_refusal: Option<String>,
    /// Whether the robot announces its boot; one that does not is heard as any
    /// robot that speaks no conduit contract is ([`unannounced`](Self::unannounced)).
    announces: bool,
    /// How long the robot takes to answer a dispatch. It goes on taking
    /// interrupts meanwhile.
    ack_delay: std::time::Duration,
    /// Pose the robot reports as its initial idle state on connect, so the fleet
    /// sees it as a localized, available robot before any task arrives.
    start_pose: (f64, f64, f64),
    /// Active alarms this robot reports as standing (ADR-054). They ride the state
    /// topic — the initial idle report and every reconnect re-announce — so the
    /// fleet's `AlarmManager` raises them and they stand until the robot reports an
    /// empty set. Empty = no alarm.
    alarms: Vec<pb::Alarm>,
    /// The execution frontier the robot starts already holding (ADR-051 D2).
    /// Empty in the common case — a fresh robot is idle and builds its frontier from
    /// the dispatches it accepts. A restart drill seeds it so the robot presents as
    /// already in-flight the moment it connects, exercising the re-announce path
    /// deterministically ([`executing`](Self::executing)).
    start_frontier: Frontier,
    dispatch_seen: watch::Sender<Option<pb::DispatchRequest>>,
    dispatch_rx: watch::Receiver<Option<pb::DispatchRequest>>,
    /// How many interrupts this robot has received, taken or refused.
    interrupts_seen: watch::Sender<u32>,
    /// Shared with [`radio_shadow`](Self::radio_shadow).
    muted: Arc<AtomicBool>,
    /// How the simulated equipment at a port behaves.
    equipment: EquipmentScenario,
    /// How long a task without a handshake takes, when the robot carries such
    /// tasks out.
    drive: Option<std::time::Duration>,
    /// The layout switched on, when the robot is given one.
    layout: Option<pb::LayoutRef>,
    /// This boot: a new value for every robot built.
    boot_id: String,
    /// The boot of every handover the robot takes, in order.
    handovers_seen: watch::Sender<Vec<String>>,
    /// Every sync the robot received, in order, as it read them.
    syncs_seen: watch::Sender<Vec<probe_fleet_interface::SyncRobot>>,
    /// The report chain it answers counters commands from; `None` = it keeps no
    /// counters.
    counters_chain: Option<Vec<pb::CounterChainRow>>,
    /// System resets refused, for its first report to carry.
    system_reset_refusals: Vec<pb::SystemResetRefusal>,
    /// What it makes of the settings its model sets; `None` = it takes none.
    settings_verdict: Option<SettingsVerdict>,
    /// The settings it holds.
    settings_seen: watch::Sender<probe_fleet_interface::RobotSettings>,
}

/// What a stand-in makes of the settings its model sets: what of them it runs by, what
/// it refuses and what it waits with. The stand-in names the boot and the hash.
pub type SettingsVerdict = fn(&probe_fleet_interface::ModelSettings) -> RobotSettingsReport;

/// Why the stand-in refuses `task_type`: it takes the types a robot carries out
/// and no other, so a fleet that sends one more is found out.
fn unknown_task_type(task_type: &str) -> Option<String> {
    (!matches!(task_type, "navigate" | "pick" | "drop" | "charge"))
        .then(|| format!("task_type `{task_type}`: this robot does not carry it out"))
}

/// The topics a robot listens on for what the fleet sends it.
#[must_use]
pub fn command_filters(robot_id: Uuid) -> [SubscribeFilter; 5] {
    [
        cmd_topic(robot_id),
        interrupt_topic(robot_id),
        init_topic(robot_id),
        sync_topic(robot_id),
        counters_cmd_topic(robot_id),
    ]
    .map(|topic| SubscribeFilter::new(topic, QoS::AtLeastOnce))
}

/// A robot's MQTT options for one broker, over mTLS when `tls` is given.
#[must_use]
pub fn robot_mqtt_options(
    robot_id: Uuid,
    (host, port): &(String, u16),
    tls: Option<&Arc<rustls::ClientConfig>>,
) -> MqttOptions {
    let mut opts = MqttOptions::new(format!("robot-{robot_id}"), host.clone(), *port);
    opts.set_keep_alive(std::time::Duration::from_secs(5));
    opts.set_max_packet_size(MAX_PACKET_BYTES, MAX_PACKET_BYTES);
    if let Some(tls) = tls {
        opts.set_transport(Transport::tls_with_config(TlsConfiguration::Rustls(
            Arc::clone(tls),
        )));
    }
    opts
}

/// How long a robot keeps dialling its brokers before its first connection
/// counts as failed.
const FIRST_DIAL_PATIENCE: std::time::Duration = std::time::Duration::from_secs(10);

/// Subscribes `client` to `commands` and drives `eventloop` until the broker
/// acknowledges the subscription.
async fn subscribed(
    client: &AsyncClient,
    eventloop: &mut EventLoop,
    commands: &[SubscribeFilter],
) -> Result<(), AdapterError> {
    client
        .subscribe_many(commands.to_vec())
        .await
        .map_err(|e| AdapterError::NotConnected(format!("subscribe: {e}")))?;
    loop {
        let event = eventloop
            .poll()
            .await
            .map_err(|e| AdapterError::NotConnected(format!("connect: {e}")))?;
        if let Event::Incoming(Packet::SubAck(_)) = event {
            return Ok(());
        }
    }
}

impl MqttConduitRobot {
    /// A fresh idle robot that accepts dispatches.
    #[must_use]
    pub fn new(robot_id: Uuid) -> Self {
        let (dispatch_seen, dispatch_rx) = watch::channel(None);
        Self {
            robot_id,
            reject_reason: None,
            interrupt_refusal: None,
            announces: true,
            ack_delay: std::time::Duration::ZERO,
            start_pose: (0.0, 0.0, 0.0),
            alarms: Vec::new(),
            start_frontier: Frontier::default(),
            dispatch_seen,
            dispatch_rx,
            interrupts_seen: watch::channel(0).0,
            muted: Arc::new(AtomicBool::new(false)),
            equipment: EquipmentScenario::Normal,
            drive: None,
            layout: None,
            boot_id: Uuid::new_v4().to_string(),
            handovers_seen: watch::channel(Vec::new()).0,
            syncs_seen: watch::channel(Vec::new()).0,
            counters_chain: None,
            system_reset_refusals: Vec::new(),
            settings_verdict: None,
            settings_seen: watch::channel(probe_fleet_interface::RobotSettings::default()).0,
        }
    }

    /// The robot taking the settings the fleet hands it: it announces the feature, holds
    /// what a handover or a sync brings, says their hash back in its state and reports
    /// what `verdict` makes of them. Without it a stand-in names no hash, as a robot
    /// whose channel carries no settings.
    #[must_use]
    pub fn taking_settings(mut self, verdict: SettingsVerdict) -> Self {
        self.settings_verdict = Some(verdict);
        self
    }

    /// Watch the settings this robot holds. Take it before [`serve`](Self::serve).
    #[must_use]
    pub fn settings_receiver(&self) -> watch::Receiver<probe_fleet_interface::RobotSettings> {
        self.settings_seen.subscribe()
    }

    /// The robot with `layout` switched on: it refuses a dispatch planned on
    /// another and reports this one in its state.
    #[must_use]
    pub fn with_layout(mut self, layout: &probe_fleet_interface::LayoutRef) -> Self {
        self.layout = Some(layout_to_pb(layout));
        self
    }

    /// The robot keeping `chain` as its lifetime counters' report chain: it
    /// announces the counters features and answers their commands from it.
    #[must_use]
    pub fn with_counters_chain(mut self, chain: Vec<pb::CounterChainRow>) -> Self {
        self.counters_chain = Some(chain);
        self
    }

    /// This boot of the robot.
    #[must_use]
    pub fn boot_id(&self) -> &str {
        &self.boot_id
    }

    /// Watch the boots of the handovers this robot takes. Take it before
    /// [`serve`](Self::serve).
    #[must_use]
    pub fn handover_receiver(&self) -> watch::Receiver<Vec<String>> {
        self.handovers_seen.subscribe()
    }

    /// Watch the syncs this robot receives, as it read them off the wire. Take it
    /// before [`serve`](Self::serve).
    ///
    /// The stand-in applies no sync and does not judge whether one is current:
    /// that rule is `SyncOrder`'s, proven where it lives and kept by the robot.
    #[must_use]
    pub fn sync_receiver(&self) -> watch::Receiver<Vec<probe_fleet_interface::SyncRobot>> {
        self.syncs_seen.subscribe()
    }

    /// Carry out a task without a handshake by taking `each` over it, then report
    /// it completed: a drive that takes that long and arrives, held while a Pause
    /// stands. The pose it reports does not change.
    ///
    /// Without it such a task stands executing until the next task of its mission
    /// arrives, which the recovery drills rely on; with it a mission runs through
    /// to its picks and drops.
    #[must_use]
    pub const fn driving(mut self, each: std::time::Duration) -> Self {
        self.drive = Some(each);
        self
    }

    /// Make the simulated equipment at every port behave as `scenario` says: stall,
    /// raise its error, or stay out of reach. It keeps the protocol by default.
    #[must_use]
    pub fn with_equipment(mut self, scenario: EquipmentScenario) -> Self {
        self.equipment = scenario;
        self
    }

    /// A switch that puts the robot in a radio shadow: while it is on, the robot
    /// neither hears nor sends anything, heartbeat included, yet its broker
    /// connection stays open. That is the loss the fleet must judge from report
    /// age alone; turning it off brings the heartbeat back.
    #[must_use]
    pub fn radio_shadow(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.muted)
    }

    /// Seed the execution frontier this robot holds on connect (ADR-051 D2): the
    /// task and mission it is already executing and the tasks of that mission it
    /// already finished. The robot re-announces this frontier on every reconnect, so a
    /// fleet that restarts under a mid-flight robot recovers the binding from the
    /// report and reconciles it instead of re-dispatching. Accepted dispatches build
    /// the same frontier; this seeds it up front so a restart drill is deterministic.
    #[must_use]
    pub fn executing(mut self, task: Uuid, mission: Uuid, completed: Vec<Uuid>) -> Self {
        self.start_frontier = Frontier {
            executing_task: task.to_string(),
            executing_mission: mission.to_string(),
            completed_tasks: completed.into_iter().map(|u| u.to_string()).collect(),
        };
        self
    }

    /// Make this robot reject every dispatch with `reason` — exercises the
    /// accept/reject reply path the ack topic carries.
    #[must_use]
    pub fn rejecting(mut self, reason: impl Into<String>) -> Self {
        self.reject_reason = Some(reason.into());
        self
    }

    /// Make this robot refuse every interrupt with `reason`, changing nothing —
    /// exercises the refusal the interrupt reply carries.
    #[must_use]
    pub fn refusing_interrupts(mut self, reason: impl Into<String>) -> Self {
        self.interrupt_refusal = Some(reason.into());
        self
    }

    /// Make this robot announce nothing, as a robot of no conduit contract does:
    /// the fleet gets its state and no boot, so it does not drive it by releases
    /// and holds it back with a Pause where traffic must. Its state names no boot
    /// and says nothing of the route it holds, so the fleet neither waits for an
    /// announcement nor asks it for a route.
    #[must_use]
    pub fn unannounced(mut self) -> Self {
        self.announces = false;
        self
    }

    /// Make this robot answer each dispatch `delay` after it arrives, taking
    /// interrupts meanwhile: a robot slow to answer.
    #[must_use]
    pub fn answering_dispatches_after(mut self, delay: std::time::Duration) -> Self {
        self.ack_delay = delay;
        self
    }

    /// Set the pose this robot reports as its initial idle state. The fleet only
    /// schedules a robot it has heard from, so a conduit robot has to report where
    /// it is on connect (matching a world node keeps the first route plannable);
    /// otherwise it stays unheard and the scheduler never allocates it a task.
    #[must_use]
    pub fn at_pose(mut self, x: f64, y: f64, theta: f64) -> Self {
        self.start_pose = (x, y, theta);
        self
    }

    /// Report a standing active alarm set (ADR-054). The alarms ride the state
    /// topic — the initial idle report and every reconnect re-announce — so the
    /// fleet's `AlarmManager` raises them and they stand until this robot reports an
    /// empty set. Only an emergency stop adds to the set while serving.
    #[must_use]
    pub fn with_alarms(mut self, alarms: Vec<pb::Alarm>) -> Self {
        self.alarms = alarms;
        self
    }

    /// Report system resets the robot refused: the next state report carries
    /// them and the reports after it do not, as a robot reports each refusal once.
    #[must_use]
    pub fn with_system_reset_refusals(mut self, refusals: Vec<pb::SystemResetRefusal>) -> Self {
        self.system_reset_refusals = refusals;
        self
    }

    /// Watch the full dispatch this robot receives — `None` until the first
    /// dispatch. Take it before [`serve`](Self::serve). Carries the mission
    /// grouping, DAG dependencies, and verbatim source (ADR-052 §4).
    #[must_use]
    pub fn dispatch_receiver(&self) -> watch::Receiver<Option<pb::DispatchRequest>> {
        self.dispatch_rx.clone()
    }

    /// Watch how many interrupts this robot has received, taken or refused. Take
    /// it before [`serve`](Self::serve).
    #[must_use]
    pub fn interrupt_counter(&self) -> watch::Receiver<u32> {
        self.interrupts_seen.subscribe()
    }

    /// Connect to the broker in plaintext, subscribe to the command and interrupt
    /// topics (driven to `SubAck` before returning, so a dispatch or interrupt that
    /// follows cannot be missed), and spawn the react loop: each dispatch is
    /// recorded and acked (accept or reject), and on accept answered with a state
    /// report naming it as executing; each interrupt is carried out and answered.
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError::NotConnected`] if the broker does not acknowledge
    /// the subscription within ten seconds of dialling, as
    /// [`serve_any`](Self::serve_any) does.
    pub async fn serve(self, broker_host: String, broker_port: u16) -> Result<(), AdapterError> {
        self.serve_any(vec![(broker_host, broker_port)], None).await
    }

    /// Connect to the broker over mTLS with `tls`, presenting this robot's client
    /// identity — the production posture (ADR-041). Otherwise identical to
    /// [`serve`](Self::serve).
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError::NotConnected`] if the broker does not acknowledge
    /// the subscription within ten seconds of dialling, a refused TLS handshake
    /// among the causes, as [`serve_any`](Self::serve_any) does.
    pub async fn serve_mtls(
        self,
        broker_host: String,
        broker_port: u16,
        tls: Arc<rustls::ClientConfig>,
    ) -> Result<(), AdapterError> {
        self.serve_any(vec![(broker_host, broker_port)], Some(tls))
            .await
    }

    /// Like [`serve`](Self::serve), over mTLS when `tls` is given, to the first
    /// of `brokers` (a redundant fleet pair's two). Only the active
    /// fleet opens its broker, so when the connection drops, or the first dial
    /// does not take, the robot dials the next broker in turn until one takes it.
    ///
    /// A first dial that a broker takes but never acknowledges holds the whole
    /// patience and fails: a stand-in has no need to tell a half-up broker from a
    /// dead one, and a caller that retries starts again from the next broker.
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError::NotConnected`] if `brokers` is empty, or if no
    /// broker acknowledges the subscription within ten seconds of dialling. A
    /// broker that refuses the TLS handshake looks the same from here.
    pub async fn serve_any(
        self,
        brokers: Vec<(String, u16)>,
        tls: Option<Arc<rustls::ClientConfig>>,
    ) -> Result<(), AdapterError> {
        let robot_id = self.robot_id;
        let options =
            move |broker: &(String, u16)| robot_mqtt_options(robot_id, broker, tls.as_ref());
        if brokers.is_empty() {
            return Err(AdapterError::NotConnected("no broker address".to_owned()));
        }
        let commands = command_filters(robot_id);
        // A broker that is up can still drop a dial before the subscription
        // lands, so the first connection is dialled again, through the brokers in
        // turn, as every later one is.
        let deadline = tokio::time::Instant::now() + FIRST_DIAL_PATIENCE;
        let mut at = 0;
        let (client, mut eventloop) = loop {
            let (client, mut eventloop) = AsyncClient::new(options(&brokers[at]), 32);
            let failure = match tokio::time::timeout_at(
                deadline,
                subscribed(&client, &mut eventloop, &commands),
            )
            .await
            {
                Ok(Ok(())) => break (client, eventloop),
                Ok(Err(e)) => e,
                Err(_) => AdapterError::NotConnected(format!(
                    "{}:{} acknowledged no subscription within {FIRST_DIAL_PATIENCE:?}",
                    brokers[at].0, brokers[at].1
                )),
            };
            if tokio::time::Instant::now() >= deadline {
                return Err(failure);
            }
            at = (at + 1) % brokers.len();
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        };

        let reactor = Arc::new(self.reactor(client.clone()));
        // Report the initial state so the fleet registers this robot. An idle robot
        // reports itself localized and available; the scheduler only allocates to
        // robots it has heard from, so without this the robot would sit unheard and
        // never be given a task. A robot seeded mid-flight announces its frontier
        // instead, so a fleet that restarted under it recovers the binding from this
        // report (ADR-051 D2).
        reactor.introduce().await;

        let beating = Arc::clone(&reactor);
        tokio::spawn(async move {
            let first = tokio::time::Instant::now() + STATE_HEARTBEAT;
            let mut beat = tokio::time::interval_at(first, STATE_HEARTBEAT);
            loop {
                beat.tick().await;
                beating.beat();
            }
        });

        let working = Arc::clone(&reactor);
        tokio::spawn(async move {
            let mut cycle =
                tokio::time::interval(std::time::Duration::from_millis(port_work::CYCLE_MS));
            cycle.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                cycle.tick().await;
                working.cycle().await;
            }
        });

        tokio::spawn(async move {
            let mut next = (at + 1) % brokers.len();
            loop {
                match eventloop.poll().await {
                    Ok(Event::Incoming(Packet::ConnAck(_))) => {
                        // (Re)connected. A fresh broker (the fleet just restarted) has
                        // neither our command subscriptions nor our retained state, so
                        // re-subscribe and re-announce our current frontier. A robot
                        // mid-flight re-announces its true executing state (task +
                        // mission + finished legs), so the restarted fleet reconciles the
                        // binding from persistence and this report (ADR-051 D2) instead
                        // of re-dispatching; an idle robot re-announces idle and is
                        // taskable again ("robots stay on, restart the fleet, same
                        // result"). On the very first connect this repeats the
                        // subscriptions made above, harmlessly.
                        let _ = client.subscribe_many(commands.clone()).await;
                        reactor.introduce().await;
                    }
                    Ok(Event::Incoming(Packet::Publish(p))) => {
                        reactor.on_publish(&p.topic, &p.payload).await;
                    }
                    Ok(_) => {}
                    Err(_) => {
                        for p in read_before_the_end(&mut eventloop) {
                            reactor.on_publish(&p.topic, &p.payload).await;
                        }
                        // Broker gone — the fleet restarting or handing over to its
                        // pair. Do not exit: rumqttc reconnects on the next poll, to
                        // the next broker when there are two, and the ConnAck arm
                        // re-announces us. Pause briefly to avoid a busy spin while
                        // no broker answers.
                        if brokers.len() > 1 {
                            eventloop.mqtt_options = options(&brokers[next]);
                            next = (next + 1) % brokers.len();
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                    }
                }
            }
        });
        Ok(())
    }
}

impl MqttConduitRobot {
    /// What answers the fleet for this robot once it is on the broker as `client`.
    fn reactor(self, client: AsyncClient) -> Reactor {
        Reactor {
            client,
            robot_id: self.robot_id,
            pose: self.start_pose,
            // An empty frontier for a fresh robot, seeded by `executing(..)` for a
            // restart drill.
            live: std::sync::Mutex::new(Live {
                frontier: self.start_frontier,
                alarms: self.alarms,
                drive_ms: self
                    .drive
                    .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX)),
                boot_id: self.boot_id,
                announces: self.announces,
                layout: self.layout,
                counters_chain: self.counters_chain,
                system_reset_refusals: self.system_reset_refusals,
                settings_verdict: self.settings_verdict,
                ..Live::default()
            }),
            settings_seen: self.settings_seen,
            handovers_seen: self.handovers_seen,
            syncs_seen: self.syncs_seen,
            reject_reason: self.reject_reason,
            interrupt_refusal: self.interrupt_refusal,
            announces: self.announces,
            ack_delay: self.ack_delay,
            dispatch_seen: self.dispatch_seen,
            interrupts_seen: self.interrupts_seen,
            muted: self.muted,
            equipment: self.equipment,
        }
    }
}

/// The MQTT robot's side of the conversation once connected: what it answers to a
/// dispatch or an interrupt, and what it announces.
struct Reactor {
    client: AsyncClient,
    robot_id: Uuid,
    pose: (f64, f64, f64),
    live: std::sync::Mutex<Live>,
    reject_reason: Option<String>,
    interrupt_refusal: Option<String>,
    announces: bool,
    ack_delay: std::time::Duration,
    dispatch_seen: watch::Sender<Option<pb::DispatchRequest>>,
    interrupts_seen: watch::Sender<u32>,
    muted: Arc<AtomicBool>,
    equipment: EquipmentScenario,
    handovers_seen: watch::Sender<Vec<String>>,
    syncs_seen: watch::Sender<Vec<probe_fleet_interface::SyncRobot>>,
    settings_seen: watch::Sender<probe_fleet_interface::RobotSettings>,
}

impl Reactor {
    /// Hands a message from the fleet to the step for its topic; one on any
    /// other topic is left.
    async fn on_publish(&self, topic: &str, payload: &[u8]) {
        let robot = self.robot_id;
        if topic == cmd_topic(robot) {
            self.on_dispatch(payload).await;
        } else if topic == interrupt_topic(robot) {
            self.on_interrupt(payload).await;
        } else if topic == init_topic(robot) {
            self.on_init(payload).await;
        } else if topic == sync_topic(robot) {
            self.on_sync(payload).await;
        } else if topic == counters_cmd_topic(robot) {
            self.on_counters(payload).await;
        }
    }

    async fn on_counters(&self, payload: &[u8]) {
        let Ok(msg) = pb::CountersCommand::decode(payload) else {
            return;
        };
        let reply = counters_cmd::answer_from_rows(&msg, self.live().counters_chain.as_deref());
        self.publish(
            counters_reply_topic(self.robot_id),
            false,
            reply.encode_to_vec(),
        )
        .await;
    }

    fn live(&self) -> std::sync::MutexGuard<'_, Live> {
        self.live.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn in_shadow(&self) -> bool {
        self.muted.load(Ordering::Relaxed)
    }

    async fn publish(&self, topic: String, retain: bool, payload: Vec<u8>) {
        if self.in_shadow() {
            return;
        }
        let _ = self
            .client
            .publish(topic, QoS::AtLeastOnce, retain, payload)
            .await;
    }

    /// Publishes the robot's current state, retained: the robot may connect before
    /// the fleet's adapter subscribes (either can start first), and state is
    /// last-known — a new subscriber must get the latest report, not miss it.
    async fn announce(&self) {
        let report = self.live().report(self.robot_id, self.pose);
        self.publish(state_topic(self.robot_id), true, report.encode_to_vec())
            .await;
    }

    /// Announces this boot, retained, then the current state: what a robot does
    /// on every connection.
    async fn introduce(&self) {
        if self.announces {
            let announcement = self.live().announcement(self.robot_id);
            self.publish(
                announce_topic(self.robot_id),
                true,
                announcement.encode_to_vec(),
            )
            .await;
        }
        self.say_settings().await;
        self.announce().await;
    }

    /// Reports, retained, what the robot makes of the settings it holds; one that takes
    /// none says nothing.
    async fn say_settings(&self) {
        let Some(report) = self.live().settings_report() else {
            return;
        };
        self.publish(
            settings_topic(self.robot_id),
            true,
            settings_report_to_pb(self.robot_id, &report).encode_to_vec(),
        )
        .await;
    }

    /// Takes the settings a handover or a sync brings, on a robot that takes any.
    async fn hold_settings(&self, settings: probe_fleet_interface::RobotSettings, hash: String) {
        {
            let mut live = self.live();
            if live.settings_verdict.is_none() {
                return;
            }
            live.settings = (settings.clone(), hash);
        }
        self.settings_seen.send_replace(settings);
        self.say_settings().await;
    }

    /// Takes a handover for this boot and reports the boot back; one for another
    /// boot is an old one and is left.
    async fn on_init(&self, payload: &[u8]) {
        if self.in_shadow() {
            return;
        }
        let Some(init) = pb::InitRobot::decode(payload)
            .ok()
            .and_then(|msg| init_from_pb(&msg).ok())
        else {
            return;
        };
        {
            let mut live = self.live();
            if init.boot_id != live.boot_id {
                return;
            }
            // The stand-in switches no layout on, current or not.
            live.handover_boot = Some(init.boot_id.clone());
        }
        self.handovers_seen
            .send_modify(|seen| seen.push(init.boot_id));
        if let Some(settings) = init.robot_settings {
            self.hold_settings(settings, init.robot_settings_hash).await;
        }
        self.announce().await;
    }

    /// Records a sync as read. Of what it brings the stand-in takes the settings alone,
    /// and only when it was built to: it switches no layout on, so it keeps no
    /// generation to tell a late sync by.
    async fn on_sync(&self, payload: &[u8]) {
        if self.in_shadow() {
            return;
        }
        let Some(sync) = pb::SyncRobot::decode(payload)
            .ok()
            .and_then(|msg| sync_from_pb(&msg).ok())
        else {
            return;
        };
        self.syncs_seen.send_modify(|seen| seen.push(sync.clone()));
        if let probe_fleet_interface::SyncScope::RobotSettings { settings } = sync.scope {
            self.hold_settings(settings, sync.hash).await;
            self.announce().await;
        }
    }

    /// Repeats the current state, retained like every report. It does not wait
    /// on a full request queue: a beat that cannot go out now is the next one's
    /// job, and waiting would only pile up stale copies behind a dead link.
    fn beat(&self) {
        if self.in_shadow() {
            return;
        }
        let report = self.live().report(self.robot_id, self.pose);
        let _ = self.client.try_publish(
            state_topic(self.robot_id),
            QoS::AtLeastOnce,
            true,
            report.encode_to_vec(),
        );
    }

    /// Records a dispatch, answers it, and on accept takes the task up.
    async fn on_dispatch(&self, payload: &[u8]) {
        if self.in_shadow() {
            return;
        }
        let Ok(req) = pb::DispatchRequest::decode(payload) else {
            return;
        };
        // Record the full dispatch (ADR-052 §4) — the mission grouping, DAG
        // dependencies, and verbatim source a flat VDA5050 dispatch could not have
        // carried.
        let task_id = req.task_id.clone();
        let mission_id = req.mission_id.clone();
        let differs = self.live().route_differs(&req);
        let repeat = !differs && self.live().frontier.holds(&task_id, &mission_id);
        let taken = TakenRoute::of(&req);
        let mut refusal = if differs {
            Some(probe_fleet_interface::ROUTE_DIFFERS.to_owned())
        } else if repeat {
            None
        } else {
            self.reject_reason
                .clone()
                .or_else(|| unknown_task_type(&req.task_type))
                .or_else(|| equipment::unreadable_equipment(&req))
                // The stand-in never moves, so a rejoin is out of its reach as it is
                // for a robot too far off the node; the fleet leaves it under the
                // alarm instead of waiting on a drive that never comes.
                .or_else(|| {
                    req.rejoin
                        .then(|| probe_fleet_interface::REJOIN_OUT_OF_REACH.to_owned())
                })
                .or_else(|| {
                    (req.released_beyond_mm > 0).then(|| {
                        "released_beyond_mm: this robot stands on nodes, not between them"
                            .to_owned()
                    })
                })
                .or_else(|| {
                    let live = self.live();
                    live.layout
                        .as_ref()
                        .zip(req.layout.as_ref())
                        .filter(|(on, planned)| on.hash != planned.hash)
                        .map(|_| probe_fleet_interface::LAYOUT_MISMATCH.to_owned())
                })
        };
        let attempt = req.attempt;
        let released = req.released_until;
        // A protocol the executor cannot run is refused here, at the contact node,
        // before anything has moved.
        let mut work = None;
        if refusal.is_none()
            && !repeat
            && let Some(step) = req
                .equipment
                .as_ref()
                .and_then(|s| equipment_from_pb(s).ok())
        {
            match PortWork::start(&step, self.equipment) {
                Ok(started) => work = started,
                Err(reason) => refusal = Some(reason),
            }
        }
        let _ = self.dispatch_seen.send(Some(req));

        // Not retained: an ack is a one-time reply to one dispatch, not state.
        let ack = pb::DispatchAck {
            accepted: refusal.is_none(),
            reason: refusal.clone().unwrap_or_default(),
            task_id: task_id.clone(),
        };
        if self.ack_delay.is_zero() {
            self.publish(ack_topic(self.robot_id), false, ack.encode_to_vec())
                .await;
        } else {
            // Sent apart, so the robot goes on taking interrupts while it is slow
            // to answer.
            let (client, topic, delay) = (
                self.client.clone(),
                ack_topic(self.robot_id),
                self.ack_delay,
            );
            tokio::spawn(async move {
                tokio::time::sleep(delay).await;
                let _ = client
                    .publish(topic, QoS::AtLeastOnce, false, ack.encode_to_vec())
                    .await;
            });
        }

        // On accept, the robot takes the task: within the same mission the task it
        // was on becomes a finished leg, a new mission resets the frontier, so a
        // reconnect after a fleet restart re-announces exactly where it is. A
        // rejected task is never taken up, and neither is a copy of one it holds.
        if refusal.is_none() && !repeat {
            {
                let mut live = self.live();
                live.frontier.advance(task_id, mission_id);
                live.attempt = attempt;
                live.take_up(work, released);
                live.route = Some(taken);
            }
            self.announce().await;
        }
    }

    /// Runs a cycle of the handshake in progress, and reports the task's end when
    /// it comes: completed on the state topic, failed as an ending on the event
    /// topic as well.
    async fn cycle(&self) {
        let Some(ended) = self.live().cycle() else {
            return;
        };
        self.announce().await;
        if let Ended::Failed(ended) = ended {
            // Not retained: an ending is an event, not state.
            self.publish(
                event_topic(self.robot_id),
                false,
                failed_event(ended).encode_to_vec(),
            )
            .await;
        }
    }

    /// Carries out an interrupt and answers it.
    ///
    /// State, then the ending, then the reply: the fleet holds the outcome by the
    /// time it learns the interrupt was taken.
    async fn on_interrupt(&self, payload: &[u8]) {
        if self.in_shadow() {
            return;
        }
        let Ok(req) = pb::InterruptRequest::decode(payload) else {
            return;
        };
        self.interrupts_seen.send_modify(|n| *n += 1);
        let outcome = if let Some(reason) = &self.interrupt_refusal {
            Err(reason.clone())
        } else {
            self.live().interrupt(&req)
        };
        let asked = pb::InterruptKind::try_from(req.kind) == Ok(pb::InterruptKind::SayRoute);
        let (accepted, reason) = match outcome {
            Ok(ended) => {
                self.announce().await;
                let report = Some(self.live())
                    .filter(|live| asked && live.says_route())
                    .map(|live| live.route_report());
                if let Some(report) = report {
                    // Not retained: an answer is an event, not state.
                    self.publish(
                        event_topic(self.robot_id),
                        false,
                        route_report_event(report).encode_to_vec(),
                    )
                    .await;
                }
                if let Some(ended) = ended {
                    // Not retained: an ending is an event, not state.
                    self.publish(
                        event_topic(self.robot_id),
                        false,
                        failed_event(ended).encode_to_vec(),
                    )
                    .await;
                }
                (true, String::new())
            }
            Err(reason) => (false, reason),
        };
        let ack = pb::InterruptAck {
            request_id: req.request_id,
            accepted,
            reason,
            pose_off_mm: None,
            pose_off_mrad: None,
        };
        self.publish(
            interrupt_ack_topic(self.robot_id),
            false,
            ack.encode_to_vec(),
        )
        .await;
    }
}

#[cfg(test)]
mod tracer {
    use super::*;

    /// Only an alarm that stops the robot faults it: below a stop the robot still
    /// runs, slowed or paused. An emergency stop is one asked for, by the wired
    /// input or a software request; a flat battery stops that robot only.
    #[test]
    fn only_an_alarm_that_stops_the_robot_faults_it() {
        let with = |code: &str, grade: &str| {
            from_pb_state(&pb::RobotState {
                alarms: vec![pb::Alarm {
                    code: code.into(),
                    grade: grade.into(),
                    message: String::new(),
                    recovery: "Manual".into(),
                    blocks_work: None,
                    category: pb::AlarmCategory::Unspecified.into(),
                    params: std::collections::HashMap::new(),
                }],
                ..Default::default()
            })
            .fault
        };
        for grade in ["Caution", "Warning", "Danger"] {
            assert_eq!(with("c", grade), RobotFaultState::None, "{grade}");
        }
        assert_eq!(with("c", "Critical"), RobotFaultState::Fault);
        for stop in ["INTERLOCK_ESTOP_INPUT", "ESTOP_REQUESTED"] {
            assert_eq!(
                with(stop, "Emergency"),
                RobotFaultState::EmergencyStop,
                "{stop}"
            );
        }
        for other in [
            "BATTERY_SOC_EMERGENCY",
            "BMS_PACK_UNDERVOLTAGE",
            "PATH_DEVIATION",
            "STOP_LATCHED",
        ] {
            assert_eq!(with(other, "Emergency"), RobotFaultState::Fault, "{other}");
        }
    }

    /// A frame that does not name a mode is a robot that has not said it is in
    /// automatic: it reads as `Unknown` and stays out of work, whatever the
    /// port's constructor starts from.
    #[test]
    fn a_frame_that_names_no_mode_reads_as_unknown() {
        for (said, want) in [
            (pb::OperatingMode::Unspecified, RobotModeState::Unknown),
            (pb::OperatingMode::Automatic, RobotModeState::Automatic),
            (pb::OperatingMode::Manual, RobotModeState::Manual),
        ] {
            let state = from_pb_state(&pb::RobotState {
                mode: said.into(),
                ..Default::default()
            });
            assert_eq!(state.mode, want, "{said:?}");
        }
        assert!(
            !from_pb_state(&pb::RobotState::default())
                .mode
                .is_automatic()
        );
    }

    /// A protective field breached, software or hardware, reaches the fleet as a
    /// field violation; a warning field does not, nor does any other alarm.
    #[test]
    fn a_protective_field_breached_is_a_field_violation() {
        let with = |code: &str| {
            from_pb_state(&pb::RobotState {
                alarms: vec![pb::Alarm {
                    code: code.into(),
                    grade: "Danger".into(),
                    message: String::new(),
                    recovery: "Auto".into(),
                    blocks_work: None,
                    category: pb::AlarmCategory::SafetySensor.into(),
                    params: std::collections::HashMap::new(),
                }],
                ..Default::default()
            })
            .field_violation
        };
        assert!(with("SAFETY_FIELD_SW_PROTECTIVE"));
        assert!(with("SAFETY_FIELD_HW_PROTECTIVE"));
        assert!(!with("SAFETY_FIELD_WARNING_1"));
        assert!(!with("LOCALIZATION_LOST"));
        assert!(!from_pb_state(&pb::RobotState::default()).field_violation);
    }

    /// A link report reaches the fleet as the robot read it; an empty string is
    /// a value not read, and a frame without a report carries none.
    #[test]
    fn a_link_report_reaches_the_fleet_as_read() {
        let state = from_pb_state(&pb::RobotState {
            link: Some(pb::LinkReport {
                medium: pb::LinkMedium::Wifi.into(),
                signal_dbm: Some(-67),
                quality_db: Some(28),
                rsrq_db: None,
                attach_id: "AP1".into(),
                band: String::new(),
                retries: Some(12),
                failures: Some(1),
                attach_changes: Some(3),
            }),
            ..Default::default()
        });
        assert_eq!(
            state.link,
            Some(LinkSample {
                medium: LinkMedium::Wifi,
                signal_dbm: Some(-67),
                quality_db: Some(28),
                rsrq_db: None,
                attach_id: Some("AP1".into()),
                band: None,
                retries: Some(12),
                failures: Some(1),
                attach_changes: Some(3),
            })
        );
        assert_eq!(from_pb_state(&pb::RobotState::default()).link, None);
    }

    /// An alarm's params reach the fleet as the robot gave them; an alarm with
    /// none, as from a robot that predates them, reads with none.
    #[test]
    fn an_alarm_s_params_reach_the_fleet() {
        let late = |params: &[(&str, &str)]| pb::Alarm {
            code: "RT_TICKS_LATE".into(),
            grade: "Caution".into(),
            message: String::new(),
            recovery: "Auto".into(),
            blocks_work: None,
            category: pb::AlarmCategory::System.into(),
            params: params
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
        };
        let said = alarm_from_pb(&late(&[("threads", "control 3"), ("window_s", "10")]));
        assert_eq!(
            said.params,
            std::collections::BTreeMap::from([
                ("threads".to_owned(), "control 3".to_owned()),
                ("window_s".to_owned(), "10".to_owned()),
            ])
        );
        assert!(alarm_from_pb(&late(&[])).params.is_empty());
    }

    /// The robot's run state, its word on which alarms keep work away and each
    /// alarm's classification reach the fleet; a robot that says none of them reads
    /// as before, from its task and grades, and a class this build does not know
    /// reads as unsaid.
    #[test]
    fn the_robots_run_state_and_alarm_word_reach_the_fleet() {
        let lost = |blocks_work| pb::Alarm {
            code: "LOCALIZATION_LOST".into(),
            grade: "Danger".into(),
            message: String::new(),
            recovery: "Auto".into(),
            blocks_work,
            category: pb::AlarmCategory::Unspecified.into(),
            params: std::collections::HashMap::new(),
        };
        let task = Uuid::new_v4().to_string();
        let said = from_pb_state(&pb::RobotState {
            run_state: pb::RunState::Working.into(),
            executing_task: task.clone(),
            alarms: vec![lost(Some(false))],
            ..Default::default()
        });
        assert_eq!(said.run_state, RobotRunState::Working);
        assert!(!said.alarms[0].refuses_work(), "the robot's table wins");
        assert_eq!(said.alarms[0].category, None, "the robot does not say");

        let filed = |category: i32| {
            from_pb_state(&pb::RobotState {
                alarms: vec![pb::Alarm {
                    category,
                    ..lost(None)
                }],
                ..Default::default()
            })
            .alarms[0]
                .category
        };
        assert_eq!(
            filed(pb::AlarmCategory::Localization.into()),
            Some(AlarmCategory::Localization)
        );
        assert_eq!(filed(99), None, "a newer robot's class reads as unsaid");

        let unsaid = from_pb_state(&pb::RobotState {
            executing_task: task,
            alarms: vec![lost(None)],
            ..Default::default()
        });
        assert_eq!(unsaid.run_state, RobotRunState::Navigating);
        assert!(unsaid.alarms[0].refuses_work(), "danger, by its grade");
        assert_eq!(
            from_pb_state(&pb::RobotState::default()).run_state,
            RobotRunState::Idle
        );
        assert_eq!(
            from_pb_state(&pb::RobotState {
                run_state: pb::RunState::Initializing.into(),
                ..Default::default()
            })
            .run_state,
            RobotRunState::Initializing
        );
    }

    /// The reach of the robot's forward fields reaches the fleet in metres; a
    /// robot that does not say has none.
    #[test]
    fn the_robots_field_reach_reaches_the_fleet_in_metres() {
        let said = from_pb_state(&pb::RobotState {
            field_stand_reach_mm: Some(805),
            ..Default::default()
        });
        assert_eq!(said.field_stand_reach_m, Some(0.805));
        assert_eq!(
            from_pb_state(&pb::RobotState::default()).field_stand_reach_m,
            None
        );
    }

    /// The robot's self check reaches the fleet as it was sent; a robot that
    /// does not say has none.
    #[test]
    fn the_robots_self_check_reaches_the_fleet() {
        let check = pb::SelfCheck {
            occasion: pb::CheckOccasion::AfterCharge.into(),
            finished: false,
            steps: vec![pb::CheckStep {
                item: pb::CheckItem::ChargeContactorOpen.into(),
                state: pb::CheckStepState::Running.into(),
                elapsed_ms: Some(300),
                limit_ms: Some(1_000),
                ..Default::default()
            }],
        };
        let said = from_pb_state(&pb::RobotState {
            self_check: Some(check.clone()),
            ..Default::default()
        });
        assert_eq!(said.self_check, Some(self_check_from_pb(&check)));
        assert_eq!(from_pb_state(&pb::RobotState::default()).self_check, None);
    }

    /// How far along its route a robot is and how fast it moves reach the
    /// fleet as it says them, its speed across its own frame; a robot that does
    /// not say how far it has got is not read as at its route's start.
    #[test]
    fn the_robots_route_progress_and_speed_reach_the_fleet() {
        let said = from_pb_state(&pb::RobotState {
            route_next: Some(2),
            velocity: Some(pb::Velocity {
                vx: 0.3,
                vy: 0.4,
                omega: 1.0,
            }),
            ..Default::default()
        });
        assert_eq!(said.route_next, Some(2));
        assert!((said.velocity - 0.5).abs() < 1e-12, "{}", said.velocity);
        assert_eq!(from_pb_state(&pb::RobotState::default()).route_next, None);
    }

    /// A speed cap goes out with its task, try, revision and speed, a lifted cap
    /// apart from a cap of 0, and the fleet does not wait for the robot's answer.
    #[test]
    fn a_speed_cap_goes_out_numbered_with_its_speed() {
        let task_id = Uuid::new_v4();
        let cap = |speed_cap_mmps| Interrupt::SpeedCap {
            task_id,
            attempt: 2,
            revision: 5,
            speed_cap_mmps,
        };
        for speed in [Some(600), Some(0), None] {
            let req = to_pb_interrupt(&cap(speed)).unwrap();
            assert_eq!(req.kind(), pb::InterruptKind::SpeedCap);
            assert_eq!(req.task_id, task_id.to_string());
            assert_eq!((req.attempt, req.revision), (2, 5));
            assert_eq!(req.speed_cap_mmps, speed);
            assert_eq!(req.released_until, 0);
        }
        assert!(!awaits_ack(&cap(Some(600))));
        assert!(awaits_ack(&Interrupt::Pause));
    }

    /// A release goes out with how far past its node it reaches and the route it
    /// counts in; a question about the route goes out with no task and is not
    /// waited for.
    #[test]
    fn a_release_goes_out_with_its_distance_and_route_and_a_question_with_neither() {
        let task_id = Uuid::new_v4();
        let release = |released_beyond_mm| Interrupt::Release {
            task_id,
            attempt: 2,
            revision: 5,
            released_until: 3,
            released_beyond_mm,
            route_hash: "4277c6d141ae8379".to_owned(),
        };
        for beyond in [0, 250] {
            let req = to_pb_interrupt(&release(beyond)).unwrap();
            assert_eq!(req.kind(), pb::InterruptKind::Release);
            assert_eq!(req.task_id, task_id.to_string());
            assert_eq!((req.attempt, req.revision, req.released_until), (2, 5, 3));
            assert_eq!(req.released_beyond_mm, beyond);
            assert_eq!(req.route_hash, "4277c6d141ae8379");
        }
        assert!(!awaits_ack(&release(0)));

        let ask = to_pb_interrupt(&Interrupt::SayRoute).unwrap();
        assert_eq!(ask.kind(), pb::InterruptKind::SayRoute);
        assert!(ask.task_id.is_empty());
        assert!(!awaits_ack(&Interrupt::SayRoute));
    }

    /// What a robot says of its release, route, map and height reaches the fleet
    /// as it said it; one that says none of it reads as none, an empty map name
    /// as none, and a report with no route inside as a robot that holds none.
    #[test]
    fn the_new_fields_of_a_frame_reach_the_fleet_as_said() {
        let silent = from_pb_state(&pb::RobotState::default());
        assert_eq!(
            (silent.release, silent.route_offset_mm, silent.held_route),
            (None, None, None)
        );
        assert_eq!((silent.map_id, silent.z), (None, None));

        let said = from_pb_state(&pb::RobotState {
            release: Some(pb::ReleaseHeld {
                revision: 4,
                until: 2,
                beyond_mm: 0,
            }),
            route_offset_mm: Some(1_250),
            held_route: Some(pb::HeldRouteReport { route: None }),
            map_id: Some("hall".to_owned()),
            z: Some(3.5),
            ..Default::default()
        });
        assert_eq!(
            said.release,
            Some(ReleaseHeld {
                revision: 4,
                until: 2,
                beyond_mm: 0
            })
        );
        assert_eq!(said.route_offset_mm, Some(1_250));
        assert_eq!(
            said.held_route,
            Some(probe_fleet_interface::HeldRouteReport::default())
        );
        assert_eq!((said.map_id.as_deref(), said.z), (Some("hall"), Some(3.5)));

        let empty_map = from_pb_state(&pb::RobotState {
            map_id: Some(String::new()),
            ..Default::default()
        });
        assert_eq!(empty_map.map_id, None);
    }

    /// Only a robot that says it awaits a route reads as one that does.
    #[test]
    fn that_a_robot_awaits_a_route_reaches_the_fleet() {
        for (said, reads) in [(None, false), (Some(false), false), (Some(true), true)] {
            let state = from_pb_state(&pb::RobotState {
                awaits_route: said,
                ..Default::default()
            });
            assert_eq!(state.awaits_route, reads, "{said:?}");
        }
    }

    /// The cap a robot echoes reaches the fleet as it said it: a lifted cap stays
    /// told from no word on a cap at all.
    #[test]
    fn the_speed_cap_a_robot_holds_reaches_the_fleet() {
        let held = |speed_mmps| pb::RobotState {
            speed_cap: Some(pb::SpeedCapHeld {
                revision: 3,
                speed_mmps,
            }),
            ..Default::default()
        };
        for speed in [Some(600), Some(0), None] {
            assert_eq!(
                from_pb_state(&held(speed)).speed_cap,
                Some(SpeedCapHeld {
                    revision: 3,
                    speed_mmps: speed,
                })
            );
        }
        assert_eq!(from_pb_state(&pb::RobotState::default()).speed_cap, None);
    }

    /// The system resets a robot refused, and the one it takes, reach the fleet
    /// as the robot sent them; a frame that says nothing carries neither.
    #[test]
    fn a_frame_carries_system_reset_refusals_and_the_ending_both_ways() {
        use probe_fleet_interface::{SystemResetRefusal, SystemResetRefusalReason};
        let refusals = vec![
            SystemResetRefusal {
                seq: 1,
                reason: SystemResetRefusalReason::Moving,
            },
            SystemResetRefusal {
                seq: 2,
                reason: SystemResetRefusalReason::AutomaticWithNothingToRecover,
            },
            SystemResetRefusal {
                seq: 3,
                reason: SystemResetRefusalReason::NoAgent,
            },
        ];
        let said = from_pb_state(&pb::RobotState {
            system_reset_refusals: system_reset_refusals_to_pb(&refusals),
            ending_for_system_reset: true,
            ..Default::default()
        });
        assert_eq!(said.system_reset_refusals, refusals);
        assert!(said.ending_for_system_reset);
        let unsaid = from_pb_state(&pb::RobotState::default());
        assert!(unsaid.system_reset_refusals.is_empty());
        assert!(!unsaid.ending_for_system_reset);
    }

    /// A refusal for a reason this fleet does not know, or for none, is still a
    /// refusal: it reads as an unknown reason, not as nothing refused.
    #[test]
    fn an_unknown_refusal_reason_reads_as_unknown() {
        use probe_fleet_interface::{SystemResetRefusal, SystemResetRefusalReason};
        let said = from_pb_state(&pb::RobotState {
            system_reset_refusals: vec![
                pb::SystemResetRefusal { seq: 4, reason: 99 },
                pb::SystemResetRefusal {
                    seq: 5,
                    reason: pb::SystemResetRefusalReason::Unspecified.into(),
                },
            ],
            ..Default::default()
        });
        let unknown = |seq| SystemResetRefusal {
            seq,
            reason: SystemResetRefusalReason::Unknown,
        };
        assert_eq!(said.system_reset_refusals, vec![unknown(4), unknown(5)]);
    }

    /// A task that tells the robot to stay docked says so on the wire, and one
    /// that does not leaves the robot to undock as its protocol says.
    #[test]
    fn staying_docked_rides_the_dispatch() {
        let mut task = TaskSpec::new(Uuid::new_v4(), "charge");
        assert!(!to_pb_dispatch(&task).stay_docked);
        task.stay_docked = true;
        assert!(to_pb_dispatch(&task).stay_docked);
    }

    #[test]
    fn starting_on_a_link_rides_the_dispatch() {
        let mut task = TaskSpec::new(Uuid::new_v4(), "navigate");
        assert!(!to_pb_dispatch(&task).starts_on_link);
        task.starts_on_link = true;
        assert!(to_pb_dispatch(&task).starts_on_link);
    }

    #[test]
    fn a_rejoin_rides_the_dispatch() {
        let mut task = TaskSpec::new(Uuid::new_v4(), "navigate");
        assert!(!to_pb_dispatch(&task).rejoin);
        task.rejoin = true;
        assert!(to_pb_dispatch(&task).rejoin);
    }

    /// A charge the robot does not say, or says with a number that is none, is not
    /// known: neither the full battery of the port's constructor nor an empty one.
    #[test]
    fn a_charge_not_said_is_not_known() {
        let read = |battery| {
            from_pb_state(&pb::RobotState {
                robot_id: Uuid::new_v4().to_string(),
                battery,
                ..Default::default()
            })
            .battery
        };
        assert_eq!(read(None), None);
        assert_eq!(read(Some(f64::NAN)), None);
        assert_eq!(read(Some(0.85)), Some(0.85));
        assert_eq!(read(Some(1.2)), Some(1.0));
    }

    /// A robot that does not say whether it is localized is not known to be: the
    /// pose of its frame may be the origin an absent one reads as, which is a real
    /// place on the floor.
    #[test]
    fn a_robot_that_does_not_say_it_is_localized_reads_as_not() {
        let read = |localized| {
            from_pb_state(&pb::RobotState {
                robot_id: Uuid::new_v4().to_string(),
                localized,
                ..Default::default()
            })
            .localized
        };
        assert!(!read(None), "not said");
        assert!(!read(Some(false)));
        assert!(read(Some(true)));
    }

    /// Each slot's own sensor reaches the fleet as it reads, a slot it cannot
    /// read as unknown and never as empty.
    #[test]
    fn what_each_slot_reads_reaches_the_fleet() {
        let slot = |id: &str, load: pb::LoadSense| pb::SlotLoad {
            slot: id.into(),
            load: load.into(),
        };
        let state = from_pb_state(&pb::RobotState {
            robot_id: Uuid::new_v4().to_string(),
            load: pb::LoadSense::Present.into(),
            slot_loads: vec![
                slot("A1", pb::LoadSense::Present),
                slot("A2", pb::LoadSense::Absent),
                slot("A3", pb::LoadSense::Unknown),
            ],
            ..Default::default()
        });
        assert_eq!(state.load, Some(true));
        let read: Vec<_> = state
            .slot_loads
            .iter()
            .map(|s| (s.slot.as_str(), s.load))
            .collect();
        assert_eq!(
            read,
            [("A1", Some(true)), ("A2", Some(false)), ("A3", None)]
        );
    }

    /// The load a task starts with goes out and reads back as it was; unknown
    /// sends no field. A field the robot cannot read is unknown, never empty.
    #[test]
    fn the_load_aboard_rides_the_dispatch() {
        let mut task = TaskSpec::new(Uuid::new_v4(), "navigate");
        assert_eq!(to_pb_dispatch(&task).load, None);
        for load in [
            LoadAboard::Unknown,
            LoadAboard::Empty,
            LoadAboard::Laden(vec![]),
            LoadAboard::Laden(vec![
                AboardPayload::named("tote"),
                AboardPayload::named("tray"),
            ]),
            LoadAboard::Laden(vec![
                AboardPayload::new(Some("tote".into()), Some("A1".into())),
                AboardPayload::new(None, Some("A2".into())),
            ]),
        ] {
            task.load = load.clone();
            assert_eq!(
                load_aboard_from_pb(to_pb_dispatch(&task).load.as_ref()),
                load
            );
        }
        for damaged in [
            pb::LoadAboard {
                state: 7,
                payloads: vec![],
                unknown_slots: vec![],
            },
            pb::LoadAboard {
                state: pb::LoadState::Empty.into(),
                payloads: vec![pb::AboardPayload {
                    payload: "tote".into(),
                    slot: String::new(),
                }],
                unknown_slots: vec![],
            },
        ] {
            assert_eq!(load_aboard_from_pb(Some(&damaged)), LoadAboard::Unknown);
        }
    }

    /// What the fleet knows of some slots and not of others reaches the robot slot by slot,
    /// and a robot that does not read the unknown ones takes itself for laden or not known,
    /// never for empty. A field that contradicts itself leaves nothing known.
    #[test]
    fn a_load_partly_known_rides_the_dispatch_and_never_reads_as_empty() {
        use prost::Message as _;

        /// The message as a robot reads it that was built before the unknown slots.
        #[derive(Clone, PartialEq, prost::Message)]
        struct Earlier {
            #[prost(enumeration = "pb::LoadState", tag = "1")]
            state: i32,
            #[prost(message, repeated, tag = "3")]
            payloads: Vec<pb::AboardPayload>,
        }

        let tote = || AboardPayload::new(Some("tote".into()), Some("A1".into()));
        for (payloads, earlier) in [
            (vec![tote()], pb::LoadState::Laden),
            (vec![], pb::LoadState::Unknown),
        ] {
            let mut task = TaskSpec::new(Uuid::new_v4(), "navigate");
            task.load = LoadAboard::of_slots(payloads, vec!["A2".into()]);
            let wire = to_pb_dispatch(&task).load.expect("said");
            assert_eq!(load_aboard_from_pb(Some(&wire)), task.load);
            let read = Earlier::decode(wire.encode_to_vec().as_slice()).unwrap();
            assert_eq!(read.state(), earlier);
        }

        let sent = |state: pb::LoadState, payloads: Vec<pb::AboardPayload>| {
            load_aboard_from_pb(Some(&pb::LoadAboard {
                state: state.into(),
                payloads,
                unknown_slots: vec!["A2".into()],
            }))
        };
        let aboard = pb::AboardPayload {
            payload: "tote".into(),
            slot: "A1".into(),
        };
        assert_eq!(sent(pb::LoadState::Empty, vec![]), LoadAboard::Unknown);
        assert_eq!(
            sent(pb::LoadState::Unknown, vec![aboard]),
            LoadAboard::Unknown
        );
        assert_eq!(
            sent(pb::LoadState::Laden, vec![]),
            LoadAboard::Laden(vec![]),
            "something aboard, nothing known of any slot"
        );
    }

    /// Every target shape reaches the robot as the fleet bound it.
    #[test]
    fn a_target_survives_the_wire() {
        use prost::Message;
        for target in [
            TaskBinding::node("N-1"),
            TaskBinding::Port {
                equipment_id: Some("EQ-1".to_owned()),
                port: "P-1".to_owned(),
            },
            TaskBinding::Port {
                equipment_id: None,
                port: "F-1".to_owned(),
            },
        ] {
            let wire = target_to_pb(&target).encode_to_vec();
            let read = target_from_pb(&pb::TaskTarget::decode(wire.as_slice()).unwrap());
            assert_eq!(read, Some(target));
        }
        assert_eq!(target_from_pb(&pb::TaskTarget::default()), None);
    }
}

#[cfg(test)]
mod test_broker {
    //! The embedded `rumqttd` broker the MQTT tests stand up, with the fleet's hub
    //! linked to it the way a fleet links its own.
    use super::*;
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    /// The listener identity of an mTLS broker and the CA its clients chain to, with
    /// the client identity a test dials it by.
    pub struct BrokerTls {
        pub ca: PathBuf,
        pub cert: PathBuf,
        pub key: PathBuf,
        pub client: Arc<rustls::ClientConfig>,
        /// The tenant `client`'s certificate names: the broker lets it publish only
        /// under that tenant's topics.
        pub client_tenant: String,
    }

    /// How many free ports a test broker tries before the test fails.
    const ATTEMPTS: usize = 5;

    /// The topic a probe publishes to under `tenant`, to tell a broker is this
    /// test's own: an mTLS broker keeps each client to its own tenant's topics.
    fn owner_topic(tenant: &str) -> String {
        format!("/tenants/{tenant}/probe-test/broker-owner")
    }

    /// Starts a v4 broker on a free loopback port, over mTLS when `tls` is given,
    /// and returns the port with the hub linked to it. Blocks until the broker
    /// answers on the port as its own; another free port is tried otherwise.
    pub fn start(tls: Option<&BrokerTls>) -> (u16, ConduitHub) {
        for _ in 0..ATTEMPTS {
            let port = crate::test_port::loopback_test_port();
            if let Some(hub) = start_on(port, tls) {
                return (port, hub);
            }
        }
        panic!("no broker of this test came up on {ATTEMPTS} free ports");
    }

    /// Starts a v4 broker on `port`, over mTLS when `tls` is given, and returns the
    /// hub linked to it once the port is its own; `None` when it is not.
    ///
    /// A free port is let go before the broker binds it, and another test process
    /// running meanwhile may take it: the broker then cannot bind, while a
    /// connection to the port reaches the other process's broker, which goes away
    /// with that process. So the port counts only once a message a client publishes
    /// to it, over mTLS by `tls`'s client identity when given, reaches this broker's
    /// own router.
    pub fn start_on(port: u16, tls: Option<&BrokerTls>) -> Option<ConduitHub> {
        // rumqttd builds its rustls config off the process-default provider; the
        // workspace is ring-only (ADR-041), so install ring as the default here.
        let _ = rustls::crypto::ring::default_provider().install_default();

        let path = |p: &PathBuf| p.to_string_lossy().into_owned();
        let server = rumqttd::ServerSettings {
            name: "v4".to_owned(),
            listen: format!("127.0.0.1:{port}").parse().unwrap(),
            // A `capath` makes the broker require and verify client certificates.
            tls: tls.map(|t| rumqttd::TlsConfig::Rustls {
                capath: Some(path(&t.ca)),
                certpath: path(&t.cert),
                keypath: path(&t.key),
            }),
            next_connection_delay_ms: 0,
            connections: rumqttd::ConnectionSettings {
                connection_timeout_ms: 10_000,
                max_payload_size: MAX_PACKET_BYTES,
                max_inflight_count: 100,
                auth: None,
                external_auth: None,
                dynamic_filters: false,
            },
        };
        let mut v4 = HashMap::new();
        v4.insert("v4".to_owned(), server);
        let config = rumqttd::Config {
            id: 0,
            router: rumqttd::RouterConfig {
                max_connections: 100,
                max_outgoing_packet_count: 200,
                max_segment_size: 104_857_600,
                max_segment_count: 10,
                ..Default::default()
            },
            v4: Some(v4),
            ..Default::default()
        };

        let mut broker = rumqttd::Broker::new(config);
        let hub = ConduitHub::attach(&broker).expect("the hub links to the broker");
        // The router runs from `new`, so the subscription stands before the port is
        // listened on.
        let (mut owner, mut heard) = broker
            .link("probe-test-owner")
            .expect("a local link to the broker");
        let topic = owner_topic(tls.map_or("probe-test", |t| t.client_tenant.as_str()));
        owner
            .subscribe(topic.clone())
            .expect("the owner's subscription");
        std::thread::spawn(move || {
            let _ = broker.start();
        });

        let token = Uuid::new_v4().simple().to_string();
        let mut opts = MqttOptions::new(format!("probe-{token}"), "127.0.0.1", port);
        opts.set_keep_alive(Duration::from_secs(5));
        opts.set_max_packet_size(MAX_PACKET_BYTES, MAX_PACKET_BYTES);
        if let Some(tls) = tls {
            opts.set_transport(Transport::tls_with_config(TlsConfiguration::Rustls(
                Arc::clone(&tls.client),
            )));
        }
        let (client, mut connection) = rumqttc::Client::new(opts, 4);
        let _ = client.publish(topic, QoS::AtMostOnce, false, token.clone().into_bytes());
        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        std::thread::spawn({
            let done = Arc::clone(&done);
            move || {
                // Dialled again after each failure, the listener not yet up among them,
                // until the probe is over.
                for event in connection.iter() {
                    if done.load(std::sync::atomic::Ordering::Acquire) {
                        break;
                    }
                    if event.is_err() {
                        std::thread::sleep(Duration::from_millis(20));
                    }
                }
            }
        });

        let deadline = Instant::now() + Duration::from_secs(5);
        let ours = loop {
            match heard.recv_deadline(deadline) {
                Ok(Some(rumqttd::Notification::Forward(forward)))
                    if forward.publish.payload.as_ref() == token.as_bytes() =>
                {
                    break true;
                }
                Ok(_) if Instant::now() < deadline => {}
                _ => break false,
            }
        };
        done.store(true, std::sync::atomic::Ordering::Release);
        let _ = client.try_disconnect();
        ours.then_some(hub)
    }

    /// What a bare MQTT client saw from the broker.
    #[derive(Debug)]
    pub enum Seen {
        Subscribed,
        Publish,
        /// The connection ended; nothing follows.
        Closed,
    }

    /// A bare MQTT client, for the things a conduit robot never does: it publishes
    /// and subscribes wherever the test points it. Returns the client and what the
    /// broker sent back.
    pub fn raw_client(
        name: &str,
        port: u16,
        tls: Option<Arc<rustls::ClientConfig>>,
    ) -> (rumqttc::Client, mpsc::Receiver<Seen>) {
        let mut opts = MqttOptions::new(name, "127.0.0.1", port);
        opts.set_keep_alive(Duration::from_secs(5));
        opts.set_max_packet_size(MAX_PACKET_BYTES, MAX_PACKET_BYTES);
        if let Some(tls) = tls {
            opts.set_transport(Transport::tls_with_config(TlsConfiguration::Rustls(tls)));
        }
        let (client, mut connection) = rumqttc::Client::new(opts, 16);
        let (tx, seen) = mpsc::channel();
        std::thread::spawn(move || {
            for event in connection.iter() {
                let sent = match event {
                    Ok(Event::Incoming(Packet::SubAck(_))) => tx.send(Seen::Subscribed),
                    Ok(Event::Incoming(Packet::Publish(_))) => tx.send(Seen::Publish),
                    Ok(_) => Ok(()),
                    Err(_) => {
                        let _ = tx.send(Seen::Closed);
                        break;
                    }
                };
                if sent.is_err() {
                    break;
                }
            }
        });
        (client, seen)
    }

    /// A plaintext broker is not taken to be up on a port another broker holds, as
    /// another test process's may hold a port this one picked and let go.
    #[test]
    fn a_broker_is_not_taken_up_on_a_port_another_broker_holds() {
        let (held, _other) = start(None);
        assert!(
            start_on(held, None).is_none(),
            "a port the other broker holds is not this broker's"
        );
        assert_ne!(
            start(None).0,
            held,
            "this broker comes up on a port of its own"
        );
    }

    /// Waits for the state report `wanted` accepts, failing the test after 10 s.
    pub fn await_state(
        states: &mpsc::Receiver<RobotStateUpdated>,
        what: &str,
        wanted: impl Fn(&RobotStateUpdated) -> bool,
    ) -> RobotStateUpdated {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            assert!(Instant::now() <= deadline, "no state {what} arrived");
            if let Ok(state) = states.recv_timeout(Duration::from_millis(200))
                && wanted(&state)
            {
                return state;
            }
        }
    }
}

#[cfg(test)]
mod hub_tracer {
    //! The fleet's seat on its own broker: the contract the dialing adapter keeps,
    //! over the in-process link.
    use super::test_broker::{await_state, raw_client};
    use super::*;
    use std::time::Duration;

    /// Brings `robot` up on the plaintext broker at `port`. The runtime drives the
    /// robot's react loop, so it has to outlive the test body.
    fn robot_up(robot: MqttConduitRobot, port: u16) -> tokio::runtime::Runtime {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime
            .block_on(robot.serve("127.0.0.1".to_owned(), port))
            .expect("robot connects to the broker");
        runtime
    }

    #[test]
    fn a_dispatch_round_trips_through_the_hub() {
        let (port, hub) = test_broker::start(None);
        let robot_id = Uuid::new_v4();
        let _robot = robot_up(MqttConduitRobot::new(robot_id), port);

        let mut adapter = hub.adapter(robot_id, Capabilities::new()).unwrap();
        assert!(adapter.capabilities().has(capability::FULL_FIDELITY_STATE));
        let states = adapter.subscribe_state();

        let task_id = Uuid::new_v4();
        assert!(matches!(
            adapter
                .dispatch(&TaskSpec::new(task_id, "navigate"))
                .unwrap(),
            AdapterAck::Accepted
        ));
        await_state(&states, "naming the dispatched task", |s| {
            s.executing_task == Some(task_id)
        });
    }

    #[test]
    fn a_rejection_returns_through_the_hub() {
        let (port, hub) = test_broker::start(None);
        let robot_id = Uuid::new_v4();
        let _robot = robot_up(
            MqttConduitRobot::new(robot_id).rejecting("busy: carrying a load"),
            port,
        );

        let mut adapter = hub.adapter(robot_id, Capabilities::new()).unwrap();
        match adapter
            .dispatch(&TaskSpec::new(Uuid::new_v4(), "navigate"))
            .unwrap()
        {
            AdapterAck::Rejected { reason } => assert_eq!(reason, "busy: carrying a load"),
            other => panic!("expected the robot's rejection, got {other:?}"),
        }
    }

    /// The answer to a place given comes on its receipt, and another interrupt sent
    /// meanwhile gets its own.
    #[test]
    fn a_place_given_is_answered_beside_the_other_interrupts() {
        let (port, hub) = test_broker::start(None);
        let robot_id = Uuid::new_v4();
        let _robot = robot_up(MqttConduitRobot::new(robot_id), port);
        let mut adapter = hub.adapter(robot_id, Capabilities::new()).unwrap();
        assert_eq!(adapter.takes_pose(), None);
        let given = probe_fleet_interface::PoseGiven {
            x: 1.0,
            y: 2.0,
            theta: 0.0,
            map: "floor".to_owned(),
        };
        let receipt = adapter.send_pose(&given).unwrap();
        assert!(adapter.interrupt(&Interrupt::Pause).unwrap().is_accepted());
        let started = std::time::Instant::now();
        let answer = loop {
            if let Some(answer) = receipt.try_next() {
                break answer;
            }
            assert!(started.elapsed() < Duration::from_secs(10), "no answer");
            std::thread::sleep(Duration::from_millis(5));
        };
        let refused = probe_fleet_interface::PoseRefused::because(
            probe_fleet_interface::PoseRefusal::NotSupported,
        );
        assert_eq!(answer, probe_fleet_interface::PoseAnswer::Refused(refused));
    }

    /// A robot lets go of the fleet's emergency stop and stands held until a resume; its
    /// answer comes on the receipt.
    #[test]
    fn a_released_stop_is_answered_and_leaves_the_robot_held() {
        let (port, hub) = test_broker::start(None);
        let robot_id = Uuid::new_v4();
        let _robot = robot_up(MqttConduitRobot::new(robot_id), port);
        let mut adapter = hub.adapter(robot_id, Capabilities::new()).unwrap();
        let states = adapter.subscribe_state();
        let stopped = adapter.interrupt(&Interrupt::EmergencyStop).unwrap();
        assert!(stopped.is_accepted());
        let receipt = adapter.release_stop().unwrap();
        let started = std::time::Instant::now();
        let answer = loop {
            if let Some(answer) = receipt.try_take() {
                break answer;
            }
            assert!(started.elapsed() < Duration::from_secs(10), "no answer");
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(answer, probe_fleet_interface::ReleaseAnswer::Taken);
        let until = |what: &str, is: fn(&RobotStateUpdated) -> bool| {
            let started = std::time::Instant::now();
            while !states.try_iter().any(|s| is(&s)) {
                assert!(started.elapsed() < Duration::from_secs(10), "never {what}");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        until("held, with no stop left", |s| {
            s.paused && s.fault == probe_fleet_interface::RobotFaultState::None
        });
        assert!(adapter.interrupt(&Interrupt::Resume).unwrap().is_accepted());
        until("let go by the resume", |s| !s.paused);
    }

    /// A dispatch no robot answers comes back undelivered within its wait, not
    /// accepted, so the robot's session goes on polling.
    #[test]
    fn a_dispatch_nobody_answers_is_not_delivered() {
        let (_port, hub) = test_broker::start(None);
        let mut adapter = hub.adapter(Uuid::new_v4(), Capabilities::new()).unwrap();
        let started = std::time::Instant::now();
        let outcome = adapter.dispatch(&TaskSpec::new(Uuid::new_v4(), "navigate"));
        assert!(
            matches!(outcome, Err(AdapterError::NotConnected(_))),
            "{outcome:?}"
        );
        assert!(
            started.elapsed() < DISPATCH_ACK_TIMEOUT + Duration::from_secs(2),
            "{:?}",
            started.elapsed()
        );
    }

    /// State is last-known: a robot that reported before the fleet opened its
    /// channel is heard all the same, or it would sit unheard and unschedulable.
    #[test]
    fn the_retained_state_reaches_an_adapter_opened_after_the_robot_reported() {
        let (port, hub) = test_broker::start(None);
        let robot_id = Uuid::new_v4();
        let task_id = Uuid::new_v4();
        let mission_id = Uuid::new_v4();
        let _robot = robot_up(
            MqttConduitRobot::new(robot_id).executing(task_id, mission_id, Vec::new()),
            port,
        );

        let adapter = hub.adapter(robot_id, Capabilities::new()).unwrap();
        let state = await_state(&adapter.subscribe_state(), "carrying the frontier", |s| {
            s.executing_mission.is_some()
        });
        assert_eq!(state.executing_task, Some(task_id));
        assert_eq!(state.executing_mission, Some(mission_id));
    }

    /// A robot's channel is opened again while the old adapter is still around:
    /// the new one hears the last state, and the old one going away later does not
    /// take the new one's route with it.
    #[test]
    fn a_channel_opened_again_works_and_survives_the_old_adapter() {
        let (port, hub) = test_broker::start(None);
        let robot_id = Uuid::new_v4();
        let task_id = Uuid::new_v4();
        let _robot = robot_up(
            MqttConduitRobot::new(robot_id).executing(task_id, Uuid::new_v4(), Vec::new()),
            port,
        );

        let old = hub.adapter(robot_id, Capabilities::new()).unwrap();
        await_state(&old.subscribe_state(), "on the first adapter", |s| {
            s.executing_task == Some(task_id)
        });

        let mut new = hub.adapter(robot_id, Capabilities::new()).unwrap();
        let states = new.subscribe_state();
        await_state(&states, "on the second adapter", |s| {
            s.executing_task == Some(task_id)
        });

        drop(old);
        let next = Uuid::new_v4();
        assert!(matches!(
            new.dispatch(&TaskSpec::new(next, "navigate")).unwrap(),
            AdapterAck::Accepted
        ));
        await_state(&states, "naming the task dispatched after the drop", |s| {
            s.executing_task == Some(next)
        });
    }

    /// The robot a report counts for is the one whose topic carried it, whatever id
    /// the payload names: the broker vouches for the topic, nothing vouches for the
    /// payload.
    #[test]
    fn a_report_counts_for_the_robot_whose_topic_carried_it() {
        let (port, hub) = test_broker::start(None);
        let sender = Uuid::new_v4();
        let named = Uuid::new_v4();
        let of_sender = hub.adapter(sender, Capabilities::new()).unwrap();
        let of_named = hub.adapter(named, Capabilities::new()).unwrap();
        let sender_states = of_sender.subscribe_state();
        let named_states = of_named.subscribe_state();

        let task_id = Uuid::new_v4();
        let (client, _seen) = raw_client("sender", port, None);
        let report = pb::RobotState {
            robot_id: named.to_string(),
            executing_task: task_id.to_string(),
            ..Default::default()
        };
        client
            .publish(
                state_topic(sender),
                QoS::AtLeastOnce,
                false,
                report.encode_to_vec(),
            )
            .unwrap();

        let state = await_state(&sender_states, "on the sender's adapter", |s| {
            s.executing_task == Some(task_id)
        });
        assert_eq!(state.robot_id, sender);
        assert!(
            named_states
                .recv_timeout(Duration::from_millis(300))
                .is_err(),
            "the robot the payload names heard nothing"
        );
    }
}

#[cfg(test)]
mod mqtt_tracer {
    //! The conduit contract over MQTT + protobuf (ADR-052 §D6), with the fleet
    //! dialing the broker like the robot does — the posture of a broker outside the
    //! fleet process. Each test stands up an embedded `rumqttd` broker in-process
    //! and proves the full-fidelity round trip rides it.
    use super::*;
    use std::time::{Duration, Instant};

    /// Start an embedded plaintext broker on a free port and return the port.
    fn start_broker() -> u16 {
        test_broker::start(None).0
    }

    /// Relays bytes both ways between `a` and `b` until either side closes.
    fn relay(a: std::net::TcpStream, b: std::net::TcpStream) {
        let pairs = [(a.try_clone().unwrap(), b.try_clone().unwrap()), (b, a)];
        for (mut from, mut to) in pairs {
            std::thread::spawn(move || {
                let _ = std::io::copy(&mut from, &mut to);
                let _ = to.shutdown(std::net::Shutdown::Both);
            });
        }
    }

    /// A loopback listener in front of the broker on `broker` that closes the
    /// first connection as soon as it takes it and relays every later one.
    /// Returns its port and the count of connections it took.
    fn dropping_first_dial(broker: u16) -> (u16, Arc<std::sync::atomic::AtomicUsize>) {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let taken = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = Arc::clone(&taken);
        std::thread::spawn(move || {
            for dialled in listener.incoming().flatten() {
                if count.fetch_add(1, Ordering::SeqCst) == 0 {
                    drop(dialled);
                } else if let Ok(upstream) = std::net::TcpStream::connect(("127.0.0.1", broker)) {
                    relay(dialled, upstream);
                }
            }
        });
        (port, taken)
    }

    /// Takes a robot's connection on `stream` until it ends: accepts it, acknowledges what
    /// it subscribes to and tells `heard` every packet.
    fn accept_robot(mut stream: std::net::TcpStream, heard: &mpsc::Sender<Packet>) {
        use std::io::{Read as _, Write as _};
        stream.write_all(&[0x20, 2, 0, 0]).unwrap();
        let mut said: Vec<u8> = Vec::new();
        let mut chunk = [0; 4096];
        while let Ok(count @ 1..) = stream.read(&mut chunk) {
            said.extend_from_slice(&chunk[..count]);
            let mut left = said.as_slice().into();
            while let Ok(packet) = Packet::read(&mut left, MAX_PACKET_BYTES) {
                if let Packet::Subscribe(asked) = &packet {
                    let [high, low] = asked.pkid.to_be_bytes();
                    let count = u8::try_from(asked.filters.len()).unwrap();
                    let mut suback = vec![0x90, 2 + count, high, low];
                    suback.resize(suback.len() + usize::from(count), 1);
                    let _ = stream.write_all(&suback);
                }
                let _ = heard.send(packet);
            }
            said = left.to_vec();
        }
    }

    /// A broker that sends `last` once `go` says so and ends the connection with it, says
    /// so on `ended`, then takes the robot's next dial. Returns its port and what the robot
    /// sends on that second connection.
    fn broker_ending_with(
        last: rumqttc::Publish,
        go: mpsc::Receiver<()>,
        ended: mpsc::Sender<()>,
    ) -> (u16, mpsc::Receiver<Packet>) {
        use std::io::Write as _;
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let (heard, hearing) = mpsc::channel();
        std::thread::spawn(move || {
            let (mut first, _) = listener.accept().unwrap();
            let taken = first.try_clone().unwrap();
            std::thread::spawn(move || accept_robot(taken, &mpsc::channel().0));
            go.recv().unwrap();
            let mut bytes = [].as_slice().into();
            last.write(&mut bytes).unwrap();
            first.write_all(&bytes).unwrap();
            first.shutdown(std::net::Shutdown::Write).unwrap();
            ended.send(()).unwrap();

            let (second, _) = listener.accept().unwrap();
            accept_robot(second, &heard);
        });
        (port, hearing)
    }

    /// The stand-in takes a dispatch that comes with the end of its connection before it
    /// dials again, as a robot does: its answer goes out ahead of its announcement.
    #[test]
    fn a_dispatch_read_with_the_connections_end_is_answered_before_the_next_announcement() {
        let robot_id = Uuid::new_v4();
        let dispatch = pb::DispatchRequest {
            task_id: Uuid::new_v4().to_string(),
            task_type: "navigate".into(),
            ..Default::default()
        };
        let mut last = rumqttc::Publish::new(
            cmd_topic(robot_id),
            QoS::AtLeastOnce,
            dispatch.encode_to_vec(),
        );
        last.pkid = 1;
        let (go, gone) = mpsc::channel();
        let (ended, end) = mpsc::channel();
        let (port, hearing) = broker_ending_with(last, gone, ended);
        // The robot runs only inside `block_on`. It is not there while the broker sends the
        // dispatch and ends the connection, so it always finds the two together: one that
        // read the dispatch alone would answer it on the connection about to end.
        let boot = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        boot.block_on(async {
            let robot = MqttConduitRobot::new(robot_id);
            robot.serve("127.0.0.1".to_owned(), port).await.unwrap();
            tokio::time::sleep(Duration::from_millis(300)).await;
        });
        go.send(()).unwrap();
        end.recv().unwrap();
        std::thread::sleep(Duration::from_millis(50));

        let told = [ack_topic(robot_id), announce_topic(robot_id)];
        let answered = told[0].clone();
        let first = boot.block_on(async {
            let heard = tokio::task::spawn_blocking(move || {
                loop {
                    let packet = hearing
                        .recv_timeout(Duration::from_secs(30))
                        .expect("the robot is back");
                    if let Packet::Publish(p) = packet
                        && told.contains(&p.topic)
                    {
                        break p.topic;
                    }
                }
            });
            heard.await.unwrap()
        });
        assert_eq!(first, answered);
    }

    /// A robot whose first dial the broker drops dials again and connects.
    #[test]
    fn a_robot_whose_first_dial_is_dropped_dials_again() {
        let (port, taken) = dropping_first_dial(start_broker());
        let robot = MqttConduitRobot::new(Uuid::new_v4());
        let boot = tokio::runtime::Runtime::new().unwrap();
        boot.block_on(robot.serve("127.0.0.1".to_owned(), port))
            .expect("the robot connects on a later dial");
        assert!(
            taken.load(Ordering::SeqCst) >= 2,
            "the first dial was dropped"
        );
    }

    /// A stream nobody reads does not cut the robot off: an announcement that comes
    /// after the fleet let go of the announce stream is dropped, and the robot's
    /// state still arrives. The announce topic is retained, so one connection can
    /// bring the same announcement twice.
    #[test]
    fn a_stream_nobody_reads_does_not_cut_the_robot_off() {
        let port = start_broker();
        let robot_id = Uuid::new_v4();
        let adapter = MqttConduitAdapter::connect(
            "127.0.0.1".to_owned(),
            port,
            robot_id,
            Capabilities::new(),
        )
        .unwrap();
        let states = adapter.subscribe_state();
        drop(adapter.subscribe_announce());

        let (client, _seen) = test_broker::raw_client("robot", port, None);
        let announce = announce_to_pb(&probe_fleet_interface::RobotAnnounce {
            unsaid: Vec::new(),
            robot_id,
            boot_id: "boot-1".into(),
            software_version: String::new(),
            contract_version: CONTRACT_VERSION,
            model: String::new(),
            capabilities: Vec::new(),
            load_types: None,
            announced_at_ms: 0,
            drive: None,
            hardware: None,
            software_features: Vec::new(),
            counters_chain_id: String::new(),
            host_id: String::new(),
            slots: Vec::new(),
        });
        client
            .publish(
                announce_topic(robot_id),
                QoS::AtLeastOnce,
                false,
                announce.encode_to_vec(),
            )
            .unwrap();
        let task_id = Uuid::new_v4();
        let report = pb::RobotState {
            executing_task: task_id.to_string(),
            ..Default::default()
        };
        client
            .publish(
                state_topic(robot_id),
                QoS::AtLeastOnce,
                false,
                report.encode_to_vec(),
            )
            .unwrap();
        test_broker::await_state(&states, "after an announcement nobody read", |s| {
            s.executing_task == Some(task_id)
        });
    }

    /// The stand-in carries out the task types a robot does and refuses any
    /// other, so a fleet that sends one is found out here too.
    #[test]
    fn a_task_type_no_robot_carries_out_is_refused() {
        let port = start_broker();
        let robot_id = Uuid::new_v4();
        let boot = tokio::runtime::Runtime::new().unwrap();
        boot.block_on(MqttConduitRobot::new(robot_id).serve("127.0.0.1".to_owned(), port))
            .expect("robot connects to the broker");
        let mut adapter = MqttConduitAdapter::connect(
            "127.0.0.1".to_owned(),
            port,
            robot_id,
            Capabilities::new(),
        )
        .expect("adapter connects to the broker");

        for task_type in ["software-update", "work_instruction"] {
            let task = TaskSpec::new(Uuid::new_v4(), task_type);
            let ack = adapter.dispatch(&task).unwrap();
            assert!(
                matches!(&ack, AdapterAck::Rejected { reason } if reason.contains(task_type)),
                "{ack:?}"
            );
        }
    }

    /// The full-fidelity execution state round-trips over a real MQTT broker: a
    /// dispatch reaches the robot, and the robot's report (over the wire) names
    /// it as `executing_task` — the field the fleet reconstructs a binding from
    /// after a restart (ADR-051 §D2).
    #[test]
    fn executing_task_round_trips_over_mqtt() {
        let port = start_broker();
        let robot_id = Uuid::new_v4();

        // Bring the loopback robot up on the broker (subscribed to its command
        // topic before any dispatch is sent).
        let boot = tokio::runtime::Runtime::new().unwrap();
        boot.block_on(async {
            MqttConduitRobot::new(robot_id)
                .serve("127.0.0.1".to_owned(), port)
                .await
                .expect("robot connects to the broker");
        });

        let mut adapter = MqttConduitAdapter::connect(
            "127.0.0.1".to_owned(),
            port,
            robot_id,
            Capabilities::new(),
        )
        .expect("adapter connects to the broker");

        // conduit declares full fidelity — the ceiling VDA5050 cannot reach —
        // regardless of the transport underneath.
        assert!(adapter.capabilities().has(capability::FULL_FIDELITY_STATE));

        let states = adapter.subscribe_state();

        let task_id = Uuid::new_v4();
        let task = TaskSpec::new(task_id, "navigate".to_string());
        assert!(matches!(
            adapter.dispatch(&task).unwrap(),
            AdapterAck::Accepted
        ));

        // The report, delivered over MQTT, names the dispatched task.
        let deadline = Instant::now() + Duration::from_secs(10);
        let recovered = loop {
            assert!(
                Instant::now() <= deadline,
                "no state carrying the executing task arrived over MQTT"
            );
            if let Ok(state) = states.recv_timeout(Duration::from_millis(200))
                && state.executing_task == Some(task_id)
            {
                break state.executing_task.unwrap();
            }
        };
        assert_eq!(
            recovered, task_id,
            "the executing task survived the MQTT hop"
        );
    }

    /// A standing alarm rides MQTT (ADR-054): a robot with a latched E-stop
    /// carries it on its retained state report, and the adapter recovers the grade
    /// and recovery kind over the wire — the graded, recovery-tagged detail the
    /// fleet's `AlarmManager` needs, over the production transport.
    #[test]
    fn standing_alarm_round_trips_over_mqtt() {
        let port = start_broker();
        let robot_id = Uuid::new_v4();

        let boot = tokio::runtime::Runtime::new().unwrap();
        boot.block_on(async {
            MqttConduitRobot::new(robot_id)
                .with_alarms(vec![pb::Alarm {
                    code: "INTERLOCK_ESTOP_INPUT".to_owned(),
                    grade: "Emergency".to_owned(),
                    message: "emergency stop latched on the vehicle".to_owned(),
                    recovery: "Manual".to_owned(),
                    blocks_work: None,
                    category: pb::AlarmCategory::Unspecified.into(),
                    params: std::collections::HashMap::new(),
                }])
                .serve("127.0.0.1".to_owned(), port)
                .await
                .expect("robot connects to the broker");
        });

        let adapter = MqttConduitAdapter::connect(
            "127.0.0.1".to_owned(),
            port,
            robot_id,
            Capabilities::new(),
        )
        .expect("adapter connects to the broker");

        let states = adapter.subscribe_state();

        // The retained initial report carries the standing alarm to whichever side
        // subscribes second — no dispatch needed, the alarm just stands.
        let deadline = Instant::now() + Duration::from_secs(10);
        let state = loop {
            assert!(
                Instant::now() <= deadline,
                "no state carrying the standing alarm arrived over MQTT"
            );
            if let Ok(state) = states.recv_timeout(Duration::from_millis(200))
                && !state.alarms.is_empty()
            {
                break state;
            }
        };
        let alarm = state.alarms.first().unwrap();
        assert_eq!(
            alarm.code, "INTERLOCK_ESTOP_INPUT",
            "the alarm code survived the hop"
        );
        assert_eq!(
            alarm.grade,
            AlarmGrade::Emergency,
            "the grade survived — the fleet raises it at this severity"
        );
        assert_eq!(
            alarm.recovery,
            AlarmRecovery::Manual,
            "the recovery kind survived — the operator must walk to the vehicle"
        );
        // D5 (ADR-054): the fault summary is derived from the alarm report, so a
        // robot reporting an E-stop cannot decode as fault-clear (and read Ready).
        assert_eq!(
            state.fault,
            RobotFaultState::EmergencyStop,
            "an Emergency alarm decodes to an emergency-stop fault"
        );
        assert_eq!(
            state.estop_release,
            Some(EmergencyStopRelease::Manual),
            "a manual-recovery E-stop is released at the vehicle"
        );
    }

    /// A robot mid-flight re-announces its execution frontier on connect
    /// (ADR-051 D2): a robot seeded as executing a task within a mission, with two
    /// legs already finished, carries the whole frontier on its retained state
    /// report. A fleet that restarts under this robot recovers the binding from this
    /// report and reconciles it (finished legs stay done, the executing leg is
    /// pinned) rather than re-dispatching.
    #[test]
    fn a_seeded_frontier_is_reannounced_on_connect_over_mqtt() {
        let port = start_broker();
        let robot_id = Uuid::new_v4();
        let task_id = Uuid::new_v4();
        let mission_id = Uuid::new_v4();
        let done_a = Uuid::new_v4();
        let done_b = Uuid::new_v4();

        let boot = tokio::runtime::Runtime::new().unwrap();
        boot.block_on(async {
            MqttConduitRobot::new(robot_id)
                .executing(task_id, mission_id, vec![done_a, done_b])
                .serve("127.0.0.1".to_owned(), port)
                .await
                .expect("robot connects to the broker");
        });

        let adapter = MqttConduitAdapter::connect(
            "127.0.0.1".to_owned(),
            port,
            robot_id,
            Capabilities::new(),
        )
        .expect("adapter connects to the broker");

        let states = adapter.subscribe_state();

        // The retained frontier reaches the adapter — the report a restarted fleet
        // reconciles from, no dispatch needed.
        let deadline = Instant::now() + Duration::from_secs(10);
        let state = loop {
            assert!(
                Instant::now() <= deadline,
                "no state carrying the recovery frontier arrived over MQTT"
            );
            if let Ok(state) = states.recv_timeout(Duration::from_millis(200))
                && state.executing_mission.is_some()
            {
                break state;
            }
        };
        assert_eq!(
            state.executing_task,
            Some(task_id),
            "the executing task survived the hop"
        );
        assert_eq!(
            state.executing_mission,
            Some(mission_id),
            "and the mission it belongs to"
        );
        assert_eq!(
            state.completed_tasks,
            vec![done_a, done_b],
            "and the finished-leg frontier a flat VDA5050 State cannot carry"
        );
    }

    /// Accepted dispatches advance the robot's recovery frontier over MQTT
    /// (ADR-051 D2): a second task in the same mission carries the first as a
    /// finished leg, so a reconnect after a restart re-announces exactly where the
    /// robot is — not just the current task but the progress behind it.
    #[test]
    fn dispatches_advance_the_recovery_frontier_over_mqtt() {
        let port = start_broker();
        let robot_id = Uuid::new_v4();
        let mission_id = Uuid::new_v4();

        let boot = tokio::runtime::Runtime::new().unwrap();
        boot.block_on(async {
            MqttConduitRobot::new(robot_id)
                .serve("127.0.0.1".to_owned(), port)
                .await
                .expect("robot connects to the broker");
        });

        let mut adapter = MqttConduitAdapter::connect(
            "127.0.0.1".to_owned(),
            port,
            robot_id,
            Capabilities::new(),
        )
        .expect("adapter connects to the broker");
        let states = adapter.subscribe_state();

        let first = Uuid::new_v4();
        let second = Uuid::new_v4();
        assert!(matches!(
            adapter
                .dispatch(&TaskSpec::new(first, "navigate").with_mission(mission_id))
                .unwrap(),
            AdapterAck::Accepted
        ));
        assert!(matches!(
            adapter
                .dispatch(&TaskSpec::new(second, "navigate").with_mission(mission_id))
                .unwrap(),
            AdapterAck::Accepted
        ));

        // The report for the second task carries the first as a finished leg.
        let deadline = Instant::now() + Duration::from_secs(10);
        let state = loop {
            assert!(
                Instant::now() <= deadline,
                "no state advancing the frontier to the second task arrived over MQTT"
            );
            if let Ok(state) = states.recv_timeout(Duration::from_millis(200))
                && state.executing_task == Some(second)
            {
                break state;
            }
        };
        assert_eq!(
            state.executing_mission,
            Some(mission_id),
            "the mission carried through"
        );
        assert_eq!(
            state.completed_tasks,
            vec![first],
            "the first task advanced to a finished leg of the frontier"
        );
    }

    /// A dispatch that arrives again for the task the robot is on is answered and
    /// left alone: the task is not listed as finished, nor started over.
    #[test]
    fn a_repeated_dispatch_does_not_finish_the_running_task_over_mqtt() {
        let port = start_broker();
        let robot_id = Uuid::new_v4();
        let mission_id = Uuid::new_v4();
        let boot = tokio::runtime::Runtime::new().unwrap();
        boot.block_on(async {
            MqttConduitRobot::new(robot_id)
                .serve("127.0.0.1".to_owned(), port)
                .await
                .expect("robot connects to the broker");
        });

        let mut adapter = MqttConduitAdapter::connect(
            "127.0.0.1".to_owned(),
            port,
            robot_id,
            Capabilities::new(),
        )
        .expect("adapter connects to the broker");
        let states = adapter.subscribe_state();

        let first = Uuid::new_v4();
        let second = Uuid::new_v4();
        for task in [first, first, second] {
            assert!(matches!(
                adapter
                    .dispatch(&TaskSpec::new(task, "navigate").with_mission(mission_id))
                    .unwrap(),
                AdapterAck::Accepted
            ));
        }

        let deadline = Instant::now() + Duration::from_secs(10);
        let state = loop {
            assert!(
                Instant::now() <= deadline,
                "no state for the second task arrived over MQTT"
            );
            if let Ok(state) = states.recv_timeout(Duration::from_millis(200))
                && state.executing_task == Some(second)
            {
                break state;
            }
        };
        assert_eq!(
            state.completed_tasks,
            vec![first],
            "the copy neither finished the first task nor took it up again"
        );
    }

    /// A copy of a task the frontier holds, running or finished, is told apart
    /// from new work; the same task in another mission is new work.
    #[test]
    fn the_frontier_knows_the_tasks_it_holds() {
        let mut frontier = Frontier::default();
        frontier.advance("t1".into(), "m1".into());
        frontier.advance("t2".into(), "m1".into());
        assert!(frontier.holds("t2", "m1"), "running");
        assert!(frontier.holds("t1", "m1"), "finished");
        assert!(!frontier.holds("t3", "m1"));
        assert!(!frontier.holds("t2", "m2"));
        assert!(!Frontier::default().holds("", ""), "idle holds nothing");
    }

    /// The dispatch fidelity (ADR-052 §4) rides MQTT intact: the mission grouping,
    /// the DAG dependencies (fan-in/out), the verbatim source and the external id all
    /// reach the robot over the wire, with the port's work and the typed target.
    #[test]
    fn dispatch_carries_full_mission_fidelity_over_mqtt() {
        let port = start_broker();
        let robot_id = Uuid::new_v4();

        let robot = MqttConduitRobot::new(robot_id);
        let mut dispatch_rx = robot.dispatch_receiver();
        let boot = tokio::runtime::Runtime::new().unwrap();
        boot.block_on(async {
            robot
                .serve("127.0.0.1".to_owned(), port)
                .await
                .expect("robot connects");
        });

        let mut adapter = MqttConduitAdapter::connect(
            "127.0.0.1".to_owned(),
            port,
            robot_id,
            Capabilities::new(),
        )
        .expect("adapter connects");

        let mission_id = Uuid::new_v4();
        let dep_a = Uuid::new_v4();
        let dep_b = Uuid::new_v4();
        let source = serde_json::json!({"mission": "verbatim", "steps": 2});
        let mut task = TaskSpec::new(Uuid::new_v4(), "navigate").with_mission(mission_id);
        task.depends_on = vec![dep_a, dep_b];
        task = task
            .with_mission_source(source.clone())
            .with_external_id("MES-4711")
            .with_target(TaskBinding::Port {
                equipment_id: Some("eq-7".to_owned()),
                port: "out-1".to_owned(),
            })
            .with_equipment(equipment::tests::step());
        adapter.dispatch(&task).expect("dispatch reaches the robot");

        let got = boot.block_on(async {
            tokio::time::timeout(Duration::from_secs(10), async {
                loop {
                    if let Some(req) = dispatch_rx.borrow_and_update().clone() {
                        return req;
                    }
                    dispatch_rx.changed().await.unwrap();
                }
            })
            .await
            .expect("the dispatch arrived over MQTT")
        });

        assert_eq!(got.mission_id, mission_id.to_string(), "mission grouping");
        assert_eq!(
            got.depends_on,
            vec![dep_a.to_string(), dep_b.to_string()],
            "the DAG dependencies (fan-in) — VDA5050's linear sequence cannot carry these"
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&got.mission_source).unwrap(),
            source,
            "the verbatim mission source"
        );
        assert_eq!(
            got.external_id, "MES-4711",
            "the upstream order identity — VDA5050 collapses the order wrapper"
        );
        assert_eq!(
            equipment_from_pb(got.equipment.as_ref().unwrap()),
            Ok(equipment::tests::step()),
            "the port's work with the protocol body the robot runs"
        );
        assert_eq!(
            target_from_pb(got.target.as_ref().unwrap()),
            task.target,
            "the typed target"
        );
    }

    /// The robot's rejection travels back over MQTT: a rejecting robot acks with
    /// `accepted = false` on the ack topic, and the adapter's `dispatch` returns
    /// [`AdapterAck::Rejected`] carrying the reason.
    #[test]
    fn dispatch_rejection_returns_over_mqtt() {
        let port = start_broker();
        let robot_id = Uuid::new_v4();

        let boot = tokio::runtime::Runtime::new().unwrap();
        boot.block_on(async {
            MqttConduitRobot::new(robot_id)
                .rejecting("busy: carrying a load")
                .serve("127.0.0.1".to_owned(), port)
                .await
                .expect("robot connects to the broker");
        });

        let mut adapter = MqttConduitAdapter::connect(
            "127.0.0.1".to_owned(),
            port,
            robot_id,
            Capabilities::new(),
        )
        .expect("adapter connects to the broker");

        let task = TaskSpec::new(Uuid::new_v4(), "navigate".to_string());
        match adapter.dispatch(&task).expect("the ack returns over MQTT") {
            AdapterAck::Rejected { reason } => {
                assert_eq!(
                    reason, "busy: carrying a load",
                    "the reason survived the hop"
                );
            }
            other => panic!("expected the robot's rejection, got {other:?}"),
        }
    }

    /// A robot whose simulated equipment behaves as `scenario`, and an adapter
    /// dialled to it. The robot also carries out tasks without a handshake in a
    /// moment, so a task at a port shows it waits for its handshake, not a drive.
    fn port_robot(
        scenario: EquipmentScenario,
    ) -> (tokio::runtime::Runtime, MqttConduitAdapter, Uuid) {
        let port = start_broker();
        let robot_id = Uuid::new_v4();
        let boot = tokio::runtime::Runtime::new().unwrap();
        boot.block_on(async {
            MqttConduitRobot::new(robot_id)
                .with_equipment(scenario)
                .driving(Duration::from_millis(20))
                .serve("127.0.0.1".to_owned(), port)
                .await
                .expect("robot connects");
        });
        let adapter = MqttConduitAdapter::connect(
            "127.0.0.1".to_owned(),
            port,
            robot_id,
            Capabilities::new(),
        )
        .expect("adapter connects");
        (boot, adapter, robot_id)
    }

    /// A task at a port that carries a protocol runs the robot's own handshake
    /// against the stand-in's simulated equipment, and its end rides the state
    /// topic like any completion: the task among the finished ones, and the load
    /// sensor reading the payload the robot took (ADR-085).
    #[test]
    fn a_handshake_at_a_port_runs_to_its_end_over_mqtt() {
        let (_boot, mut adapter, _) = port_robot(EquipmentScenario::Normal);
        let states = adapter.subscribe_state();
        let events = adapter.subscribe_events();
        let task_id = Uuid::new_v4();
        let task = TaskSpec::new(task_id, "pick")
            .with_mission(Uuid::new_v4())
            .with_equipment(equipment::tests::step());
        assert!(matches!(
            adapter.dispatch(&task).unwrap(),
            AdapterAck::Accepted
        ));

        let deadline = Instant::now() + Duration::from_secs(10);
        let done = loop {
            assert!(Instant::now() <= deadline, "the handshake never completed");
            if let Ok(state) = states.recv_timeout(Duration::from_millis(200))
                && state.completed_tasks.contains(&task_id)
            {
                break state;
            }
        };
        assert_eq!(done.executing_task, None);
        assert_eq!(done.load, Some(true), "the robot took the payload");
        assert!(events.try_recv().is_err(), "a completion sends no ending");
    }

    /// A handshake that fails ends the task with the structured failure the Fleet
    /// decides the payload's fate from, naming the branch by its key.
    #[test]
    fn a_failed_handshake_reports_why_over_mqtt() {
        use probe_fleet_interface::equipment::{
            HandshakeCause, HandshakeFailure, PayloadHolder, TransferPhase,
        };

        // The equipment raises its error once the robot is ready to receive.
        let (_boot, mut adapter, _) = port_robot(EquipmentScenario::ErrorAt(4));
        let events = adapter.subscribe_events();
        let task_id = Uuid::new_v4();
        let task = TaskSpec::new(task_id, "pick")
            .with_mission(Uuid::new_v4())
            .with_equipment(equipment::tests::step());
        assert!(matches!(
            adapter.dispatch(&task).unwrap(),
            AdapterAck::Accepted
        ));

        let ended = events
            .recv_timeout(Duration::from_secs(10))
            .expect("the failed handshake ends the task");
        let RobotTaskEvent::TaskFailed {
            task_id: failed,
            handshake,
            ..
        } = ended
        else {
            panic!("not a failure: {ended:?}");
        };
        assert_eq!(failed, task_id);
        assert_eq!(
            handshake,
            Some(HandshakeFailure {
                phase: TransferPhase::Before,
                stage: 4,
                branch: Some("transfer".to_owned()),
                cause: Some(HandshakeCause::Interlock),
                retries_used: 0,
                payload: PayloadHolder::Equipment,
            })
        );
    }

    /// A protocol the robot cannot run is refused with the dispatch, before the
    /// robot moves: here a radio port without an address.
    #[test]
    fn a_protocol_the_robot_cannot_run_is_refused_over_mqtt() {
        let (_boot, mut adapter, _) = port_robot(EquipmentScenario::Normal);
        let mut step = equipment::tests::step();
        step.comm_id = None;
        let task = TaskSpec::new(Uuid::new_v4(), "pick").with_equipment(step);
        let ack = adapter.dispatch(&task).unwrap();
        assert!(
            matches!(&ack, AdapterAck::Rejected { reason } if reason.contains("address")),
            "{ack:?}"
        );
    }

    /// A robot that carries tasks out completes one without a handshake after its
    /// drive, so a mission runs through to its picks and drops.
    #[test]
    fn a_driving_robot_completes_a_task_without_a_handshake_over_mqtt() {
        let port = start_broker();
        let robot_id = Uuid::new_v4();
        let boot = tokio::runtime::Runtime::new().unwrap();
        boot.block_on(async {
            MqttConduitRobot::new(robot_id)
                .driving(Duration::from_millis(100))
                .serve("127.0.0.1".to_owned(), port)
                .await
                .expect("robot connects");
        });
        let mut adapter = MqttConduitAdapter::connect(
            "127.0.0.1".to_owned(),
            port,
            robot_id,
            Capabilities::new(),
        )
        .expect("adapter connects");
        let states = adapter.subscribe_state();
        let task_id = Uuid::new_v4();
        let task = TaskSpec::new(task_id, "navigate").with_mission(Uuid::new_v4());
        assert!(matches!(
            adapter.dispatch(&task).unwrap(),
            AdapterAck::Accepted
        ));

        let deadline = Instant::now() + Duration::from_secs(10);
        let done = loop {
            assert!(Instant::now() <= deadline, "the drive never completed");
            if let Ok(state) = states.recv_timeout(Duration::from_millis(200))
                && state.completed_tasks.contains(&task_id)
            {
                break state;
            }
        };
        assert_eq!(done.executing_task, None);
        assert_eq!(done.load, None, "no port worked, no load sensor read");
    }
}

#[cfg(test)]
mod mqtt_mtls_tracer {
    //! The conduit MQTT transport with mTLS (ADR-052 §D6, ADR-041) and the broker
    //! keeping each robot to its own topics (ADR-053). A throwaway site PKI is
    //! issued with probe-tls's issuer, the embedded broker requires client
    //! certificates, each robot dials out with the certificate naming its tenant,
    //! and the fleet sits on the hub. Proves the round trip holds over mTLS and that
    //! a robot's certificate opens no topic of another robot.
    use super::test_broker::{BrokerTls, Seen, await_state, raw_client};
    use super::*;
    use std::time::Duration;

    use probe_tls::issue::{Issued, LeafKind, new_ca, new_leaf, new_robot_leaf};
    use probe_tls::{ClientTlsMaterial, rustls_client_config};

    /// A throwaway PKI for one test: the site CA and the broker's server leaf.
    /// Client leaves are issued from it as each test needs them.
    struct Pki {
        ca: Issued,
        server: Issued,
    }

    fn issue_pki() -> Pki {
        let ca = new_ca("conduit-mtls-test", 1).expect("CA issues");
        let server = new_leaf(
            &ca.cert_pem,
            &ca.key_pem,
            LeafKind::Server,
            &["127.0.0.1".to_owned(), "localhost".to_owned()],
            1,
        )
        .expect("server leaf issues");
        Pki { ca, server }
    }

    /// The rustls client config of a dialing party: verify the broker against the
    /// site CA and present `identity`, if any. Built the way the servers build
    /// theirs (probe-tls), so the tests exercise the real material path.
    fn client_config(pki: &Pki, identity: Option<&Issued>) -> Arc<rustls::ClientConfig> {
        let material = ClientTlsMaterial {
            ca_pem: pki.ca.cert_pem.clone().into_bytes(),
            identity: identity.map(|leaf| {
                (
                    leaf.cert_pem.clone().into_bytes(),
                    leaf.key_pem.clone().into_bytes(),
                )
            }),
        };
        rustls_client_config(&material).expect("client config builds")
    }

    /// The client config of `robot_id` holding its own certificate.
    fn robot_config(pki: &Pki, robot_id: Uuid) -> Arc<rustls::ClientConfig> {
        let leaf = new_robot_leaf(&pki.ca.cert_pem, &pki.ca.key_pem, &robot_id.to_string(), 1)
            .expect("robot leaf issues");
        client_config(pki, Some(&leaf))
    }

    /// The directory a test's broker reads its TLS material from, removed when the
    /// test ends. rumqttd opens the files again for every connection it accepts, so
    /// they have to stay for as long as the broker is dialed.
    struct PkiDir(std::path::PathBuf);

    impl Drop for PkiDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Start an embedded broker over mTLS: it presents the server leaf and requires
    /// a client certificate signed by the site CA.
    fn start_tls_broker(pki: &Pki, test: &str) -> (u16, ConduitHub, PkiDir) {
        let (tls, dir) = broker_tls(pki, test);
        let (port, hub) = test_broker::start(Some(&tls));
        (port, hub, dir)
    }

    /// The TLS material of an mTLS broker written to a directory of its own, with a
    /// robot's identity to dial it by.
    fn broker_tls(pki: &Pki, test: &str) -> (BrokerTls, PkiDir) {
        let dir = std::env::temp_dir().join(format!("conduit-mtls-{test}-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let probe = Uuid::new_v4();
        let tls = BrokerTls {
            ca: dir.join("ca.crt"),
            cert: dir.join("server.crt"),
            key: dir.join("server.key"),
            client: robot_config(pki, probe),
            client_tenant: tenant(probe),
        };
        std::fs::write(&tls.ca, &pki.ca.cert_pem).unwrap();
        std::fs::write(&tls.cert, &pki.server.cert_pem).unwrap();
        std::fs::write(&tls.key, &pki.server.key_pem).unwrap();
        (tls, PkiDir(dir))
    }

    /// An mTLS broker is not taken to be up on a port another broker holds, as
    /// another test process's may hold a port this one picked and let go: the hub
    /// would be linked to a broker no client of the test reaches.
    #[test]
    fn an_mtls_broker_is_not_taken_up_on_a_port_another_broker_holds() {
        let pki = issue_pki();
        let (tls, _dir) = broker_tls(&pki, "held-port");
        let (held, _other) = test_broker::start(None);
        assert!(
            test_broker::start_on(held, Some(&tls)).is_none(),
            "a port the other broker holds is not this broker's"
        );
    }

    /// Brings `robot` up over mTLS with `tls`. The runtime drives the robot's react
    /// loop, so it has to outlive the test body.
    fn robot_up(
        robot: MqttConduitRobot,
        port: u16,
        tls: Arc<rustls::ClientConfig>,
    ) -> tokio::runtime::Runtime {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime
            .block_on(robot.serve_mtls("127.0.0.1".to_owned(), port, tls))
            .expect("robot connects over mTLS");
        runtime
    }

    /// Fails the test unless the first thing the broker does is end the connection.
    fn await_closed(seen: &mpsc::Receiver<Seen>, what: &str) {
        let answer = seen
            .recv_timeout(Duration::from_secs(5))
            .unwrap_or_else(|_| panic!("{what}: the broker kept the connection open"));
        assert!(
            matches!(answer, Seen::Closed),
            "{what}: the broker answered {answer:?} instead of closing"
        );
    }

    /// The full-fidelity round-trip holds over mTLS: the robot presents its own
    /// certificate, the fleet sits on the hub, and the executing task survives the
    /// hop — transport security does not change the contract, only secures the wire.
    #[test]
    fn executing_task_round_trips_over_mtls() {
        let pki = issue_pki();
        let (port, hub, _pki_dir) = start_tls_broker(&pki, "ok");
        let robot_id = Uuid::new_v4();
        let _robot = robot_up(
            MqttConduitRobot::new(robot_id),
            port,
            robot_config(&pki, robot_id),
        );

        let mut adapter = hub.adapter(robot_id, Capabilities::new()).unwrap();
        let states = adapter.subscribe_state();

        let task_id = Uuid::new_v4();
        assert!(matches!(
            adapter
                .dispatch(&TaskSpec::new(task_id, "navigate"))
                .unwrap(),
            AdapterAck::Accepted
        ));
        await_state(&states, "carrying the executing task over mTLS", |s| {
            s.executing_task == Some(task_id)
        });
    }

    /// mTLS is enforced, not decorative: a client that verifies the broker but
    /// presents no certificate of its own is refused at the handshake, so
    /// `connect_mtls` fails rather than silently attaching.
    #[test]
    fn broker_rejects_a_client_without_a_certificate() {
        let pki = issue_pki();
        let (port, _hub, _pki_dir) = start_tls_broker(&pki, "anonymous");

        let result = MqttConduitAdapter::connect_mtls(
            "127.0.0.1".to_owned(),
            port,
            Uuid::new_v4(),
            Capabilities::new(),
            client_config(&pki, None),
        );
        assert!(
            result.is_err(),
            "a client without a certificate must be refused by the mTLS broker"
        );
    }

    /// A CA signature alone says only "one of ours". The certificate every site
    /// service shares names no robot, so the broker has no topics to give it.
    #[test]
    fn a_certificate_that_names_no_robot_is_refused() {
        let pki = issue_pki();
        let (port, _hub, _pki_dir) = start_tls_broker(&pki, "shared");
        let shared = new_leaf(&pki.ca.cert_pem, &pki.ca.key_pem, LeafKind::Client, &[], 1)
            .expect("client leaf issues");

        let runtime = tokio::runtime::Runtime::new().unwrap();
        let served = runtime.block_on(MqttConduitRobot::new(Uuid::new_v4()).serve_mtls(
            "127.0.0.1".to_owned(),
            port,
            client_config(&pki, Some(&shared)),
        ));
        assert!(
            served.is_err(),
            "the shared client certificate must not open a robot's channel"
        );
    }

    #[test]
    fn a_robot_cannot_read_another_robots_commands() {
        let pki = issue_pki();
        let (port, hub, _pki_dir) = start_tls_broker(&pki, "read");
        let owner = Uuid::new_v4();
        let intruder = Uuid::new_v4();
        let _robot = robot_up(
            MqttConduitRobot::new(owner),
            port,
            robot_config(&pki, owner),
        );
        let mut adapter = hub.adapter(owner, Capabilities::new()).unwrap();

        let (spy, seen) = raw_client("spy", port, Some(robot_config(&pki, intruder)));
        spy.subscribe(cmd_topic(owner), QoS::AtLeastOnce).unwrap();
        await_closed(&seen, "subscribing to another robot's command topic");

        // The owner is untouched by the intruder's attempt.
        assert!(matches!(
            adapter
                .dispatch(&TaskSpec::new(Uuid::new_v4(), "navigate"))
                .unwrap(),
            AdapterAck::Accepted
        ));
    }

    #[test]
    fn a_robot_cannot_forge_another_robots_state() {
        let pki = issue_pki();
        let (port, hub, _pki_dir) = start_tls_broker(&pki, "forge");
        let victim = Uuid::new_v4();
        let intruder = Uuid::new_v4();
        let adapter = hub.adapter(victim, Capabilities::new()).unwrap();
        let states = adapter.subscribe_state();

        let (client, seen) = raw_client("forger", port, Some(robot_config(&pki, intruder)));
        let forged = pb::RobotState {
            robot_id: victim.to_string(),
            executing_task: Uuid::new_v4().to_string(),
            ..Default::default()
        };
        client
            .publish(
                state_topic(victim),
                QoS::AtLeastOnce,
                true,
                forged.encode_to_vec(),
            )
            .unwrap();
        await_closed(&seen, "publishing another robot's state");

        assert!(
            states.recv_timeout(Duration::from_millis(300)).is_err(),
            "nothing reached the victim's adapter"
        );
    }

    #[test]
    fn a_robot_cannot_subscribe_outside_its_tenant() {
        let pki = issue_pki();
        let (port, _hub, _pki_dir) = start_tls_broker(&pki, "wide");

        let (wide, seen) = raw_client("wide", port, Some(robot_config(&pki, Uuid::new_v4())));
        wide.subscribe("#", QoS::AtLeastOnce).unwrap();
        await_closed(&seen, "subscribing to every topic");
    }

    /// A fleet that dials the broker is one more client to it, held to whatever the
    /// broker's rule gives its certificate. Against this broker that is one robot's
    /// tenant, which is why a fleet embedding the broker sits on the hub instead.
    #[test]
    fn a_dialing_adapter_reaches_the_robot_whose_tenant_its_certificate_names() {
        let pki = issue_pki();
        let (port, _hub, _pki_dir) = start_tls_broker(&pki, "dialing");
        let robot_id = Uuid::new_v4();
        let _robot = robot_up(
            MqttConduitRobot::new(robot_id),
            port,
            robot_config(&pki, robot_id),
        );

        let mut adapter = MqttConduitAdapter::connect_mtls(
            "127.0.0.1".to_owned(),
            port,
            robot_id,
            Capabilities::new(),
            robot_config(&pki, robot_id),
        )
        .expect("adapter connects over mTLS");
        let states = adapter.subscribe_state();

        let task_id = Uuid::new_v4();
        assert!(matches!(
            adapter
                .dispatch(&TaskSpec::new(task_id, "navigate"))
                .unwrap(),
            AdapterAck::Accepted
        ));
        await_state(&states, "carrying the executing task over mTLS", |s| {
            s.executing_task == Some(task_id)
        });
    }
}

#[cfg(test)]
mod interrupt_tracer {
    //! Interrupts reach a conduit robot and come back answered on every transport,
    //! and a task an interrupt ends reaches the fleet as a task event.
    use super::test_broker::{self, await_state};
    use super::*;
    use probe_fleet_interface::state::RobotFaultState;
    use std::time::{Duration, Instant};

    /// Waits for the next task event, failing the test after 10 s.
    fn await_event(events: &mpsc::Receiver<RobotTaskEvent>, what: &str) -> RobotTaskEvent {
        events
            .recv_timeout(Duration::from_secs(10))
            .unwrap_or_else(|_| panic!("no task event {what} arrived"))
    }

    fn assert_failed(event: &RobotTaskEvent, task: Uuid, why: &str) {
        match event {
            RobotTaskEvent::TaskFailed { task_id, error, .. } => {
                assert_eq!(*task_id, task);
                assert_eq!(error, why);
            }
            other => panic!("expected the task to end with {why}, got {other:?}"),
        }
    }

    fn dispatch(
        adapter: &mut dyn FleetInterfacePort,
        states: &mpsc::Receiver<RobotStateUpdated>,
    ) -> Uuid {
        let task = Uuid::new_v4();
        assert_eq!(
            adapter.dispatch(&TaskSpec::new(task, "navigate")).unwrap(),
            AdapterAck::Accepted
        );
        await_state(states, "naming the dispatched task", |s| {
            s.executing_task == Some(task)
        });
        task
    }

    /// The interrupt contract against one adapter whose robot takes everything:
    /// Pause holds and Resume releases, a cancel drops the task it names, an
    /// emergency stop drops any task and latches the stop.
    fn exercise(adapter: &mut dyn FleetInterfacePort) {
        let states = adapter.subscribe_state();
        let events = adapter.subscribe_events();

        assert_eq!(
            adapter.interrupt(&Interrupt::Pause).unwrap(),
            AdapterAck::Accepted
        );
        await_state(&states, "held by the pause", |s| s.paused);
        assert_eq!(
            adapter.interrupt(&Interrupt::Resume).unwrap(),
            AdapterAck::Accepted
        );
        await_state(&states, "released by the resume", |s| !s.paused);

        let task = dispatch(adapter, &states);
        assert_eq!(
            adapter
                .interrupt(&Interrupt::CancelTask { task_id: task })
                .unwrap(),
            AdapterAck::Accepted
        );
        assert_failed(&await_event(&events, "for the cancel"), task, "cancelled");
        await_state(&states, "back to idle", |s| s.executing_task.is_none());

        // A task the robot is not on is already gone: taken, and nothing ends.
        assert_eq!(
            adapter
                .interrupt(&Interrupt::CancelTask {
                    task_id: Uuid::new_v4()
                })
                .unwrap(),
            AdapterAck::Accepted
        );
        assert!(events.recv_timeout(Duration::from_millis(300)).is_err());

        let task = dispatch(adapter, &states);
        assert_eq!(
            adapter.interrupt(&Interrupt::EmergencyStop).unwrap(),
            AdapterAck::Accepted
        );
        assert_failed(
            &await_event(&events, "for the stop"),
            task,
            "emergency_stop",
        );
        await_state(&states, "stopped", |s| {
            s.fault == RobotFaultState::EmergencyStop && s.executing_task.is_none()
        });
    }

    #[test]
    fn interrupts_round_trip_over_mqtt() {
        let port = test_broker::start(None).0;
        let robot_id = Uuid::new_v4();
        let boot = tokio::runtime::Runtime::new().unwrap();
        boot.block_on(MqttConduitRobot::new(robot_id).serve("127.0.0.1".to_owned(), port))
            .unwrap();
        let mut adapter = MqttConduitAdapter::connect(
            "127.0.0.1".to_owned(),
            port,
            robot_id,
            Capabilities::new(),
        )
        .unwrap();
        exercise(&mut adapter);
    }

    #[test]
    fn interrupts_round_trip_through_the_hub() {
        let (port, hub) = test_broker::start(None);
        let robot_id = Uuid::new_v4();
        let boot = tokio::runtime::Runtime::new().unwrap();
        boot.block_on(MqttConduitRobot::new(robot_id).serve("127.0.0.1".to_owned(), port))
            .unwrap();
        let mut adapter = hub.adapter(robot_id, Capabilities::new()).unwrap();
        exercise(&mut adapter);
    }

    /// A robot that will not take an interrupt says so, and the adapter does not
    /// claim otherwise.
    #[test]
    fn a_refused_interrupt_comes_back_rejected() {
        let (port, hub) = test_broker::start(None);
        let robot_id = Uuid::new_v4();
        let boot = tokio::runtime::Runtime::new().unwrap();
        boot.block_on(
            MqttConduitRobot::new(robot_id)
                .refusing_interrupts("held by an operator")
                .serve("127.0.0.1".to_owned(), port),
        )
        .unwrap();
        let mut adapter = hub.adapter(robot_id, Capabilities::new()).unwrap();
        assert_eq!(
            adapter.interrupt(&Interrupt::Pause).unwrap(),
            AdapterAck::Rejected {
                reason: "held by an operator".to_owned()
            }
        );
    }

    /// An interrupt no robot answers is an error within the reply bound, not an
    /// acknowledgment.
    #[test]
    fn an_interrupt_nobody_answers_is_not_delivered() {
        let (_port, hub) = test_broker::start(None);
        let mut adapter = hub.adapter(Uuid::new_v4(), Capabilities::new()).unwrap();
        let started = Instant::now();
        assert!(matches!(
            adapter.interrupt(&Interrupt::EmergencyStop),
            Err(AdapterError::NotConnected(_))
        ));
        assert!(started.elapsed() < INTERRUPT_ACK_TIMEOUT + Duration::from_secs(2));
    }

    /// A kind the robot does not know is refused, so a newer fleet learns it was
    /// not carried out.
    #[test]
    fn an_unknown_interrupt_kind_is_refused() {
        let mut live = Live::default();
        for kind in [0, 99] {
            let req = pb::InterruptRequest {
                request_id: Uuid::new_v4().to_string(),
                kind,
                ..Default::default()
            };
            assert!(live.interrupt(&req).is_err(), "kind {kind}");
        }
        assert!(!live.paused);
    }

    /// The stand-in drives no route, so it holds the window it was dispatched
    /// with and the cap it was set, and says them back: a release only grows it,
    /// a cap goes only by a higher number, one for another task or try is
    /// refused, and both end with the task.
    #[test]
    fn a_release_and_a_speed_cap_are_held_and_said_back_until_the_task_ends() {
        let task = Uuid::new_v4().to_string();
        let mut live = Live::default();
        live.frontier
            .advance(task.clone(), Uuid::new_v4().to_string());
        live.attempt = 1;
        live.take_up(None, Some(0));
        let taken = TakenRoute::of(&pb::DispatchRequest {
            task_id: task.clone(),
            attempt: 1,
            route: ["A", "B", "C", "D", "E"].map(str::to_owned).to_vec(),
            ..Default::default()
        });
        let route_hash = taken.route.hash.clone();
        live.route = Some(taken);
        let robot = Uuid::new_v4();
        let said = |live: &mut Live| {
            let report = live.report(robot, (0.0, 0.0, 0.0));
            (report.release, report.speed_cap)
        };
        let release = |revision, released_until| pb::InterruptRequest {
            kind: pb::InterruptKind::Release.into(),
            task_id: task.clone(),
            attempt: 1,
            revision,
            released_until,
            route_hash: route_hash.clone(),
            ..Default::default()
        };
        let cap = |revision, speed_cap_mmps| pb::InterruptRequest {
            kind: pb::InterruptKind::SpeedCap.into(),
            task_id: task.clone(),
            attempt: 1,
            revision,
            speed_cap_mmps,
            ..Default::default()
        };

        let held_until = |revision, until| {
            Some(pb::ReleaseHeld {
                revision,
                until,
                beyond_mm: 0,
            })
        };
        assert_eq!(said(&mut live), (held_until(0, 0), None), "as dispatched");
        assert!(live.interrupt(&release(1, 2)).is_ok());
        assert_eq!(said(&mut live).0, held_until(1, 2));
        assert!(live.interrupt(&release(2, 1)).is_ok());
        assert_eq!(said(&mut live).0, held_until(1, 2), "never taken back");
        // Further is taken whatever its number: the fleet may number from a stale
        // reading.
        assert!(live.interrupt(&release(1, 3)).is_ok());
        assert_eq!(said(&mut live).0, held_until(1, 3));
        // A stop between nodes is not one this robot makes.
        let mut between = release(4, 4);
        between.released_beyond_mm = 300;
        assert!(live.interrupt(&between).is_err());
        assert_eq!(said(&mut live).0, held_until(1, 3));

        assert!(live.interrupt(&cap(1, Some(600))).is_ok());
        let held = |revision, speed_mmps| {
            Some(pb::SpeedCapHeld {
                revision,
                speed_mmps,
            })
        };
        assert_eq!(said(&mut live).1, held(1, Some(600)));
        assert!(live.interrupt(&cap(1, Some(300))).is_ok());
        assert_eq!(said(&mut live).1, held(1, Some(600)), "a number not above");
        assert!(live.interrupt(&cap(2, None)).is_ok());
        assert_eq!(said(&mut live).1, held(2, None), "lifted, and said so");

        let mut other_try = release(3, 3);
        other_try.attempt = 2;
        assert!(live.interrupt(&other_try).is_err());
        let mut other_task = cap(3, None);
        other_task.task_id = Uuid::new_v4().to_string();
        assert!(live.interrupt(&other_task).is_err());

        assert!(matches!(live.complete(), Ended::Completed));
        assert_eq!(said(&mut live), (None, None), "ends with the task");
    }

    /// A dispatch of `task` on its second try, along `route`, planned on a layout
    /// and starting on a link.
    fn routed_dispatch(task: &str, mission: &str, route: &[&str]) -> pb::DispatchRequest {
        pb::DispatchRequest {
            task_id: task.to_owned(),
            mission_id: mission.to_owned(),
            attempt: 2,
            route: route.iter().map(|n| (*n).to_owned()).collect(),
            layout: Some(pb::LayoutRef {
                map: "plant".into(),
                hash: "ab12".into(),
            }),
            starts_on_link: true,
            released_until: Some(1),
            ..Default::default()
        }
    }

    /// A stand-in of the contract that took `sent`.
    fn on_dispatch(sent: &pb::DispatchRequest) -> Live {
        let mut live = Live {
            announces: true,
            ..Live::default()
        };
        live.frontier
            .advance(sent.task_id.clone(), sent.mission_id.clone());
        live.attempt = sent.attempt;
        live.take_up(None, sent.released_until);
        live.route = Some(TakenRoute::of(sent));
        live
    }

    /// The stand-in keeps the route of the dispatch it took, as a robot does: it
    /// says it in every frame while it is on that task and none otherwise, gives
    /// the nodes when asked, and tells the same task sent with another route from
    /// a copy. One that announces no boot says nothing of its route.
    #[test]
    fn the_route_taken_is_held_said_and_told_from_another() {
        let robot = Uuid::new_v4();
        let task = Uuid::new_v4().to_string();
        let mission = Uuid::new_v4().to_string();
        let said = |live: &mut Live| live.report(robot, (0.0, 0.0, 0.0)).held_route;
        let mut idle = Live::default();
        assert_eq!(said(&mut idle), None, "a robot of no contract says nothing");
        idle.announces = true;
        assert_eq!(said(&mut idle), Some(pb::HeldRouteReport { route: None }));
        assert_eq!(idle.route_report(), pb::RouteReport::default());

        let sent = routed_dispatch(&task, &mission, &["A", "B", "C"]);
        assert!(!idle.route_differs(&sent), "nothing held to differ from");
        let mut live = on_dispatch(&sent);
        let held = pb::HeldRoute {
            attempt: 2,
            hash: probe_fleet_interface::route_hash(
                sent.layout.as_ref().and_then(layout_from_pb).as_ref(),
                true,
                false,
                &sent.route,
            ),
            layout: sent.layout.clone(),
            starts_on_link: true,
            rejoin: false,
        };
        assert_eq!(
            said(&mut live),
            Some(pb::HeldRouteReport {
                route: Some(held.clone())
            }),
            "every frame names the route taken"
        );
        assert_eq!(
            live.route_report(),
            pb::RouteReport {
                task_id: task.clone(),
                route: Some(held),
                nodes: sent.route.clone(),
            },
            "asked, it gives the nodes"
        );

        assert!(!live.route_differs(&sent), "a copy of the dispatch held");
        let other_nodes = routed_dispatch(&task, &mission, &["A", "D", "C"]);
        assert!(live.route_differs(&other_nodes));
        let mut other_start = sent.clone();
        other_start.starts_on_link = false;
        assert!(live.route_differs(&other_start), "the same nodes");
        let other_task = routed_dispatch(&Uuid::new_v4().to_string(), &mission, &["A", "D"]);
        assert!(!live.route_differs(&other_task), "only the task under way");

        assert!(matches!(live.complete(), Ended::Completed));
        assert_eq!(
            said(&mut live),
            Some(pb::HeldRouteReport { route: None }),
            "the task over, it holds none"
        );
        assert_eq!(live.route_report(), pb::RouteReport::default());
    }

    /// A stand-in seeded on a task, with no dispatch taken for it, says nothing
    /// of its route: it was given none to say. Once it takes a dispatch it says
    /// its route as a robot does, and that it holds none when the task is over.
    #[test]
    fn a_stand_in_seeded_on_a_task_says_no_route_until_it_takes_a_dispatch() {
        let robot = Uuid::new_v4();
        let said = |live: &mut Live| live.report(robot, (0.0, 0.0, 0.0)).held_route;
        let mut live = Live {
            announces: true,
            ..Live::default()
        };
        live.frontier
            .advance(Uuid::new_v4().to_string(), Uuid::new_v4().to_string());
        assert_eq!(said(&mut live), None, "seeded: it does not say");

        let task = Uuid::new_v4().to_string();
        let sent = routed_dispatch(&task, &live.frontier.executing_mission.clone(), &["A", "B"]);
        live.frontier
            .advance(sent.task_id.clone(), sent.mission_id.clone());
        live.route = Some(TakenRoute::of(&sent));
        assert!(
            said(&mut live).is_some_and(|said| said.route.is_some()),
            "on a dispatch it took"
        );
        assert!(matches!(live.complete(), Ended::Completed));
        assert_eq!(said(&mut live), Some(pb::HeldRouteReport { route: None }));
    }

    /// A release that names another route than the one held, or none, is taken
    /// without a word and moves nothing, as a robot drops it: the frame still
    /// says the release held, so the fleet sends its own again.
    #[test]
    fn a_release_naming_another_route_is_dropped_without_a_word() {
        let robot = Uuid::new_v4();
        let task = Uuid::new_v4().to_string();
        let sent = routed_dispatch(&task, &Uuid::new_v4().to_string(), &["A", "B", "C"]);
        let mut live = on_dispatch(&sent);
        let name = hash_of(&sent);
        let release = |route_hash: &str| pb::InterruptRequest {
            kind: pb::InterruptKind::Release.into(),
            task_id: task.clone(),
            attempt: 2,
            revision: 1,
            released_until: 2,
            route_hash: route_hash.to_owned(),
            ..Default::default()
        };
        let until = |live: &mut Live| live.report(robot, (0.0, 0.0, 0.0)).release.map(|r| r.until);
        assert!(live.interrupt(&release("")).is_ok(), "names no route");
        assert!(live.interrupt(&release("0123456789abcdef")).is_ok());
        assert_eq!(until(&mut live), Some(1), "neither moved the release");
        assert!(live.interrupt(&release(&name)).is_ok());
        assert_eq!(until(&mut live), Some(2));
    }

    /// A release past the last node of the route held is refused and moves
    /// nothing, as a robot refuses it, so a wrong release of the fleet is seen.
    #[test]
    fn a_release_past_the_last_node_of_the_route_is_refused() {
        let robot = Uuid::new_v4();
        let task = Uuid::new_v4().to_string();
        let sent = routed_dispatch(&task, &Uuid::new_v4().to_string(), &["A", "B", "C"]);
        let mut live = on_dispatch(&sent);
        let release = |revision, released_until| pb::InterruptRequest {
            kind: pb::InterruptKind::Release.into(),
            task_id: task.clone(),
            attempt: 2,
            revision,
            released_until,
            route_hash: hash_of(&sent),
            ..Default::default()
        };
        let until = |live: &mut Live| live.report(robot, (0.0, 0.0, 0.0)).release.map(|r| r.until);
        assert_eq!(until(&mut live), Some(1));
        assert!(
            live.interrupt(&release(1, 3)).is_err(),
            "past the last node"
        );
        assert_eq!(
            until(&mut live),
            Some(1),
            "the refused release moved nothing"
        );
        assert!(
            live.interrupt(&release(2, 2)).is_ok(),
            "the last node itself"
        );
        assert_eq!(until(&mut live), Some(2));
    }
}

#[cfg(test)]
mod handover_tracer {
    //! The handover on every transport: the robot announces its boot, takes the
    //! fleet's handover for that boot and reports it back, refuses a dispatch
    //! planned on another layout, and gives back the attempt of the dispatch it
    //! ends. See ADR-088.
    use super::test_broker::{self, await_state};
    use super::*;
    use probe_fleet_interface::{InitRobot, LAYOUT_MISMATCH, LayoutRef};
    use std::time::{Duration, Instant};

    fn layout(hash: &str) -> LayoutRef {
        LayoutRef {
            map: "F1".into(),
            hash: hash.into(),
        }
    }

    fn handover(robot_id: Uuid, boot_id: &str) -> InitRobot {
        InitRobot {
            robot_id,
            boot_id: boot_id.into(),
            fleet_epoch: "epoch-1".into(),
            reclaim: Vec::new(),
            layout_current: None,
            layout_next: None,
            emergency_stop: false,
            paused: false,
            fleet_clock_ms: 0,
            not_ready: Vec::new(),
            layout_generation: 0,
            robot_settings: None,
            robot_settings_generation: 0,
            robot_settings_hash: String::new(),
        }
    }

    /// The handover contract against one adapter whose robot has layout `on`
    /// switched on and boots as `boot_id`.
    fn exercise(adapter: &mut dyn FleetInterfacePort, boot_id: &str) {
        let robot_id = adapter.robot_id();
        let states = adapter.subscribe_state();
        let events = adapter.subscribe_events();
        let announcements = adapter
            .subscribe_announce()
            .expect("a conduit robot announces itself");
        let announce = announcements
            .recv_timeout(Duration::from_secs(10))
            .expect("the robot's announcement");
        assert_eq!(announce.robot_id, robot_id);
        assert_eq!(announce.boot_id, boot_id);
        assert_eq!(announce.contract_version, CONTRACT_VERSION);
        await_state(&states, "reporting its boot and clock", |s| {
            s.handover.boot_id.as_deref() == Some(boot_id) && s.handover.wall_clock_ms.is_some()
        });

        // A handover for another boot is an old one: the robot does not take it.
        let _ = adapter.init(&handover(robot_id, "an-earlier-boot"));
        let until = Instant::now() + Duration::from_millis(300);
        while let Some(left) = until.checked_duration_since(Instant::now()) {
            if let Ok(state) = states.recv_timeout(left) {
                assert_ne!(
                    state.handover.handover_boot_id.as_deref(),
                    Some("an-earlier-boot")
                );
            }
        }
        assert_eq!(
            adapter.init(&handover(robot_id, boot_id)).unwrap(),
            AdapterAck::Accepted
        );
        await_state(&states, "with this boot handed over", |s| {
            s.handover.handover_boot_id.as_deref() == Some(boot_id)
        });

        let elsewhere =
            TaskSpec::new(Uuid::new_v4(), "navigate").with_route(vec!["A".into()], layout("other"));
        assert_eq!(
            adapter.dispatch(&elsewhere).unwrap(),
            AdapterAck::Rejected {
                reason: LAYOUT_MISMATCH.to_owned()
            }
        );

        let task_id = Uuid::new_v4();
        let task = TaskSpec::new(task_id, "navigate")
            .with_attempt(3)
            .with_route(vec!["A".into()], layout("on"));
        assert_eq!(adapter.dispatch(&task).unwrap(), AdapterAck::Accepted);
        await_state(&states, "naming the dispatched task", |s| {
            s.executing_task == Some(task_id)
        });
        assert_eq!(
            adapter
                .interrupt(&Interrupt::CancelTask { task_id })
                .unwrap(),
            AdapterAck::Accepted
        );
        match events.recv_timeout(Duration::from_secs(10)) {
            Ok(RobotTaskEvent::TaskFailed { attempt, .. }) => assert_eq!(attempt, 3),
            other => panic!("expected the cancelled task's ending, got {other:?}"),
        }
    }

    #[test]
    fn the_handover_round_trips_over_mqtt() {
        let port = test_broker::start(None).0;
        let robot_id = Uuid::new_v4();
        let robot = MqttConduitRobot::new(robot_id).with_layout(&layout("on"));
        let boot_id = robot.boot_id().to_owned();
        let boot = tokio::runtime::Runtime::new().unwrap();
        boot.block_on(robot.serve("127.0.0.1".to_owned(), port))
            .unwrap();
        let mut adapter = MqttConduitAdapter::connect(
            "127.0.0.1".to_owned(),
            port,
            robot_id,
            Capabilities::new(),
        )
        .unwrap();
        exercise(&mut adapter, &boot_id);
    }

    #[test]
    fn the_handover_round_trips_through_the_hub() {
        let (port, hub) = test_broker::start(None);
        let robot_id = Uuid::new_v4();
        let robot = MqttConduitRobot::new(robot_id).with_layout(&layout("on"));
        let boot_id = robot.boot_id().to_owned();
        let boot = tokio::runtime::Runtime::new().unwrap();
        boot.block_on(robot.serve("127.0.0.1".to_owned(), port))
            .unwrap();
        let mut adapter = hub.adapter(robot_id, Capabilities::new()).unwrap();
        exercise(&mut adapter, &boot_id);
    }

    /// A sync reaches the robot as the fleet sent it, its bundle notice, fleet
    /// run and generation whole. Which syncs a robot takes is `SyncOrder`'s rule,
    /// proven where it lives; the wire only has to carry the sync intact.
    fn exercise_sync(
        adapter: &mut dyn FleetInterfacePort,
        seen: &watch::Receiver<Vec<probe_fleet_interface::SyncRobot>>,
    ) {
        use probe_fleet_interface::{BundleNotice, SyncRobot, SyncScope};
        let sync = SyncRobot {
            robot_id: adapter.robot_id(),
            hash: "h3".into(),
            scope: SyncScope::Layout {
                current: Some(BundleNotice {
                    kind: "layout".into(),
                    map: "F1".into(),
                    hash: "abc".into(),
                    size: 4096,
                    url: "https://fleet/bundles/abc".into(),
                }),
                next: None,
            },
            fleet_epoch: "epoch-1".into(),
            generation: 3,
        };
        let _ = adapter.sync(&sync);
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(read) = seen.borrow().first() {
                assert_eq!(*read, sync);
                return;
            }
            assert!(Instant::now() < until, "the robot never saw the sync");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn a_sync_crosses_the_wire_over_mqtt() {
        let port = test_broker::start(None).0;
        let robot_id = Uuid::new_v4();
        let robot = MqttConduitRobot::new(robot_id);
        let seen = robot.sync_receiver();
        let boot = tokio::runtime::Runtime::new().unwrap();
        boot.block_on(robot.serve("127.0.0.1".to_owned(), port))
            .unwrap();
        let mut adapter = MqttConduitAdapter::connect(
            "127.0.0.1".to_owned(),
            port,
            robot_id,
            Capabilities::new(),
        )
        .unwrap();
        exercise_sync(&mut adapter, &seen);
    }

    #[test]
    fn a_sync_crosses_the_wire_through_the_hub() {
        let (port, hub) = test_broker::start(None);
        let robot_id = Uuid::new_v4();
        let robot = MqttConduitRobot::new(robot_id);
        let seen = robot.sync_receiver();
        let boot = tokio::runtime::Runtime::new().unwrap();
        boot.block_on(robot.serve("127.0.0.1".to_owned(), port))
            .unwrap();
        let mut adapter = hub.adapter(robot_id, Capabilities::new()).unwrap();
        exercise_sync(&mut adapter, &seen);
    }

    /// The robot announces again each time it connects, with the same boot: a
    /// fleet that comes back finds it and hands it over again.
    #[test]
    fn a_robot_announces_again_when_it_reconnects() {
        let (port, hub) = test_broker::start(None);
        let robot_id = Uuid::new_v4();
        let robot = MqttConduitRobot::new(robot_id);
        let boot_id = robot.boot_id().to_owned();
        let boot = tokio::runtime::Runtime::new().unwrap();
        boot.block_on(robot.serve("127.0.0.1".to_owned(), port))
            .unwrap();
        let first = hub.adapter(robot_id, Capabilities::new()).unwrap();
        let heard = first.subscribe_announce().unwrap();
        assert_eq!(
            heard.recv_timeout(Duration::from_secs(10)).unwrap().boot_id,
            boot_id
        );
        drop(first);
        // A fleet that opens the channel again gets the retained announcement.
        let again = hub.adapter(robot_id, Capabilities::new()).unwrap();
        let heard = again.subscribe_announce().unwrap();
        assert_eq!(
            heard.recv_timeout(Duration::from_secs(10)).unwrap().boot_id,
            boot_id
        );
    }
}
