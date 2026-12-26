//! Charges against a scripted charger keeping the standard charger's protocol.
//!
//! The simulated equipment follows the robot's lines, and a robot asking for power
//! shows the same lines through three steps in a row, so the charger here is
//! scripted from what the standard charger does instead: its contacts come out once
//! the robot has docked, its output comes on at the request and goes off when the
//! charge is done or the request drops, and it lets the robot go on its completion.

use probe_device::{PioLink, PioSample};
use probe_fleet_interface::equipment::TransferDirection;
use probe_world::protocol::{ProtocolBody, SignalRole, StageAction};

use super::{TICK_MS, equipment_step, pinned};
use crate::convert::ConvertError;
use crate::dispatch;
use crate::executor::{
    ANSWER_ROUND_TRIP_MS, Cause, DriveTo, Event, Executor, Failure, Inputs, Mode, Outputs, Phase,
    Report,
};
use crate::plan::{Direction, Plan, PlanError};
use crate::{Progress, Scenario, SimCharger, StepAction};

// Robot → charger.
const DOCKED: u8 = 1 << 1;
const CHG_REQ: u8 = 1 << 2;
const COMPT: u8 = 1 << 3;
// Charger → robot.
const READY: u8 = 1 << 0;
const CHARGING: u8 = 1 << 1;
const CHG_DONE: u8 = 1 << 2;
const HO_AVBL: u8 = 1 << 3;

/// How long the scripted charger charges, in ms.
const CHARGE_MS: u64 = 2_000;
/// Longer than any run here may take, in ms.
const LIMIT_MS: u64 = 300_000;

/// The standard charger as the Solution seeds it.
fn charger_body() -> ProtocolBody {
    const SEED: &str = probe_world::seeded::SOLUTION_MIGRATIONS;
    probe_world::protocol::seeded_body(SEED, "Probe standard charger").unwrap()
}

fn plan_of(body: ProtocolBody, direction: Option<TransferDirection>) -> Result<Plan, ConvertError> {
    let mut step = equipment_step(Some(pinned(body, "RF")), TransferDirection::Receive);
    step.direction = direction;
    dispatch::plan_for(&step).map(Option::unwrap)
}

fn charge_plan() -> Plan {
    plan_of(charger_body(), None).unwrap()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Charger {
    Idle,
    /// Its contacts touch the robot.
    Ready,
    /// It took the request for power and turns its output on, whatever the robot
    /// asks meanwhile.
    Starting {
        since: u64,
    },
    /// Its output is on.
    Charging {
        since: u64,
    },
    /// It finished the charge.
    Done,
    /// The robot dropped its request before the charge was done.
    Stopped,
    /// Its contacts are back: the robot may go.
    Released,
}

/// How the scripted charger departs from the protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Quirk {
    None,
    /// It never lets the robot go.
    Holds,
    /// It keeps its output on whatever the robot asks.
    Deaf,
    /// Idle, it shows its output on every other cycle.
    Flickers,
    /// It turns its output on [`START_MS`] after the request for power.
    SlowStart,
}

/// How long a slow charger takes to turn its output on, in ms.
const START_MS: u64 = 3 * TICK_MS;

/// A charger, the robot's charge contactor and its drive, one cycle at a time.
#[allow(
    clippy::struct_excessive_bools,
    reason = "each flag is a separate way the bench behaves"
)]
struct Bench {
    now: u64,
    charger: Charger,
    seen: Vec<Charger>,
    quirk: Quirk,
    /// What holds the contactor whatever is asked: open (`Some(false)`, as safety
    /// cuts it) or closed (`Some(true)`, a welded one).
    stuck: Option<bool>,
    /// The contactor reads closed.
    closed: bool,
    /// The contactor opened while the charger's output was on.
    broke_live: bool,
    /// The robot's lines on the last cycle.
    lines: u8,
    /// The charger answers a cycle late: the robot reads what it showed for the
    /// lines before.
    late: bool,
    /// What the charger showed before the last cycle's lines reached it.
    before: u8,
    /// The PIO link is down: the robot hears nothing of the charger, which still
    /// sees the robot's lines.
    link_lost: bool,
    /// The last cycle's lines differ from the ones before.
    changed: bool,
    drive: Option<Report>,
    drives: Vec<DriveTo>,
    events: Vec<Event>,
}

impl Bench {
    fn new() -> Self {
        Self {
            now: 0,
            charger: Charger::Idle,
            seen: vec![Charger::Idle],
            quirk: Quirk::None,
            stuck: None,
            closed: false,
            broke_live: false,
            lines: 0,
            late: false,
            before: 0,
            link_lost: false,
            changed: false,
            drive: None,
            drives: Vec::new(),
            events: Vec::new(),
        }
    }

    fn bits(&self) -> u8 {
        match self.charger {
            Charger::Idle
                if self.quirk == Quirk::Flickers && (self.now / TICK_MS).is_multiple_of(2) =>
            {
                CHARGING
            }
            Charger::Idle | Charger::Stopped => 0,
            Charger::Ready | Charger::Starting { .. } => READY,
            Charger::Charging { .. } => CHARGING,
            Charger::Done => CHG_DONE,
            Charger::Released => HO_AVBL,
        }
    }

