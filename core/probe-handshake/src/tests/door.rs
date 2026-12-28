//! Door runs against a simulated door keeping a door protocol.
//!
//! The body is the standard door's as the Solution seeds it.
//! The robot's drive through takes [`PASS_MS`] of moving and stands still while the
//! executor says the door is shut on it.

use probe_device::{PioLink, PioSample};
use probe_fleet_interface::equipment::{DoorPass, TransferDirection};
use probe_world::protocol::{ProtocolBody, Signal, SignalRole};

use super::{equipment_step, pinned};
use crate::convert::ConvertError;
use crate::dispatch;
use crate::executor::{
    ActionFailure, Cause, DriveTo, Event, Executor, Inputs, Mode, Outputs, PAUSE_LIMIT_MS, Phase,
    Report,
};
use crate::plan::{Direction, Plan, PlanError, StepAction};
use crate::{DoorCause, Progress, SimDoor};

// Robot → door.
const VALID: u8 = 1 << 0;
const OPEN_REQ: u8 = 1 << 1;
const HOLD: u8 = 1 << 2;
const CLOSE_REQ: u8 = 1 << 3;
const R_ERROR: u8 = 1 << 7;
// Door → robot.
const OPENED: u8 = 1 << 1;
const CLOSED: u8 = 1 << 2;
/// Only on a door built to pause; the standard door has no such signal.
const PAUSE: u8 = 1 << 5;

const TICK_MS: u64 = 20;
/// How long the robot takes to drive through, in ms of moving.
const PASS_MS: u64 = 5_000;
/// Longer than any run here may take, in ms.
const LIMIT_MS: u64 = 1_200_000;

/// The pass is step 4, the open check step 3 and the close check step 6.
const PASS: u16 = 4;

fn door_body() -> ProtocolBody {
    probe_world::seeded::standard_body("Probe standard door RF")
}

fn door_plan(retries: u8) -> Plan {
    Plan::from_protocol(&pinned(door_body(), "RF"), Some("DOOR01"), None, retries).unwrap()
}

/// A door, the robot's drive through it and the clock, one cycle at a time.
struct Bench {
    now: u64,
    door: SimDoor,
    /// The robot's lines on the last cycle.
    lines: u8,
    drive: Option<Report>,
    /// The drive order under way and the ms it has moved.
    driving: Option<(u32, u64)>,
    drives: Vec<DriveTo>,
    /// The drive through fails instead of arriving.
    blocked: bool,
    estop: bool,
    events: Vec<Event>,
    /// Some cycle said the door was shut on the robot.
    shut_seen: bool,
    /// Every set of lines the robot showed, in order, without repeats in a row.
    shown: Vec<u8>,
    /// Bits the door shows on top of its own: a door at odds with itself.
    forced: u8,
}

impl Bench {
    fn new(plan: &Plan, cause: Option<DoorCause>) -> Self {
        let mut door = SimDoor::new(plan).unwrap();
        door.set_cause(cause);
        Self {
            now: 0,
            door,
            lines: 0,
            drive: None,
            driving: None,
            drives: Vec::new(),
            blocked: false,
            estop: false,
            events: Vec::new(),
            shut_seen: false,
            shown: Vec::new(),
            forced: 0,
        }
    }

