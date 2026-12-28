//! Runs at equipment that trades no signals, under the standard protocol for it.
//!
//! The robot here is scripted: a drive is done a cycle after it is ordered, and the
//! transfer device a few cycles after it runs, moving the payload on its way unless
//! a test says otherwise. No PIO sample ever arrives.

use probe_fleet_interface::equipment::TransferDirection;
use probe_world::protocol::{ProtocolBody, Signal};

use super::{TICK_MS, equipment_step, pinned};
use crate::convert::ConvertError;
use crate::dispatch;
use crate::executor::{
    ActionFailure, Cause, DriveTo, Event, Executor, Failure, Inputs, Mode, Outputs, Phase,
    Progress, Report, TransferCommand,
};
use crate::plan::{Direction, Plan, StepAction};

/// How long the scripted transfer device runs, in ms.
const TRANSFER_MS: u64 = 200;
/// Longer than any run here may take, in ms.
const LIMIT_MS: u64 = 1_000_000;

/// The standard transfer without signals, as the Solution seeds it.
pub(super) fn signal_less_body() -> ProtocolBody {
    const SEED: &str = probe_world::seeded::SOLUTION_MIGRATIONS;
    probe_world::protocol::seeded_body(SEED, "Probe standard signal-less transfer").unwrap()
}

fn plan(direction: TransferDirection, retries: u8) -> Plan {
    let mut step = equipment_step(Some(pinned(signal_less_body(), "NONE")), direction);
    step.retries = retries;
    dispatch::plan_for(&step).unwrap().unwrap()
}

/// How the scripted robot answers.
#[derive(Debug, Clone, Copy)]
struct Script {
    /// The robot's load sensor; `None` for a robot without one.
    sensor: bool,
    /// How the drive into the dock ends, the first time.
    dock: Progress,
    /// How the transfer device ends.
    transfer: Progress,
    /// The transfer device moves the payload.
    moves: bool,
}

impl Default for Script {
    fn default() -> Self {
        Self {
            sensor: true,
            dock: Progress::Done,
            transfer: Progress::Done,
            moves: true,
        }
    }
}

/// A finished run: how it ended, the outputs of every cycle and the events.
struct Run {
    ended: Option<Result<(), Failure>>,
    outputs: Vec<Outputs>,
    events: Vec<Event>,
}

impl Run {
    fn drives(&self) -> Vec<DriveTo> {
        let mut seen: Vec<(u32, DriveTo)> = Vec::new();
        for order in self.outputs.iter().filter_map(|o| o.drive) {
            if seen.last().is_none_or(|(id, _)| *id != order.id) {
                seen.push((order.id, order.kind));
            }
        }
        seen.into_iter().map(|(_, kind)| kind).collect()
    }
}

fn run(direction: TransferDirection, retries: u8, script: Script) -> Run {
    let plan = plan(direction, retries);
    let mut loaded = direction == TransferDirection::Deliver;
    let mut ex = Executor::new(plan, 0).unwrap();
    let mut events = Vec::new();
    let mut outputs = Vec::new();
    let mut drive: Option<Report> = None;
    let mut transfer: Option<(Report, u64)> = None;
    let mut docked_once = false;
    let mut now = 0;
    while now < LIMIT_MS && !ex.is_over() {
        let input = Inputs {
            now_ms: now,
            pio: None,
            pio_current: true,
            pio_read: now / TICK_MS,
            own_load: script.sensor.then_some(loaded),
            drive,
            transfer: transfer.map(|(r, _)| r),
            device_at_goal: true,
            docked: true,
            full_stop: false,
            mode: Mode::Automatic,
            charge_contactor: None,
        };
        let out = ex.step(&input, &mut events);
        outputs.push(out);
        drive = out.drive.map(|order| {
            let first_dock = order.kind == DriveTo::Dock && !docked_once;
            let progress = match drive {
                Some(r) if r.id == order.id && first_dock => script.dock,
                Some(r) if r.id == order.id => Progress::Done,
                _ => Progress::Running,
            };
            Report {
                id: order.id,
                progress,
            }
        });
        if drive.is_some_and(|r| r.progress != Progress::Running)
            && out.drive.is_some_and(|o| o.kind == DriveTo::Dock)
        {
            docked_once = true;
        }
        transfer = out.transfer.map(|order| {
            let since = match transfer {
                Some((r, since)) if r.id == order.id => since,
                _ => now,
            };
            let over = now.saturating_sub(since) >= TRANSFER_MS;
            let progress = match order.kind {
                TransferCommand::Stop | TransferCommand::Home => Progress::Done,
                TransferCommand::Run if over => script.transfer,
                TransferCommand::Run => Progress::Running,
            };
            if over && order.kind == TransferCommand::Run && script.moves {
                loaded = direction == TransferDirection::Receive;
            }
            (
                Report {
                    id: order.id,
                    progress,
                },
                since,
            )
        });
        now += TICK_MS;
    }
    Run {
        ended: events.iter().find_map(|e| match e {
            Event::Finished(result) => Some(*result),
            _ => None,
        }),
        outputs,
        events,
    }
}