    fn cycle(&mut self, executor: &mut Executor) -> Outputs {
        let inputs = Inputs {
            now_ms: self.now,
            pio: Some(if self.link_lost {
                PioSample {
                    inputs: 0,
                    link: PioLink::Connecting,
                }
            } else {
                PioSample {
                    inputs: if self.late { self.before } else { self.bits() },
                    link: PioLink::Connected,
                }
            }),
            pio_current: !(self.late && self.changed),
            pio_read: self.now / TICK_MS,
            own_load: Some(false),
            drive: self.drive,
            transfer: None,
            device_at_goal: true,
            docked: true,
            full_stop: false,
            mode: Mode::Automatic,
            charge_contactor: Some(self.closed),
        };
        let out = executor.step(&inputs, &mut self.events);
        assert!(
            out.lines & !self.lines & CHG_REQ == 0 || self.closed,
            "power asked for into an open circuit at {} ms",
            self.now
        );
        self.changed = out.lines != self.lines;
        self.before = self.bits();
        self.lines = out.lines;
        assert!(
            out.lines & COMPT == 0 || !self.closed,
            "released with the contactor closed at {} ms",
            self.now
        );
        let docked = self.drives.last() == Some(&DriveTo::Dock)
            && self.drive.is_some_and(|r| r.progress == Progress::Done);
        assert!(
            out.lines & DOCKED == 0 || docked,
            "docked shown off the dock at {} ms",
            self.now
        );
        self.apply(&out);
        self.now += TICK_MS;
        out
    }

    fn apply(&mut self, out: &Outputs) {
        let closed = self.stuck.unwrap_or(out.charge);
        if self.closed && !closed && matches!(self.charger, Charger::Charging { .. }) {
            self.broke_live = true;
        }
        self.closed = closed;

        // A drive is done one cycle after it is ordered.
        match (out.drive, &mut self.drive) {
            (Some(order), Some(report)) if report.id == order.id => {
                report.progress = Progress::Done;
            }
            (Some(order), _) => {
                self.drives.push(order.kind);
                self.drive = Some(Report {
                    id: order.id,
                    progress: Progress::Running,
                });
            }
            (None, _) => {}
        }

        let lines = out.lines;
        let next = match self.charger {
            Charger::Idle if lines & DOCKED != 0 => Charger::Ready,
            Charger::Ready if lines & CHG_REQ != 0 && self.quirk == Quirk::SlowStart => {
                Charger::Starting { since: self.now }
            }
            Charger::Starting { since } if self.now >= since + START_MS => {
                Charger::Charging { since: self.now }
            }
            Charger::Ready if lines & CHG_REQ != 0 => Charger::Charging { since: self.now },
            // Asked to let go before any power was asked for.
            Charger::Ready if lines & COMPT != 0 && self.quirk != Quirk::Holds => Charger::Released,
            Charger::Ready if lines & DOCKED == 0 => Charger::Idle,
            Charger::Charging { .. } if self.quirk == Quirk::Deaf => self.charger,
            Charger::Charging { .. } if lines & CHG_REQ == 0 => Charger::Stopped,
            Charger::Charging { since } if self.now >= since + CHARGE_MS => Charger::Done,
            Charger::Done | Charger::Stopped
                if lines & COMPT != 0 && self.quirk != Quirk::Holds =>
            {
                Charger::Released
            }
            Charger::Released if lines & COMPT == 0 => Charger::Idle,
            // A robot that lowers every line, as on a restart, starts over.
            Charger::Done | Charger::Stopped if lines == 0 => Charger::Idle,
            other => other,
        };
        if next != self.charger {
            self.charger = next;
            self.seen.push(next);
        }
    }

    fn finished(&self) -> Option<Result<(), Failure>> {
        self.events.iter().rev().find_map(|e| match e {
            Event::Finished(result) => Some(*result),
            _ => None,
        })
    }

    /// Runs until `stop` holds, the run finishes or the limit passes.
    fn run_until(&mut self, executor: &mut Executor, stop: impl Fn(&Self) -> bool) -> Outputs {
        let mut out = self.cycle(executor);
        while !stop(self) && self.finished().is_none() && self.now < LIMIT_MS {
            out = self.cycle(executor);
        }
        out
    }

    fn run(&mut self, executor: &mut Executor) -> Outputs {
        self.run_until(executor, |_| false)
    }

    fn charging(&self) -> bool {
        matches!(self.charger, Charger::Charging { .. })
    }
}

/// The bench's charger answers the very lines in force, cycle by cycle: its steps
/// are counted without the round trip.
fn start() -> (Executor, Bench) {
    (
        Executor::new(charge_plan(), 0)
            .unwrap()
            .with_answer_round_trip_ms(0),
        Bench::new(),
    )
}

/// A stop on the cycle the robot asks for power, the charger answering a cycle
/// late: the output it shows then is its answer to the lines before, while it may
/// be turning the output on for the request. The contactor opens only on an off
/// read after the request went down, never under power. See ADR-108.
#[test]
fn a_stop_as_power_is_asked_for_opens_the_contactor_only_on_an_off_read_after_the_request() {
    let (mut executor, mut bench) = start();
    bench.late = true;
    bench.run_until(&mut executor, |b| b.lines & CHG_REQ != 0);
    executor.stop_charge();
    bench.run(&mut executor);
    assert!(!bench.broke_live, "opened under power: {:?}", bench.seen);
    assert_eq!(bench.finished(), Some(Ok(())), "{:?}", bench.events);
}