    fn cycle(&mut self, executor: &mut Executor) -> Outputs {
        let pio = self
            .door
            .respond(self.lines, self.now)
            .map(|inputs| PioSample {
                inputs: inputs | self.forced,
                link: PioLink::Connected,
            });
        let inputs = Inputs {
            now_ms: self.now,
            pio,
            pio_current: true,
            pio_read: self.now / TICK_MS,
            own_load: None,
            drive: self.drive,
            transfer: None,
            device_at_goal: true,
            docked: true,
            full_stop: self.estop,
            mode: Mode::Automatic,
            charge_contactor: None,
        };
        let out = executor.step(&inputs, &mut self.events);
        self.lines = out.lines;
        self.shut_seen |= out.door_shut;
        if self.shown.last() != Some(&out.lines) {
            self.shown.push(out.lines);
        }
        match out.drive {
            Some(order) if self.driving.is_none_or(|(id, _)| id != order.id) => {
                self.drives.push(order.kind);
                self.driving = Some((order.id, 0));
                self.drive = Some(Report {
                    id: order.id,
                    progress: Progress::Running,
                });
            }
            Some(_) => {
                if let Some((id, moved)) = &mut self.driving
                    && !out.door_shut
                    && !self.estop
                {
                    *moved += TICK_MS;
                    if *moved >= PASS_MS {
                        let progress = if self.blocked {
                            Progress::Failed(ActionFailure::Blocked)
                        } else {
                            Progress::Done
                        };
                        self.drive = Some(Report { id: *id, progress });
                    }
                }
            }
            None => {}
        }
        self.now += TICK_MS;
        out
    }

    /// Runs until the executor is over or `stop` holds for its outputs.
    fn run_until(&mut self, executor: &mut Executor, stop: impl Fn(&Outputs) -> bool) -> Outputs {
        loop {
            let out = self.cycle(executor);
            if executor.is_over() || stop(&out) || self.now > LIMIT_MS {
                return out;
            }
        }
    }

    fn run(&mut self, executor: &mut Executor) -> Outputs {
        self.run_until(executor, |_| false)
    }

    fn finished(&self) -> Result<(), crate::executor::Failure> {
        self.events
            .iter()
            .find_map(|e| match e {
                Event::Finished(result) => Some(*result),
                _ => None,
            })
            .expect("the run finished")
    }
}

/// The seeded protocol drops the close request once the door shows itself still
/// open, at once; the plan keeps it up until the door reads closed. See ADR-108.
#[test]
fn a_door_plan_keeps_the_close_request_up_until_the_door_reads_closed() {
    let plan = door_plan(0);
    let closing = usize::from(PASS) + 2;
    assert_ne!(plan.steps[closing].must_on & CLOSED, 0, "the close check");
    assert_eq!(plan.steps[closing - 1].outputs, VALID | CLOSE_REQ);
    assert_eq!(plan.steps[closing].outputs, VALID | CLOSE_REQ);
    assert_eq!(plan.steps[usize::from(PASS) - 1].outputs, VALID | OPEN_REQ);
}

#[test]
fn a_door_body_makes_a_door_plan_that_no_port_runs() {
    let plan = door_plan(0);
    assert_eq!(plan.pass_index(), Some(usize::from(PASS)));
    assert!(!plan.charges());
    assert_eq!(plan.direction, None);
    assert_eq!(plan.roles.door_open, OPENED);
    assert_eq!(plan.roles.door_closed, CLOSED);
    assert!(SimDoor::new(&plan).is_some());

    let moved = Plan::from_protocol(
        &pinned(door_body(), "RF"),
        Some("DOOR01"),
        Some(Direction::Receive),
        0,
    );
    assert_eq!(moved, Err(ConvertError::Plan(PlanError::WorkMismatch)));

    let mut no_pass = door_body();
    no_pass.stages[usize::from(PASS)].action = None;
    let refused = Plan::from_protocol(&pinned(no_pass, "RF"), Some("DOOR01"), None, 0);
    assert_eq!(refused, Err(ConvertError::NoTransfer));

    let mut step = equipment_step(Some(pinned(door_body(), "RF")), TransferDirection::Receive);
    step.direction = None;
    assert_eq!(dispatch::plan_for(&step), Err(ConvertError::DoorAtPort));
}