#[test]
fn the_seeded_protocol_becomes_a_plan_with_no_peer_and_nothing_to_wait_for() {
    for (direction, way) in [
        (TransferDirection::Receive, Direction::Receive),
        (TransferDirection::Deliver, Direction::Deliver),
    ] {
        let plan = plan(direction, 0);
        assert_eq!(plan.peer, None);
        assert!(!plan.signalled());
        assert_eq!(plan.direction, Some(way));
        assert!(
            plan.steps
                .iter()
                .all(|s| s.must_on == 0 && s.must_off == 0 && s.outputs == 0)
        );
        let actions: Vec<_> = plan.steps.iter().filter_map(|s| s.action).collect();
        assert_eq!(
            actions,
            [
                StepAction::Dock,
                StepAction::Transfer,
                StepAction::TransferDone,
                StepAction::Undock
            ]
        );
    }
}

#[test]
fn a_protocol_over_no_medium_that_names_signals_is_refused() {
    let mut body = signal_less_body();
    body.signals.equipment_to_robot.push(Signal {
        name: "READY".into(),
        bit: 0,
        behavior: "LEVEL_HOLD".into(),
        role: None,
    });
    let step = equipment_step(Some(pinned(body, "NONE")), TransferDirection::Receive);
    assert_eq!(
        dispatch::plan_for(&step),
        Err(ConvertError::SignalsWithoutMedium)
    );
}

#[test]
fn a_pick_and_a_drop_run_to_the_end_on_the_robots_own_actions() {
    for direction in [TransferDirection::Receive, TransferDirection::Deliver] {
        let run = run(direction, 0, Script::default());
        assert_eq!(run.ended, Some(Ok(())), "{direction:?}");
        assert_eq!(run.drives(), [DriveTo::Dock, DriveTo::EntryNode]);
        assert!(
            run.outputs
                .iter()
                .all(|o| o.peer.is_none() && o.lines == 0 && !o.transferring),
            "{direction:?}: no peer, no lines, no link to watch"
        );
    }
}

#[test]
fn without_a_load_sensor_the_transfer_ends_with_the_device() {
    let run = run(
        TransferDirection::Receive,
        0,
        Script {
            sensor: false,
            ..Script::default()
        },
    );
    assert_eq!(run.ended, Some(Ok(())));
}

#[test]
fn no_payload_found_from_the_entry_node_fails_where_the_robot_stands() {
    for (direction, found, cause) in [
        (
            TransferDirection::Receive,
            ActionFailure::PayloadAbsent,
            Cause::PayloadAbsent,
        ),
        (
            TransferDirection::Deliver,
            ActionFailure::PlaceOccupied,
            Cause::PlaceOccupied,
        ),
    ] {
        let run = run(
            direction,
            2,
            Script {
                dock: Progress::Failed(found),
                ..Script::default()
            },
        );
        let failure = run.ended.unwrap().unwrap_err();
        assert_eq!(failure.cause, cause, "{direction:?}");
        assert_eq!(failure.phase, Phase::Before);
        assert_eq!(failure.retries_used, 0, "{direction:?}: not retried");
        assert_eq!(run.drives(), [DriveTo::Dock], "{direction:?}: no drive out");
        assert!(
            !run.events
                .iter()
                .any(|e| matches!(e, Event::Retrying { .. }))
        );
    }
}

#[test]
fn no_payload_found_before_the_lift_backs_out_along_the_link() {
    let run = run(
        TransferDirection::Receive,
        2,
        Script {
            transfer: Progress::Failed(ActionFailure::PayloadAbsent),
            moves: false,
            ..Script::default()
        },
    );
    let failure = run.ended.unwrap().unwrap_err();
    assert_eq!(failure.cause, Cause::PayloadAbsent);
    assert_eq!(failure.phase, Phase::Before);
    assert_eq!(failure.retries_used, 0);
    assert_eq!(run.drives(), [DriveTo::Dock, DriveTo::EntryNode]);
}

#[test]
fn a_load_that_disagrees_after_the_transfer_halts_with_no_transfer_fault() {
    let run = run(
        TransferDirection::Receive,
        2,
        Script {
            transfer: Progress::Failed(ActionFailure::LoadMismatch),
            moves: false,
            ..Script::default()
        },
    );
    assert_eq!(run.ended.unwrap().unwrap_err().cause, Cause::LoadMismatch);
    assert_eq!(run.drives(), [DriveTo::Dock], "stays where it stands");
    assert!(
        !run.events
            .iter()
            .any(|e| matches!(e, Event::TransferFault(_)))
    );
}

#[test]
fn a_step_held_up_is_the_robots_own_action_not_a_silent_equipment() {
    let run = run(
        TransferDirection::Receive,
        0,
        Script {
            dock: Progress::Running,
            ..Script::default()
        },
    );
    let failure = run.ended.unwrap().unwrap_err();
    assert_eq!(failure.cause, Cause::RobotAction);
    assert_eq!(failure.step, 0);
}

#[test]
fn a_docking_outside_the_tolerance_is_retried_on_the_robots_sensor_alone() {
    let run = run(
        TransferDirection::Receive,
        1,
        Script {
            dock: Progress::Failed(ActionFailure::PoseTolerance),
            ..Script::default()
        },
    );
    assert_eq!(run.ended, Some(Ok(())));
    assert!(
        run.events
            .iter()
            .any(|e| matches!(e, Event::Retrying { attempt: 1 }))
    );
    assert_eq!(
        run.drives(),
        [
            DriveTo::Dock,
            DriveTo::EntryNode,
            DriveTo::Dock,
            DriveTo::EntryNode
        ]
    );
}