/// A stop just after the request for power, at a charger slow to turn its output
/// on: the off it showed for the request is no answer to the request going down,
/// so the contactor is not asked open on that cycle. See ADR-108.
#[test]
fn the_contactor_is_not_asked_open_on_the_cycle_the_request_for_power_goes_down() {
    let (mut executor, mut bench) = start();
    bench.quirk = Quirk::SlowStart;
    bench.run_until(&mut executor, |b| b.lines & CHG_REQ != 0);
    bench.cycle(&mut executor);
    executor.stop_charge();
    let out = bench.cycle(&mut executor);
    assert_eq!(out.lines & CHG_REQ, 0, "the request goes down");
    assert!(out.charge, "the off read so far answers the request");
    bench.run(&mut executor);
    assert!(!bench.broke_live, "opened under power: {:?}", bench.seen);
    assert_eq!(bench.finished(), Some(Ok(())), "{:?}", bench.events);
}

/// A contactor found closed with the charger's output on, as after a restart
/// mid-charge, at a charger answering a cycle late: the robot lowers its lines and
/// lets the contactor go only on an off read after them, never under power. See
/// ADR-108.
#[test]
fn a_contactor_found_closed_under_power_is_let_go_only_on_an_off_read_after_the_lines() {
    let (mut executor, mut bench) = start();
    bench.late = true;
    bench.closed = true;
    bench.charger = Charger::Charging { since: 0 };
    let mut asked_open = false;
    for _ in 0..20 {
        asked_open |= !bench.cycle(&mut executor).charge;
    }
    assert!(!bench.broke_live, "opened under power: {:?}", bench.seen);
    assert!(asked_open, "let go once the output is off");
}

/// A contactor found closed as a charge starts, welded so that it reads closed
/// whatever is asked, at a charger whose output flickers while idle: the robot
/// asks it open once, on an off read a round trip after its lines, and never
/// closed again. See ADR-108.
#[test]
fn a_contactor_found_closed_is_let_go_once_and_never_asked_closed_again() {
    let mut executor = Executor::new(charge_plan(), 0).unwrap();
    let mut bench = Bench::new();
    bench.quirk = Quirk::Flickers;
    bench.stuck = Some(true);
    bench.closed = true;
    let mut asked = Vec::new();
    let mut let_go_at = None;
    for _ in 0..50 {
        let now = bench.now;
        let out = bench.cycle(&mut executor);
        if asked.last() != Some(&out.charge) {
            asked.push(out.charge);
            if !out.charge {
                let_go_at = Some(now);
            }
        }
    }
    assert_eq!(asked, vec![true, false]);
    assert!(
        let_go_at.is_some_and(|at| at >= ANSWER_ROUND_TRIP_MS),
        "let go at {let_go_at:?}, inside the round trip"
    );
}

#[test]
fn the_standard_charger_body_is_a_charge() {
    let plan = charge_plan();
    assert_eq!(plan.direction, None);
    assert_eq!(plan.roles.charging, CHARGING);
    assert_eq!(plan.power_request(), CHG_REQ);
    assert_eq!(plan.roles.robot_mirror, DOCKED);
    assert_eq!(plan.action_index(StepAction::ChargeConnect, None), Some(2));
    assert_eq!(
        plan.action_index(StepAction::ChargeDisconnect, None),
        Some(4)
    );
}

/// A check of the robot's own on the charger holds its departure: released by the
/// charger, the run orders no drive out, nor ends on the charger, until the check
/// lets it go, and says it waits there.
#[test]
fn the_robots_own_check_on_the_charger_holds_its_departure() {
    for stays in [false, true] {
        let (mut executor, mut bench) = start();
        if stays {
            executor.stay_on_the_charger();
        }
        executor.hold_departure(true);
        bench.run_until(&mut executor, |b| b.charger == Charger::Released);
        let until = bench.now + 5_000;
        bench.run_until(&mut executor, |b| b.now >= until);
        assert_eq!(bench.finished(), None, "held, stays {stays}");
        assert_eq!(bench.drives, [DriveTo::Dock], "held, stays {stays}");
        assert!(!bench.closed, "the contactor opened before the hold");
        assert!(bench.cycle(&mut executor).departing, "stays {stays}");

        executor.hold_departure(false);
        bench.run(&mut executor);
        assert_eq!(bench.finished(), Some(Ok(())), "stays {stays}");
        let drives = if stays {
            vec![DriveTo::Dock]
        } else {
            vec![DriveTo::Dock, DriveTo::EntryNode]
        };
        assert_eq!(bench.drives, drives, "stays {stays}");
    }
}