#[test]
fn a_robot_opens_the_door_drives_through_and_closes_it() {
    let plan = door_plan(0);
    let mut executor = Executor::new(plan.clone(), 0).unwrap();
    let mut bench = Bench::new(&plan, None);

    let driving = bench.run_until(&mut executor, |out| out.drive.is_some());
    assert_eq!(driving.action, Some(StepAction::Pass));
    assert_eq!(driving.step, Some(PASS));
    assert_eq!(driving.lines, VALID | HOLD);
    assert!(bench.door.is_open());

    let out = bench.run(&mut executor);
    assert_eq!(bench.finished(), Ok(()));
    assert_eq!(bench.drives, vec![DriveTo::Pass]);
    assert!(!bench.shut_seen);
    assert_eq!(out.lines, 0);
    assert!(!bench.door.is_open());
    assert_eq!(
        bench.shown,
        vec![
            0,
            VALID,
            VALID | OPEN_REQ,
            VALID | HOLD,
            // The close request stands until the door reads closed.
            VALID | CLOSE_REQ,
            0
        ]
    );
    let entered: Vec<u16> = bench
        .events
        .iter()
        .filter_map(|e| match e {
            Event::StepEntered(n) => Some(*n),
            _ => None,
        })
        .collect();
    assert_eq!(entered, (0..=7).collect::<Vec<_>>());
}

#[test]
fn a_door_that_never_opens_fails_before_it_with_the_lines_down_after_a_retry() {
    let plan = door_plan(1);
    let mut executor = Executor::new(plan.clone(), 0).unwrap();
    let mut bench = Bench::new(&plan, Some(DoorCause::StuckClosed));

    let out = bench.run(&mut executor);
    let failure = bench.finished().unwrap_err();
    assert_eq!(failure.phase, Phase::Before);
    assert_eq!(failure.step, 3);
    assert_eq!(failure.cause, Cause::EquipmentDelay);
    assert_eq!(failure.retries_used, 1);
    assert!(bench.events.contains(&Event::Retrying { attempt: 1 }));
    assert_eq!(
        bench
            .events
            .iter()
            .filter(|e| **e == Event::TimedOut(3))
            .count(),
        2
    );
    assert!(bench.drives.is_empty());
    assert_eq!(out.lines, 0);
}

#[test]
fn a_door_closing_on_the_robot_stops_it_and_its_lines_stay_up() {
    let plan = door_plan(3);
    let mut executor = Executor::new(plan.clone(), 0).unwrap();
    let mut bench = Bench::new(&plan, Some(DoorCause::ClosesOnPass));

    let out = bench.run(&mut executor);
    assert!(bench.shut_seen);
    let failure = bench.finished().unwrap_err();
    assert_eq!(failure.phase, Phase::During);
    assert_eq!(failure.step, PASS);
    assert_eq!(failure.cause, Cause::EquipmentDelay);
    assert_eq!(
        failure.retries_used, 0,
        "a run in the door is never retried"
    );
    assert!(bench.events.contains(&Event::TimedOut(PASS)));
    assert!(executor.is_over());
    assert_eq!(out.lines, VALID | HOLD | R_ERROR);
    assert_eq!(out.drive, None, "the drive through is withdrawn");
}

#[test]
fn a_pass_the_robot_cannot_drive_halts_it_in_the_door() {
    let plan = door_plan(3);
    let mut executor = Executor::new(plan.clone(), 0).unwrap();
    let mut bench = Bench::new(&plan, None);
    bench.blocked = true;

    let out = bench.run(&mut executor);
    let failure = bench.finished().unwrap_err();
    assert_eq!(failure.phase, Phase::During);
    assert_eq!(failure.cause, Cause::RobotAction);
    assert_eq!(out.lines, VALID | HOLD | R_ERROR);
    assert_eq!(out.drive, None);
}

#[test]
fn a_door_left_open_is_reported_past_it_and_the_robot_drops_its_lines() {
    let plan = door_plan(3);
    let mut executor = Executor::new(plan.clone(), 0).unwrap();
    let mut bench = Bench::new(&plan, Some(DoorCause::StuckOpen));

    let out = bench.run(&mut executor);
    let failure = bench.finished().unwrap_err();
    assert_eq!(failure.phase, Phase::After);
    assert_eq!(failure.step, 6);
    assert_eq!(failure.cause, Cause::EquipmentDelay);
    assert!(bench.events.contains(&Event::TimedOut(6)));
    assert_eq!(bench.drives, vec![DriveTo::Pass]);
    assert_eq!(out.lines, 0);
    assert!(bench.door.is_open());
}