/// The robot's own check stops the clock of the step it holds: held past the
/// undocking step's time, the run does not time out, and once let go it has that
/// step's whole time left.
#[test]
fn the_robots_own_check_stops_the_clock_of_the_step_it_holds() {
    let mut plan = charge_plan();
    let undock = plan.steps.len() - 1;
    plan.steps[undock].timeout_ms = 1_000;
    let mut executor = Executor::new(plan, 0).unwrap();
    let mut bench = Bench::new();
    executor.hold_departure(true);
    bench.run_until(&mut executor, |b| b.charger == Charger::Released);
    let until = bench.now + 5_000;
    bench.run_until(&mut executor, |b| b.now >= until);
    assert_eq!(bench.finished(), None, "held, not timed out");
    assert!(
        !bench
            .events
            .contains(&Event::TimedOut(u16::try_from(undock).unwrap())),
        "{:?}",
        bench.events
    );
    executor.hold_departure(false);
    bench.run(&mut executor);
    assert_eq!(bench.finished(), Some(Ok(())));
    assert_eq!(bench.drives, [DriveTo::Dock, DriveTo::EntryNode]);
}

/// A protocol that ends without an undocking step is held at its last step all
/// the same: the run does not end while the robot's own check holds it.
#[test]
fn the_robots_own_check_holds_the_end_of_a_protocol_without_an_undocking() {
    let mut plan = charge_plan();
    plan.steps.last_mut().unwrap().action = None;
    assert!(plan.check().is_ok());
    let mut executor = Executor::new(plan, 0).unwrap();
    let mut bench = Bench::new();
    executor.hold_departure(true);
    bench.run_until(&mut executor, |b| b.charger == Charger::Released);
    let until = bench.now + 5_000;
    bench.run_until(&mut executor, |b| b.now >= until);
    assert_eq!(bench.finished(), None, "held at the last step");
    assert!(bench.cycle(&mut executor).departing);
    executor.hold_departure(false);
    bench.run(&mut executor);
    assert_eq!(bench.finished(), Some(Ok(())));
    assert_eq!(
        bench.drives,
        [DriveTo::Dock],
        "no undocking step, no drive out"
    );
}

/// A charge stopped at a charger whose protocol ends with its disconnecting step is
/// held at its end as well: the contactor opens, and the run does not end while the
/// robot's own check holds it.
#[test]
fn the_robots_own_check_holds_the_end_of_a_charge_stopped_where_its_protocol_ends() {
    let mut plan = charge_plan();
    let disconnect = plan
        .action_index(StepAction::ChargeDisconnect, None)
        .unwrap();
    plan.steps.truncate(disconnect + 1);
    assert!(plan.check().is_ok());
    let mut executor = Executor::new(plan, 0).unwrap();
    let mut bench = Bench::new();
    bench.run_until(&mut executor, Bench::charging);
    executor.hold_departure(true);
    assert!(!bench.cycle(&mut executor).departing, "charging");
    executor.stop_charge();
    let until = bench.now + 5_000;
    bench.run_until(&mut executor, |b| b.now >= until);
    assert_eq!(bench.finished(), None, "held at its end");
    assert!(!bench.closed, "the contactor opened");
    assert!(bench.cycle(&mut executor).departing);
    executor.hold_departure(false);
    bench.run(&mut executor);
    assert_eq!(bench.finished(), Some(Ok(())));
}

/// A charge kept on the charger leaves out its undocking drive only: the protocol's
/// steps after it run as they do for a drive out, and one of them failing halts
/// the robot on the charger.
#[test]
fn a_charge_kept_on_the_charger_runs_the_steps_after_its_undocking() {
    let with_tail = || {
        let mut plan = charge_plan();
        let mut tail = *plan.steps.last().unwrap();
        tail.action = None;
        tail.must_on = READY;
        tail.must_off = 0;
        tail.outputs = 0;
        plan.steps.push(tail);
        assert!(plan.check().is_ok());
        plan
    };
    for stays in [false, true] {
        let mut executor = Executor::new(with_tail(), 0).unwrap();
        if stays {
            executor.stay_on_the_charger();
        }
        let mut bench = Bench::new();
        bench.run(&mut executor);
        assert!(
            matches!(bench.finished(), Some(Err(_))),
            "the tail waits for an answer that never comes, stays {stays}: {:?}",
            bench.finished()
        );
        let drives = if stays {
            vec![DriveTo::Dock]
        } else {
            vec![DriveTo::Dock, DriveTo::EntryNode]
        };
        assert_eq!(bench.drives, drives, "stays {stays}");
    }
}

/// The contactor closes on the charger's contacts and before power is asked for,
/// opens once the output is off and before the robot asks to be released, and the
/// robot leaves only once released.
#[test]
fn a_charge_runs_from_docking_to_leaving() {
    let (mut executor, mut bench) = start();
    let out = bench.run(&mut executor);
    assert_eq!(bench.finished(), Some(Ok(())), "{:?}", bench.events);
    assert!(bench.seen.contains(&Charger::Done));
    assert!(bench.seen.contains(&Charger::Released));
    assert!(!bench.broke_live);
    assert_eq!(bench.drives, vec![DriveTo::Dock, DriveTo::EntryNode]);
    assert!(!out.charge && !bench.closed);
    assert_eq!(out.lines, 0);
}