#[test]
fn a_door_out_of_reach_fails_at_the_start() {
    let plan = door_plan(0);
    let mut executor = Executor::new(plan.clone(), 0).unwrap();
    let mut bench = Bench::new(&plan, Some(DoorCause::Silent));

    bench.run(&mut executor);
    let failure = bench.finished().unwrap_err();
    assert_eq!(failure.phase, Phase::Before);
    assert_eq!((failure.step, failure.cause), (0, Cause::NoSignal));
    assert!(bench.drives.is_empty());
}

#[test]
fn a_door_raising_its_error_fails_the_run_before_it() {
    let plan = door_plan(0);
    let mut executor = Executor::new(plan.clone(), 0).unwrap();
    let mut bench = Bench::new(&plan, Some(DoorCause::Error));

    let out = bench.run(&mut executor);
    let failure = bench.finished().unwrap_err();
    assert_eq!(failure.phase, Phase::Before);
    assert_eq!(failure.cause, Cause::Interlock);
    assert!(bench.drives.is_empty());
    assert_eq!(out.lines, 0);
}

#[test]
fn an_emergency_stop_in_the_door_raises_the_robot_error_and_keeps_the_hold() {
    let plan = door_plan(0);
    let mut executor = Executor::new(plan.clone(), 0).unwrap();
    let mut bench = Bench::new(&plan, None);
    bench.run_until(&mut executor, |out| out.drive.is_some());

    bench.estop = true;
    let out = bench.cycle(&mut executor);
    assert_eq!(out.lines, VALID | HOLD | R_ERROR);
    assert_eq!(out.step, Some(PASS));

    bench.estop = false;
    bench.run(&mut executor);
    assert_eq!(bench.finished(), Ok(()));
}

#[test]
fn a_run_called_off_before_the_door_opened_drops_its_lines() {
    let plan = door_plan(0);
    let mut executor = Executor::new(plan.clone(), 0).unwrap();
    let mut bench = Bench::new(&plan, None);
    bench.run_until(&mut executor, |out| out.step == Some(2));

    executor.call_off_door();
    let out = bench.run(&mut executor);
    assert_eq!(bench.finished(), Ok(()));
    assert!(bench.drives.is_empty());
    assert_eq!(out.lines, 0);
    assert!(!bench.events.contains(&Event::StepEntered(5)));
}

#[test]
fn a_run_called_off_once_the_door_opened_closes_it_where_it_stands() {
    let plan = door_plan(0);
    let mut executor = Executor::new(plan.clone(), 0).unwrap();
    let mut bench = Bench::new(&plan, None);
    bench.run_until(&mut executor, |out| out.step == Some(PASS));

    executor.call_off_door();
    let out = bench.run(&mut executor);
    assert_eq!(bench.finished(), Ok(()));
    assert!(bench.drives.is_empty(), "the robot never drove through");
    assert!(
        bench.shown.contains(&(VALID | CLOSE_REQ)),
        "it asked the door closed"
    );
    assert!(bench.events.contains(&Event::StepEntered(6)));
    assert!(!bench.door.is_open());
    assert_eq!(out.lines, 0);
}

#[test]
fn a_run_called_off_in_the_door_drives_through_and_closes_it() {
    let plan = door_plan(0);
    let mut executor = Executor::new(plan.clone(), 0).unwrap();
    let mut bench = Bench::new(&plan, None);
    bench.run_until(&mut executor, |out| out.drive.is_some());

    executor.call_off_door();
    bench.run(&mut executor);
    assert_eq!(bench.finished(), Ok(()));
    assert_eq!(bench.drives, vec![DriveTo::Pass]);
    assert!(!bench.door.is_open());
}

#[test]
fn a_door_showing_itself_closed_while_open_stops_the_robot_until_it_clears() {
    let plan = door_plan(0);
    let mut executor = Executor::new(plan.clone(), 0).unwrap();
    let mut bench = Bench::new(&plan, None);
    bench.run_until(&mut executor, |out| out.drive.is_some());

    bench.forced = CLOSED;
    let out = bench.cycle(&mut executor);
    assert!(out.door_shut);
    assert_eq!(out.lines, VALID | HOLD);

    bench.forced = 0;
    assert!(!bench.cycle(&mut executor).door_shut);
    bench.run(&mut executor);
    assert_eq!(bench.finished(), Ok(()));
}