/// A stop while charging drops the request, opens the contactor once the output is
/// off and goes out through the charger's release without waiting for it to finish.
#[test]
fn a_charge_stopped_while_charging_is_released_before_the_robot_leaves() {
    let (mut executor, mut bench) = start();
    bench.run_until(&mut executor, Bench::charging);
    executor.stop_charge();
    bench.run(&mut executor);
    assert_eq!(bench.finished(), Some(Ok(())), "{:?}", bench.events);
    assert!(bench.seen.contains(&Charger::Stopped));
    assert!(!bench.seen.contains(&Charger::Done));
    assert!(bench.seen.contains(&Charger::Released));
    assert!(!bench.broke_live);
    assert_eq!(bench.drives, vec![DriveTo::Dock, DriveTo::EntryNode]);
}

/// Before the charger's contacts touch, a stop backs out like a failure would, and
/// the contactor is never asked for.
#[test]
fn a_charge_stopped_before_the_contacts_touch_backs_out() {
    let (mut executor, mut bench) = start();
    bench.run_until(&mut executor, |b| !b.drives.is_empty());
    executor.stop_charge();
    let mut asked = false;
    while bench.finished().is_none() && bench.now < LIMIT_MS {
        asked |= bench.cycle(&mut executor).charge;
    }
    assert_eq!(bench.finished(), Some(Ok(())), "{:?}", bench.events);
    assert!(!asked);
    assert!(
        !bench
            .seen
            .iter()
            .any(|c| matches!(c, Charger::Charging { .. }))
    );
    assert_eq!(bench.drives, vec![DriveTo::Dock, DriveTo::EntryNode]);
}

/// Safety opening the contactor under the charge fails it, and the robot still goes
/// out only through the charger's release.
#[test]
fn a_contactor_opened_under_the_charge_fails_it_after_the_release() {
    let (mut executor, mut bench) = start();
    bench.run_until(&mut executor, Bench::charging);
    bench.stuck = Some(false);
    bench.run(&mut executor);
    let Some(Err(failure)) = bench.finished() else {
        panic!("a cut charge fails: {:?}", bench.events);
    };
    assert_eq!(failure.cause, Cause::RobotAction);
    assert_eq!(failure.phase, Phase::During);
    assert_eq!(failure.step, 3);
    assert!(bench.seen.contains(&Charger::Released));
    assert_eq!(bench.drives, vec![DriveTo::Dock, DriveTo::EntryNode]);
}

/// A charger that never lets the robot go keeps it docked with its lines held, for
/// people: the robot never drives off from contacts that may still be out.
#[test]
fn a_charger_that_never_releases_keeps_the_robot_docked() {
    let (mut executor, mut bench) = start();
    bench.quirk = Quirk::Holds;
    bench.run_until(&mut executor, Bench::charging);
    executor.stop_charge();
    let out = bench.run(&mut executor);
    let Some(Err(failure)) = bench.finished() else {
        panic!("an unreleased robot fails: {:?}", bench.events);
    };
    assert_eq!(failure.step, 5);
    assert!(executor.is_over());
    assert_eq!(bench.drives, vec![DriveTo::Dock]);
    assert_ne!(out.lines & COMPT, 0, "the lines stay as they were");
    assert!(!bench.closed);
}

/// The disconnecting step's time, in ms, as the standard charger has it.
const DISCONNECT_MS: u64 = 60_000;

/// Cycles from a stop of the charge at `stopped` through twice the disconnecting
/// step's time, the robot hearing no output off: the contactor stays closed, the
/// robot stands, and it says so once the step's time has run out.
fn hold_unheard_output_off(executor: &mut Executor, bench: &mut Bench, stopped: u64) {
    while bench.now < stopped + 2 * DISCONNECT_MS + TICK_MS {
        let at = bench.now;
        let out = bench.cycle(executor);
        assert!(out.charge, "opened with no output read off at {at} ms");
        assert_eq!(
            out.charger_live,
            at >= stopped + DISCONNECT_MS,
            "standing on a live charger, said at {} ms",
            at - stopped
        );
    }
    assert!(!bench.broke_live);
    assert!(bench.finished().is_none(), "{:?}", bench.finished());
    assert!(!bench.events.iter().any(|e| matches!(e, Event::TimedOut(_))));
    assert!(!bench.drives.contains(&DriveTo::EntryNode));
}

/// A charger whose output stays on after the request drops: the disconnecting
/// step's time is no sign the output is off, so past it the contactor stays closed
/// and the robot stands, saying so. Once the output reads off the contactor opens
/// and the charge ends as asked. See ADR-108.
#[test]
fn an_output_that_stays_on_keeps_the_contactor_closed_until_it_reads_off() {
    let (mut executor, mut bench) = start();
    bench.quirk = Quirk::Deaf;
    bench.run_until(&mut executor, Bench::charging);
    executor.stop_charge();
    let stopped = bench.now;
    hold_unheard_output_off(&mut executor, &mut bench, stopped);

    bench.quirk = Quirk::None;
    let end = bench.run(&mut executor);
    assert_eq!(bench.finished(), Some(Ok(())));
    assert!(!bench.broke_live);
    assert!(!end.charger_live);
    assert!(bench.drives.contains(&DriveTo::EntryNode));
}

/// A PIO link lost while the charge winds down says nothing of the charger's
/// output: the contactor stays closed past the disconnecting step's time, and
/// opens once the output is read off again. See ADR-108.
#[test]
fn a_lost_link_while_winding_down_keeps_the_contactor_closed_until_the_output_reads_off() {
    let (mut executor, mut bench) = start();
    bench.run_until(&mut executor, Bench::charging);
    executor.stop_charge();
    bench.link_lost = true;
    let stopped = bench.now;
    hold_unheard_output_off(&mut executor, &mut bench, stopped);

    bench.link_lost = false;
    bench.run(&mut executor);
    assert_eq!(bench.finished(), Some(Ok(())));
    assert!(!bench.broke_live);
}

/// People who took the robot over get it where it stands: once the charger lets it
/// go, the robot does not drive out.
#[test]
fn a_charge_stopped_for_people_ends_on_the_release_without_driving_out() {
    let (mut executor, mut bench) = start();
    bench.run_until(&mut executor, Bench::charging);
    executor.stop_charge_for_people();
    bench.run(&mut executor);
    assert_eq!(bench.finished(), Some(Ok(())), "{:?}", bench.events);
    assert!(bench.seen.contains(&Charger::Released));
    assert_eq!(bench.drives, vec![DriveTo::Dock]);
}

/// A charge the fleet keeps on the charger disconnects as every charge does, the
/// contactor opened and the lines down once the charger lets go, and ends without
/// driving out; a stop by the fleet on the way keeps it there too.
#[test]
fn a_charge_that_stays_on_the_charger_disconnects_and_does_not_drive_out() {
    for stopped in [false, true] {
        let (mut executor, mut bench) = start();
        executor.stay_on_the_charger();
        if stopped {
            bench.run_until(&mut executor, Bench::charging);
            executor.stop_charge();
        }
        let out = bench.run(&mut executor);
        assert_eq!(bench.finished(), Some(Ok(())), "{:?}", bench.events);
        assert!(
            bench.seen.contains(&Charger::Released),
            "stopped: {stopped}"
        );
        assert!(!bench.broke_live);
        assert_eq!(bench.drives, vec![DriveTo::Dock], "stopped: {stopped}");
        assert!(!out.charge && !bench.closed);
        assert_eq!(out.lines, 0, "stopped: {stopped}");
    }
}

/// Before the charger's contacts touch, people taking the robot over end the run
/// where the robot stands: it does not back out.
#[test]
fn a_charge_stopped_for_people_before_the_contacts_touch_ends_at_once() {
    let (mut executor, mut bench) = start();
    bench.run_until(&mut executor, |b| !b.drives.is_empty());
    executor.stop_charge_for_people();
    let out = bench.cycle(&mut executor);
    assert_eq!(bench.finished(), Some(Ok(())), "{:?}", bench.events);
    assert!(out.drive.is_none() && out.lines == 0);
    assert_eq!(bench.drives, vec![DriveTo::Dock]);
}

/// A robot pulled off the charger while charging ends the charge at once: the
/// contactor opens, the lines drop and nothing drives.
#[test]
fn a_robot_moved_off_the_charger_ends_the_charge_at_once() {
    let (mut executor, mut bench) = start();
    bench.run_until(&mut executor, Bench::charging);
    executor.moved_off();
    let out = bench.cycle(&mut executor);
    let Some(Err(failure)) = bench.finished() else {
        panic!("a robot moved off fails the charge: {:?}", bench.events);
    };
    assert_eq!(failure.cause, Cause::MovedOff);
    assert_eq!(failure.phase, Phase::During);
    assert!(!out.charge && out.lines == 0 && out.peer.is_none() && out.drive.is_none());
    assert_eq!(bench.drives, vec![DriveTo::Dock]);
}

/// Before the charger's contacts touch, a robot moved off is no charge to end.
#[test]
fn a_robot_moved_before_the_contacts_touch_changes_nothing() {
    let (mut executor, mut bench) = start();
    bench.cycle(&mut executor);
    executor.moved_off();
    bench.run(&mut executor);
    assert_eq!(bench.finished(), Some(Ok(())), "{:?}", bench.events);
}

/// Runs `executor` against `charger` until it finishes, the contactor following the
/// request and every drive done on the next cycle; `stop` stops the charge once
/// the charger has delivered power for a while, else the battery fills.
fn against_simulated(executor: &mut Executor, charger: &mut SimCharger, stop: bool) -> Vec<Event> {
    let mut events = Vec::new();
    let (mut lines, mut closed, mut drive): (u8, bool, Option<Report>) = (0, false, None);
    let mut powered = 0;
    let mut now = 0;
    while now < LIMIT_MS {
        let inputs = Inputs {
            now_ms: now,
            pio: charger.respond_at(lines, now).map(|bits| PioSample {
                inputs: bits,
                link: PioLink::Connected,
            }),
            pio_current: true,
            pio_read: now / TICK_MS,
            own_load: Some(false),
            drive,
            transfer: None,
            device_at_goal: true,
            docked: true,
            full_stop: false,
            mode: Mode::Automatic,
            charge_contactor: Some(closed),
        };
        let out = executor.step(&inputs, &mut events);
        if events.iter().any(|e| matches!(e, Event::Finished(_))) {
            break;
        }
        lines = out.lines;
        closed = out.charge;
        drive = out.drive.map(|order| Report {
            id: order.id,
            progress: if drive.is_some_and(|r| r.id == order.id) {
                Progress::Done
            } else {
                Progress::Running
            },
        });
        if charger.output().load(std::sync::atomic::Ordering::Acquire) {
            powered += 1;
            if powered == 50 {
                if stop {
                    executor.stop_charge();
                } else {
                    charger
                        .done()
                        .store(true, std::sync::atomic::Ordering::Release);
                }
            }
        }
        now += TICK_MS;
    }
    events
}