/// The standard door with a pause signal, as a dispatch hands it over with the
/// port's pause limit written in.
fn pausing_door(limit_s: Option<u32>) -> Plan {
    let mut body = door_body();
    body.signals.equipment_to_robot.push(Signal {
        bit: 5,
        name: "PAUSE".into(),
        behavior: "FAULT".into(),
        role: Some(SignalRole::Pause),
    });
    let door = DoorPass {
        equipment_id: "door-1".into(),
        port: "p-1".into(),
        before: "n-1".into(),
        after: "n-2".into(),
        protocol: pinned(body, "RF").with_pause_limit(limit_s),
        comm_id: Some("DOOR01".into()),
        retries: 0,
    };
    dispatch::door_plan(&door).unwrap()
}

/// The pause limit a door's port writes into the protocol copy it sends times a
/// pause in front of the door out at that limit; a copy that names none keeps
/// the robot's own.
#[test]
fn a_doors_pause_limit_in_its_protocol_times_a_pause_out_at_it() {
    for (limit_s, ends_ms) in [
        (Some(2), 2_000..5_000),
        (None, PAUSE_LIMIT_MS..PAUSE_LIMIT_MS + 5_000),
    ] {
        let plan = pausing_door(limit_s);
        let mut executor = Executor::new(plan.clone(), 0).unwrap();
        let mut bench = Bench::new(&plan, Some(DoorCause::StuckClosed));
        bench.forced = PAUSE;

        bench.run(&mut executor);
        let failure = bench.finished().unwrap_err();
        assert_eq!(
            (failure.phase, failure.step, failure.cause),
            (Phase::Before, 3, Cause::EquipmentDelay),
            "{limit_s:?}"
        );
        assert!(
            ends_ms.contains(&bench.now),
            "{limit_s:?}: ended at {} ms",
            bench.now
        );
    }
}

/// A pause in front of the door that the robot sees end only once it has lasted the
/// port's limit times the step out on that cycle, though the door opens with it;
/// one seen gone a cycle sooner lets the robot through.
#[test]
fn a_pause_seen_ending_once_past_a_doors_limit_still_times_the_step_out() {
    for (paused_ms, past) in [(2_000, true), (2_000 - TICK_MS, false)] {
        let plan = pausing_door(Some(2));
        let mut executor = Executor::new(plan.clone(), 0).unwrap();
        let mut bench = Bench::new(&plan, Some(DoorCause::StuckClosed));
        bench.forced = PAUSE;
        // Each step times its own pause: find the cycle where the step the stuck
        // door holds up first showed it.
        let mut shown: Option<(Option<u16>, u64)> = None;
        while bench.now < 500 {
            let now = bench.now;
            let out = bench.cycle(&mut executor);
            if out.paused && shown.is_none_or(|(step, _)| step != out.step) {
                shown = Some((out.step, now));
            }
        }
        let (_, from) = shown.expect("the door paused");
        while bench.now < from + paused_ms {
            bench.cycle(&mut executor);
        }
        bench.forced = 0;
        bench.door.set_cause(None);
        let released = bench.now;

        bench.run(&mut executor);
        if past {
            let failure = bench.finished().unwrap_err();
            assert_eq!(
                (failure.phase, failure.cause),
                (Phase::Before, Cause::EquipmentDelay),
                "{paused_ms} ms"
            );
            assert!(
                bench.events.contains(&Event::TimedOut(failure.step)),
                "{:?}",
                bench.events
            );
            assert!(
                bench.now - released <= 10 * TICK_MS,
                "over as the pause was seen gone, not on the step's own timeout: {} ms on",
                bench.now - released
            );
        } else {
            assert_eq!(bench.finished(), Ok(()), "{paused_ms} ms");
        }
    }
}