#[test]
fn the_standard_charger_charges_against_its_simulated_charger() {
    for stop in [false, true] {
        let plan = charge_plan();
        let mut charger = SimCharger::new(&plan).unwrap();
        let mut executor = Executor::new(plan, 0).unwrap();
        let events = against_simulated(&mut executor, &mut charger, stop);
        assert!(
            events.contains(&Event::Finished(Ok(()))),
            "stopped {stop}: {events:?}"
        );
        assert!(!charger.output().load(std::sync::atomic::Ordering::Acquire));
    }
}

/// A simulated charger that stalls before it releases the robot keeps it docked.
#[test]
fn a_simulated_charger_that_never_releases_keeps_the_robot_docked() {
    let plan = charge_plan();
    let mut charger = SimCharger::new(&plan)
        .unwrap()
        .with_scenario(Scenario::StallAt(5));
    let mut executor = Executor::new(plan, 0).unwrap();
    let events = against_simulated(&mut executor, &mut charger, false);
    assert!(
        matches!(events.last(), Some(Event::Finished(Err(f))) if f.step == 5),
        "{events:?}"
    );
    assert!(executor.is_over());
}

#[test]
fn a_run_either_moves_a_payload_or_charges() {
    assert_eq!(
        plan_of(charger_body(), Some(TransferDirection::Receive)),
        Err(ConvertError::Plan(PlanError::WorkMismatch))
    );

    let mut no_signal = charger_body();
    for signal in &mut no_signal.signals.equipment_to_robot {
        if signal.role == Some(SignalRole::Charging) {
            signal.role = None;
        }
    }
    assert_eq!(
        plan_of(no_signal, None),
        Err(ConvertError::Plan(PlanError::NoChargingSignal))
    );

    let mut left_closed = charger_body();
    for stage in &mut left_closed.stages {
        if stage.action == Some(StageAction::ChargeDisconnect) {
            stage.action = None;
        }
    }
    assert_eq!(
        plan_of(left_closed, None),
        Err(ConvertError::Plan(PlanError::ChargeLeftClosed))
    );

    let mut no_charge = charger_body();
    for stage in &mut no_charge.stages {
        if matches!(
            stage.action,
            Some(StageAction::ChargeConnect | StageAction::ChargeDisconnect)
        ) {
            stage.action = None;
        }
    }
    assert_eq!(plan_of(no_charge, None), Err(ConvertError::NoTransfer));

    let mut plan = charge_plan();
    plan.direction = Some(Direction::Receive);
    assert_eq!(plan.check(), Err(PlanError::WorkMismatch));
}

/// A stop on the very cycle that first sees the charger's contacts touch is a stop
/// after the touch: no back-out, the release tail, the contactor never asked for.
#[test]
fn a_stop_on_the_cycle_the_contacts_touch_waits_for_the_release() {
    let (mut executor, mut bench) = start();
    bench.run_until(&mut executor, |b| b.charger == Charger::Ready);
    executor.stop_charge();
    let out = bench.cycle(&mut executor);
    assert!(out.at_charger, "held from the touch");
    assert_eq!(bench.drives, vec![DriveTo::Dock]);
    assert!(bench.finished().is_none());
    let mut asked = false;
    while bench.finished().is_none() && bench.now < LIMIT_MS {
        asked |= bench.cycle(&mut executor).charge;
    }
    assert_eq!(bench.finished(), Some(Ok(())), "{:?}", bench.events);
    assert!(!asked, "no contactor for a charge that never began");
    assert!(bench.seen.contains(&Charger::Released));
    assert_eq!(bench.drives, vec![DriveTo::Dock, DriveTo::EntryNode]);

    // People taking the robot over then: released, and no drive out.
    let (mut executor, mut bench) = start();
    bench.run_until(&mut executor, |b| b.charger == Charger::Ready);
    executor.stop_charge_for_people();
    assert!(bench.cycle(&mut executor).at_charger);
    bench.run(&mut executor);
    assert_eq!(bench.finished(), Some(Ok(())), "{:?}", bench.events);
    assert!(bench.seen.contains(&Charger::Released));
    assert_eq!(bench.drives, vec![DriveTo::Dock]);
}

/// A protocol that waits for the release in its undocking step keeps the robot at
/// the charger until the release comes, not from the moment the step begins.
#[test]
fn a_release_awaited_in_the_undocking_step_holds_the_robot_until_it_comes() {
    let mut body = charger_body();
    body.stages[5].action = Some(StageAction::Undock);
    body.stages.pop();
    let plan = plan_of(body, None).unwrap();

    let mut executor = Executor::new(plan.clone(), 0).unwrap();
    let mut bench = Bench::new();
    bench.quirk = Quirk::Holds;
    bench.run_until(&mut executor, Bench::charging);
    executor.stop_charge();
    let out = bench.run_until(&mut executor, |b| b.lines & COMPT != 0);
    assert_eq!(out.step, Some(5));
    assert!(!bench.closed);
    assert!(out.at_charger, "no release yet");
    for _ in 0..50 {
        assert!(bench.cycle(&mut executor).at_charger);
    }
    assert_eq!(bench.drives, vec![DriveTo::Dock]);

    // Released: then it leaves.
    let mut executor = Executor::new(plan, 0).unwrap();
    let mut bench = Bench::new();
    bench.run_until(&mut executor, Bench::charging);
    executor.stop_charge();
    bench.run(&mut executor);
    assert_eq!(bench.finished(), Some(Ok(())), "{:?}", bench.events);
    assert_eq!(bench.drives, vec![DriveTo::Dock, DriveTo::EntryNode]);
}

/// People taking the robot over while a charge already ends, stopped by the fleet
/// first or past its disconnecting step, still get it where it stands once released.
#[test]
fn people_taking_over_a_charge_already_ending_get_the_robot_where_it_stands() {
    let (mut executor, mut bench) = start();
    bench.run_until(&mut executor, Bench::charging);
    executor.stop_charge();
    bench.cycle(&mut executor);
    executor.stop_charge_for_people();
    bench.run(&mut executor);
    assert_eq!(bench.finished(), Some(Ok(())), "{:?}", bench.events);
    assert!(bench.seen.contains(&Charger::Released));
    assert_eq!(bench.drives, vec![DriveTo::Dock]);

    let (mut executor, mut bench) = start();
    bench.run_until(&mut executor, |b| b.charger == Charger::Done);
    executor.stop_charge_for_people();
    bench.run(&mut executor);
    assert_eq!(bench.finished(), Some(Ok(())), "{:?}", bench.events);
    assert!(bench.seen.contains(&Charger::Released));
    assert_eq!(bench.drives, vec![DriveTo::Dock]);
}

/// A run begun at the charger mid-charge, as after a restart there with the
/// contactor still closed and power still on.
fn restarted_mid_charge() -> (Executor, Bench) {
    let (executor, mut bench) = start();
    bench.charger = Charger::Charging { since: 0 };
    bench.seen = vec![bench.charger];
    bench.closed = true;
    bench.lines = CHG_REQ;
    (executor, bench)
}

/// Restarted mid-charge, the robot lowers its lines first and opens the contactor
/// only once the charger's output is off, then charges from the first step.
#[test]
fn a_charge_begun_mid_charge_opens_the_contactor_only_once_the_output_is_off() {
    let (mut executor, mut bench) = restarted_mid_charge();
    let first = bench.cycle(&mut executor);
    assert_eq!(first.lines, 0, "lines down first");
    assert!(first.charge, "the contactor held closed under power");
    bench.run(&mut executor);
    assert_eq!(bench.finished(), Some(Ok(())), "{:?}", bench.events);
    assert!(!bench.broke_live, "never opened under power");
    assert!(bench.seen.contains(&Charger::Stopped));
    assert!(bench.seen.contains(&Charger::Done));
    assert_eq!(bench.drives, vec![DriveTo::Dock, DriveTo::EntryNode]);
}

/// A charger that keeps its output on holds the first step: nothing goes on and
/// nothing drives. The step times out, but the run, over, keeps the contactor
/// closed and the robot standing, saying so, until the output reads off: only then
/// does it end with the step's failure. See ADR-108.
#[test]
fn a_charger_left_giving_power_keeps_the_contactor_closed_past_the_first_steps_time() {
    let (mut executor, mut bench) = restarted_mid_charge();
    bench.quirk = Quirk::Deaf;
    let first_ms = charge_plan().steps[0].timeout_ms;
    while bench.now < 3 * first_ms {
        let at = bench.now;
        let out = bench.cycle(&mut executor);
        assert!(out.charge, "the contactor opened under power at {at} ms");
        assert_eq!(out.charger_live, at >= first_ms, "at {at} ms");
    }
    assert!(bench.finished().is_none(), "{:?}", bench.finished());
    assert!(bench.events.contains(&Event::TimedOut(0)));
    assert!(!bench.events.contains(&Event::StepEntered(1)));

    bench.quirk = Quirk::None;
    let end = bench.run(&mut executor);
    let failure = bench.finished().unwrap().unwrap_err();
    assert_eq!((failure.step, failure.cause), (0, Cause::EquipmentDelay));
    assert!(!bench.broke_live);
    assert!(!end.charge && !end.charger_live);
    assert!(bench.drives.is_empty());
}

/// A contactor that will not open holds the first step, and its time-out is the
/// robot's own.
#[test]
fn a_contactor_that_will_not_open_holds_the_first_step() {
    let (mut executor, mut bench) = start();
    bench.stuck = Some(true);
    bench.closed = true;
    bench.run(&mut executor);
    let failure = bench.finished().unwrap().unwrap_err();
    assert_eq!((failure.step, failure.cause), (0, Cause::RobotAction));
    assert!(!bench.events.contains(&Event::StepEntered(1)));
    assert!(bench.drives.is_empty());
}
