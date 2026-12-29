//! Runs whole handshakes against simulated equipment and a simulated robot.
//!
//! The plans are the standard transfer and load protocols, with masks built the way
//! [`Plan::from_protocol`] builds them, which the last section checks against the
//! seeded bodies. The equipment answers the robot's lines on the very next cycle,
//! the worst case for a step that waits for its own match.

use probe_device::pio::PioAddressError;
use probe_device::{PioAddress, PioLink, PioPeer, PioSample};
use probe_world::protocol::{PinnedProtocol, ProtocolBody, SignalRole, TakenOver};

use probe_fleet_interface::equipment::{
    EquipmentStep, HandshakeCause, HandshakeFailure, PayloadHolder, TransferDirection,
    TransferPhase,
};

use crate::convert::ConvertError;
use crate::dispatch;
use crate::executor::{
    ANSWER_ROUND_TRIP_MS, ActionFailure, Cause, DriveTo, Event, Executor, Failure, Inputs, Mode,
    Order, Outputs, PAUSE_LIMIT_MS, Payload, Phase, Progress, Report, TransferCommand,
};
use crate::plan::{Branch, Direction, Plan, PlanError, Roles, Step, StepAction};
use crate::sim::{Scenario, SimEquipment};

// Robot → equipment.
const VALID: u8 = 1 << 1;
const TR_REQ: u8 = 1 << 2;
const SEND: u8 = 1 << 3;
const RCV: u8 = 1 << 4;
const COMPT: u8 = 1 << 5;
const R_ERROR: u8 = 1 << 7;
// Equipment → robot.
const L_REQ: u8 = 1 << 0;
const U_REQ: u8 = 1 << 1;
const E_SEND: u8 = 1 << 2;
const E_RCV: u8 = 1 << 3;
const MAT: u8 = 1 << 4;
const E_PAUSE: u8 = 1 << 5;
const E_ERROR: u8 = 1 << 6;
/// The request and level-held signals: off unless a step lists them.
const HANDSHAKE: u8 = L_REQ | U_REQ | E_SEND | E_RCV;

const TICK_MS: u64 = 20;

fn step(on: u8, mat_off: bool, outputs: u8, seconds: u64, action: Option<StepAction>) -> Step {
    Step {
        must_on: on,
        must_off: (HANDSHAKE & !on) | if mat_off { MAT } else { 0 },
        outputs,
        timeout_ms: seconds * 1000,
        action,
    }
}

fn peer() -> PioPeer {
    PioPeer::rf(PioAddress::new(b"STK02A").unwrap()).unwrap()
}

fn roles() -> Roles {
    Roles {
        material: MAT,
        pause: E_PAUSE,
        error: E_ERROR,
        robot_error: R_ERROR,
        charging: 0,
        robot_mirror: 0,
        door_open: 0,
        door_closed: 0,
    }
}

/// The standard transfer: the equipment hands the payload to the robot.
fn receive_plan(retries: u8) -> Plan {
    use StepAction::{Dock, Transfer, TransferDone, Undock};
    let held = U_REQ | MAT;
    Plan {
        peer: Some(peer()),
        active_low: false,
        direction: Some(Direction::Receive),
        roles: roles(),
        steps: vec![
            step(0, false, 0, 10, None),
            step(0, false, VALID, 60, None),
            step(held, false, VALID, 180, None),
            step(held, false, VALID | TR_REQ, 300, Some(Dock)),
            step(held, false, VALID | TR_REQ | RCV, 60, None),
            step(
                held | E_SEND,
                false,
                VALID | TR_REQ | RCV,
                60,
                Some(Transfer),
            ),
            step(U_REQ, true, VALID | TR_REQ | RCV, 300, None),
            step(U_REQ, true, VALID, 60, Some(TransferDone)),
            step(U_REQ, true, VALID | COMPT, 300, Some(Undock)),
            step(0, true, VALID | COMPT, 10, None),
            step(0, true, 0, 10, None),
        ],
        branches: Vec::new(),
        retries,
        pause_limit_ms: PAUSE_LIMIT_MS,
        waits_for_people: false,
    }
}

/// The standard load: the robot hands the payload to the equipment.
fn deliver_plan() -> Plan {
    use StepAction::{Dock, Transfer, TransferDone, Undock};
    Plan {
        peer: Some(peer()),
        active_low: false,
        direction: Some(Direction::Deliver),
        roles: roles(),
        steps: vec![
            step(0, false, 0, 10, None),
            step(0, false, VALID, 60, None),
            step(L_REQ, true, VALID, 180, None),
            step(L_REQ, true, VALID | TR_REQ, 300, Some(Dock)),
            step(L_REQ | E_RCV, true, VALID | TR_REQ, 60, None),
            step(
                L_REQ | E_RCV,
                true,
                VALID | TR_REQ | SEND,
                60,
                Some(Transfer),
            ),
            step(L_REQ | MAT, false, VALID | TR_REQ | SEND, 300, None),
            step(L_REQ | MAT, false, VALID, 60, Some(TransferDone)),
            step(L_REQ | MAT, false, VALID | COMPT, 300, Some(Undock)),
            step(MAT, false, VALID | COMPT, 10, None),
            step(0, false, 0, 10, None),
        ],
        branches: Vec::new(),
        retries: 0,
        pause_limit_ms: PAUSE_LIMIT_MS,
        waits_for_people: false,
    }
}

/// What the equipment does wrong, if anything.
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent switches of a test fixture"
)]
#[derive(Debug, Clone, Copy, Default)]
struct Script {
    /// Never answers the robot's VALID.
    never_ready: bool,
    /// Falls silent once the payload starts to move.
    drops_link_mid_transfer: bool,
    /// Raises its error once the robot's RCV is up.
    error_on_rcv: bool,
    /// Holds its pause for this many ms once it raises its request.
    pause_ms: u64,
    /// The first docking lands outside the tolerance.
    first_dock_off: bool,
}

/// The equipment, the robot's drive and transfer device, and the clock.
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent switches of a test fixture"
)]
struct World {
    direction: Direction,
    script: Script,
    now: u64,
    /// The payload is on the equipment.
    on_equipment: bool,
    /// The equipment has raised its request this run.
    requesting: bool,
    pause_from: Option<u64>,
    link: bool,
    robot_lines: u8,
    /// Cycles left until the payload has moved, while the transfer device runs.
    moving: Option<u32>,
    drive: Option<(u32, DriveTo, u32)>,
    /// The last drive order taken up.
    drive_seen: u32,
    drive_report: Option<Report>,
    transfer_report: Option<Report>,
    docks: u32,
    estop: bool,
    /// Who moves the robot: off automatic its drives stand still, and none starts, held
    /// back by whoever sends it.
    mode: Mode,
    /// Drives back to the entry node ordered off automatic.
    outs_off_automatic: u32,
    events: Vec<Event>,
    max_transferring: bool,
}

impl World {
    fn new(direction: Direction, script: Script) -> Self {
        Self {
            direction,
            script,
            now: 0,
            on_equipment: direction == Direction::Receive,
            requesting: false,
            pause_from: None,
            link: true,
            robot_lines: 0,
            moving: None,
            drive: None,
            drive_seen: 0,
            drive_report: None,
            transfer_report: None,
            docks: 0,
            estop: false,
            mode: Mode::Automatic,
            outs_off_automatic: 0,
            events: Vec::new(),
            max_transferring: false,
        }
    }

    fn own_load(&self) -> bool {
        !self.on_equipment
    }

    /// The equipment's answer to the robot's lines.
    fn equipment(&mut self) -> u8 {
        let r = self.robot_lines;
        if r & VALID != 0 && r & COMPT == 0 && !self.script.never_ready {
            if !self.requesting && self.pause_from.is_none() && self.script.pause_ms > 0 {
                self.pause_from = Some(self.now);
            }
            self.requesting = true;
        }
        // The robot's completion or its signals going down ends the equipment's request.
        if r & COMPT != 0 || r & VALID == 0 {
            self.requesting = false;
        }
        let paused = self
            .pause_from
            .is_some_and(|from| self.now < from + self.script.pause_ms);
        let mut bits = if self.on_equipment { MAT } else { 0 };
        if paused {
            bits |= E_PAUSE;
        }
        match self.direction {
            Direction::Receive => {
                if self.requesting {
                    bits |= U_REQ;
                }
                if self.requesting && r & RCV != 0 && self.on_equipment && !paused {
                    bits |= E_SEND;
                }
            }
            Direction::Deliver => {
                if self.requesting {
                    bits |= L_REQ;
                }
                if self.requesting && r & TR_REQ != 0 && !self.on_equipment {
                    bits |= E_RCV;
                }
            }
        }
        if self.script.error_on_rcv && r & RCV != 0 {
            bits |= E_ERROR;
        }
        bits
    }

    fn apply(&mut self, out: &Outputs) {
        self.robot_lines = if out.peer.is_some() { out.lines } else { 0 };
        self.max_transferring |= out.transferring;
        // A drive no longer ordered is given up, on automatic or off it.
        self.drive
            .take_if(|(id, ..)| out.drive.is_none_or(|order| order.id != *id));
        if let Some(order) = out.drive
            && order.id != self.drive_seen
        {
            if self.mode == Mode::Automatic {
                self.drive_seen = order.id;
                self.drive = Some((order.id, order.kind, 3));
            } else {
                self.outs_off_automatic += u32::from(order.kind == DriveTo::EntryNode);
            }
        }
        if let Some(order) = out.transfer
            && self.transfer_report.is_none_or(|r| r.id != order.id)
        {
            match order.kind {
                TransferCommand::Run => {
                    self.moving = Some(4);
                    self.transfer_report = Some(Report {
                        id: order.id,
                        progress: Progress::Running,
                    });
                }
                TransferCommand::Stop | TransferCommand::Home => {
                    self.moving = None;
                    self.transfer_report = Some(Report {
                        id: order.id,
                        progress: Progress::Done,
                    });
                }
            }
        }
    }

    /// Moves the robot and the payload on by one cycle.
    fn advance(&mut self) {
        self.now += TICK_MS;
        if let Some((id, to, left)) = self.drive
            && self.mode == Mode::Automatic
        {
            if left == 0 {
                let progress = if to == DriveTo::Dock {
                    self.docks += 1;
                    if self.script.first_dock_off && self.docks == 1 {
                        Progress::Failed(ActionFailure::PoseTolerance)
                    } else {
                        Progress::Done
                    }
                } else {
                    Progress::Done
                };
                self.drive_report = Some(Report { id, progress });
                self.drive = None;
            } else {
                self.drive = Some((id, to, left - 1));
                self.drive_report = Some(Report {
                    id,
                    progress: Progress::Running,
                });
            }
        }
        if let Some(left) = self.moving {
            if left == 2 && self.script.drops_link_mid_transfer {
                self.link = false;
            }
            if left == 2 {
                // The payload is halfway: the equipment no longer sees it whole.
                self.on_equipment = !self.on_equipment;
            }
            if left == 0 {
                self.moving = None;
                if let Some(r) = self.transfer_report.as_mut() {
                    r.progress = Progress::Done;
                }
            } else {
                self.moving = Some(left - 1);
            }
        }
    }

    fn inputs(&mut self) -> Inputs {
        let bits = self.equipment();
        Inputs {
            now_ms: self.now,
            pio: Some(if self.link {
                PioSample {
                    inputs: bits,
                    link: PioLink::Connected,
                }
            } else {
                PioSample {
                    inputs: 0,
                    link: PioLink::Connecting,
                }
            }),
            pio_current: true,
            pio_read: self.now / TICK_MS,
            own_load: Some(self.own_load()),
            drive: self.drive_report,
            transfer: self.transfer_report,
            device_at_goal: true,
            docked: true,
            full_stop: self.estop,
            mode: self.mode,
            charge_contactor: None,
        }
    }

    /// Cycles until the executor is over or `limit_ms` passes; returns the last outputs.
    fn run(&mut self, executor: &mut Executor, limit_ms: u64) -> Outputs {
        let mut out = executor.step(&self.inputs(), &mut self.events);
        while !executor.is_over() && self.now < limit_ms {
            self.apply(&out);
            self.advance();
            let inputs = self.inputs();
            out = executor.step(&inputs, &mut self.events);
        }
        self.apply(&out);
        out
    }

    fn finished(&self) -> Option<Result<(), Failure>> {
        self.events.iter().find_map(|e| match e {
            Event::Finished(r) => Some(*r),
            _ => None,
        })
    }

    fn entered(&self) -> Vec<u16> {
        self.events
            .iter()
            .filter_map(|e| match e {
                Event::StepEntered(n) => Some(*n),
                _ => None,
            })
            .collect()
    }
}

const HOUR: u64 = 3_600_000;

#[test]
fn a_transfer_runs_every_step_and_ends_with_the_payload_on_the_robot() {
    let mut world = World::new(Direction::Receive, Script::default());
    let mut ex = Executor::new(receive_plan(0), 0).unwrap();
    let out = world.run(&mut ex, HOUR);
    assert_eq!(world.finished(), Some(Ok(())));
    assert_eq!(world.entered(), (0..=10).collect::<Vec<_>>());
    assert!(world.own_load());
    assert_eq!(out.peer, None, "the peer is released");
    assert_eq!(out.lines, 0);
    assert!(world.max_transferring, "the payload was reported moving");
    assert!(!out.transferring);
}

#[test]
fn a_load_runs_every_step_and_ends_with_the_payload_on_the_equipment() {
    let mut world = World::new(Direction::Deliver, Script::default());
    let mut ex = Executor::new(deliver_plan(), 0).unwrap();
    world.run(&mut ex, HOUR);
    assert_eq!(world.finished(), Some(Ok(())));
    assert_eq!(world.entered(), (0..=10).collect::<Vec<_>>());
    assert!(world.on_equipment);
}

#[test]
fn the_robot_lowers_its_signals_only_after_the_equipment_declares_completion() {
    // Step 7 drops RCV; it may begin only once the equipment has dropped SEND and its
    // material (step 6) and the robot's own sensor reads loaded.
    let mut world = World::new(Direction::Receive, Script::default());
    let mut ex = Executor::new(receive_plan(0), 0).unwrap();
    let mut events = Vec::new();
    let mut out = ex.step(&world.inputs(), &mut events);
    while !ex.is_over() {
        world.apply(&out);
        world.advance();
        let inputs = world.inputs();
        out = ex.step(&inputs, &mut events);
        if out.step == Some(7) {
            let bits = inputs.pio.unwrap().inputs;
            assert_eq!(bits & (E_SEND | MAT), 0, "the equipment declared first");
            assert_eq!(inputs.own_load, Some(true));
            assert_eq!(inputs.transfer.unwrap().progress, Progress::Done);
            break;
        }
    }
    assert_eq!(out.lines, VALID);
}

#[test]
fn equipment_that_never_answers_fails_before_the_transfer_with_no_retry() {
    let script = Script {
        never_ready: true,
        ..Script::default()
    };
    let mut world = World::new(Direction::Receive, script);
    let mut ex = Executor::new(receive_plan(2), 0).unwrap();
    let out = world.run(&mut ex, HOUR);
    let failure = world.finished().unwrap().unwrap_err();
    assert_eq!(failure.phase, Phase::Before);
    assert_eq!(failure.step, 2, "the equipment's readiness never comes");
    assert_eq!(
        failure.cause,
        Cause::EquipmentDelay,
        "its material signal is on, so it is talking"
    );
    assert_eq!(failure.retries_used, 0, "not past docking: no retry");
    assert_eq!(world.docks, 0);
    assert_eq!(out.peer, None);
}

#[test]
fn docking_outside_the_tolerance_backs_out_drops_the_lines_and_retries() {
    let script = Script {
        first_dock_off: true,
        ..Script::default()
    };
    let mut world = World::new(Direction::Receive, script);
    let mut ex = Executor::new(receive_plan(1), 0).unwrap();
    world.run(&mut ex, HOUR);
    assert_eq!(world.finished(), Some(Ok(())));
    assert!(world.events.contains(&Event::Retrying { attempt: 1 }));
    assert_eq!(world.docks, 2);
    assert!(world.own_load());
}

#[test]
fn docking_outside_the_tolerance_without_retries_backs_out_and_fails() {
    let script = Script {
        first_dock_off: true,
        ..Script::default()
    };
    let mut world = World::new(Direction::Receive, script);
    let mut ex = Executor::new(receive_plan(0), 0).unwrap();
    let mut events = Vec::new();
    let mut out = ex.step(&world.inputs(), &mut events);
    let mut lines_during_retreat = Vec::new();
    while !ex.is_over() {
        world.apply(&out);
        world.advance();
        let inputs = world.inputs();
        out = ex.step(&inputs, &mut events);
        if matches!(out.drive, Some(o) if o.kind == DriveTo::EntryNode) && out.step.is_none() {
            lines_during_retreat.push(out.lines);
        }
    }
    world.events = events;
    let failure = world.finished().unwrap().unwrap_err();
    assert_eq!(failure.cause, Cause::PoseTolerance);
    assert_eq!(failure.phase, Phase::Before);
    assert_eq!(failure.payload, Payload::Equipment);
    // Backing out keeps the docking step's lines, then drops them at the entry node.
    assert_eq!(lines_during_retreat.first(), Some(&(VALID | TR_REQ)));
    assert_eq!(lines_during_retreat.last(), Some(&0));
    assert_eq!(out.peer, None);
}

#[test]
fn a_link_lost_while_the_payload_moves_is_a_transfer_fault_that_holds_the_lines() {
    let script = Script {
        drops_link_mid_transfer: true,
        ..Script::default()
    };
    let mut world = World::new(Direction::Receive, script);
    let mut ex = Executor::new(receive_plan(3), 0).unwrap();
    world.estop = true; // the safety path latches on the fault
    let out = world.run(&mut ex, HOUR);
    let failure = world.finished().unwrap().unwrap_err();
    assert_eq!(failure.phase, Phase::During);
    assert_eq!(failure.cause, Cause::NoSignal);
    assert_eq!(failure.retries_used, 0, "never retried during the transfer");
    assert!(
        world
            .events
            .contains(&Event::TransferFault(Cause::NoSignal))
    );
    assert!(out.peer.is_some(), "the peer stays for people to sort out");
    assert_eq!(
        out.lines,
        VALID | TR_REQ | RCV | R_ERROR,
        "lines held, the robot's error raised in its emergency stop"
    );
    assert!(out.transferring);
    assert_eq!(
        out.transfer.unwrap().kind,
        TransferCommand::Stop,
        "the transfer device is stopped"
    );
}

#[test]
fn the_equipment_error_fails_at_once_and_is_not_retried() {
    let script = Script {
        error_on_rcv: true,
        ..Script::default()
    };
    let mut world = World::new(Direction::Receive, script);
    let mut ex = Executor::new(receive_plan(3), 0).unwrap();
    world.run(&mut ex, HOUR);
    let failure = world.finished().unwrap().unwrap_err();
    assert_eq!(failure.cause, Cause::Interlock);
    assert_eq!(failure.phase, Phase::Before);
    assert_eq!(failure.step, 4);
    assert_eq!(failure.retries_used, 0);
}

#[test]
fn the_equipment_pause_stops_the_steps_clock() {
    // Step 2 allows 180 s; the equipment pauses 250 s once it raises its request,
    // short of the pause limit.
    let script = Script {
        pause_ms: 250_000,
        ..Script::default()
    };
    let mut world = World::new(Direction::Receive, script);
    let mut ex = Executor::new(receive_plan(0), 0).unwrap();
    world.run(&mut ex, HOUR);
    assert_eq!(world.finished(), Some(Ok(())), "{:?}", world.events);
    assert!(world.now > 250_000);
}

/// One pause that lasts past the pause limit times its step out, the equipment's
/// delay its cause, as the step's own clock would; meanwhile the robot is told the
/// equipment pauses.
#[test]
fn a_pause_past_its_limit_times_the_step_out() {
    let script = Script {
        pause_ms: 400_000,
        ..Script::default()
    };
    let mut world = World::new(Direction::Receive, script);
    let mut ex = Executor::new(receive_plan(0), 0).unwrap();
    assert!(world.run(&mut ex, 100_000).paused, "paused at 100 s");
    world.run(&mut ex, HOUR);
    let failure = world.finished().unwrap().unwrap_err();
    assert_eq!(failure.cause, Cause::EquipmentDelay);
    assert!(
        world.events.contains(&Event::TimedOut(failure.step)),
        "{:?}",
        world.events
    );
    assert!(
        world.now < 400_000,
        "ended at the limit, before the pause: {} ms",
        world.now
    );
    assert!(!ex.step(&world.inputs(), &mut Vec::new()).paused);
}

/// The pause limit a port writes into the protocol copy it sends times a pause
/// out at that limit; a copy that names none keeps the robot's own.
#[test]
fn a_ports_pause_limit_in_its_protocol_times_a_pause_out_at_it() {
    let [transfer, _, _] = seeded_bodies();
    let plan_with = |limit_s: Option<u32>| {
        let protocol = pinned(transfer.clone(), "RF").with_pause_limit(limit_s);
        let mut step = equipment_step(Some(protocol), TransferDirection::Receive);
        step.retries = 0;
        dispatch::plan_for(&step).unwrap().unwrap()
    };

    let script = Script {
        pause_ms: 5_000,
        ..Script::default()
    };
    let mut world = World::new(Direction::Receive, script);
    let mut ex = Executor::new(plan_with(Some(2)), 0).unwrap();
    world.run(&mut ex, HOUR);
    let failure = world.finished().unwrap().unwrap_err();
    assert_eq!(failure.cause, Cause::EquipmentDelay);
    assert!(
        world.events.contains(&Event::TimedOut(failure.step)),
        "{:?}",
        world.events
    );
    assert!(
        world.now < 5_000,
        "ended at the port's 2 s, before the pause: {} ms",
        world.now
    );

    let script = Script {
        pause_ms: 250_000,
        ..Script::default()
    };
    let mut world = World::new(Direction::Receive, script);
    let mut ex = Executor::new(plan_with(None), 0).unwrap();
    world.run(&mut ex, HOUR);
    assert_eq!(world.finished(), Some(Ok(())), "{:?}", world.events);
}

/// The robot waits for a person to finish a transfer where the protocol says so and the
/// two trade signals. A protocol over no medium never has it wait, whatever it says.
#[test]
fn only_a_signalled_protocol_that_says_so_waits_for_people() {
    let [transfer, _, _] = seeded_bodies();
    let signal_less = signal_less::signal_less_body();
    for (body, medium, signalled) in [(transfer, "RF", true), (signal_less, "NONE", false)] {
        for taken_over in [TakenOver::Error, TakenOver::Wait] {
            let body = ProtocolBody {
                taken_over,
                ..body.clone()
            };
            let step = equipment_step(Some(pinned(body, medium)), TransferDirection::Receive);
            let plan = dispatch::plan_for(&step).unwrap().unwrap();
            assert_eq!(
                plan.waits_for_people,
                signalled && taken_over == TakenOver::Wait,
                "{medium} {taken_over:?}"
            );
        }
    }
}

/// A pause the robot sees end only once it has lasted the port's limit times the
/// step out all the same: the cycle that sees the pause gone measures it to that
/// cycle, as the step's clock does, and holds it to the limit. A pause seen gone a
/// cycle sooner is within it.
#[test]
fn a_pause_seen_ending_once_past_its_limit_still_times_the_step_out() {
    let [transfer, _, _] = seeded_bodies();
    let protocol = pinned(transfer, "RF").with_pause_limit(Some(2));
    let mut step = equipment_step(Some(protocol), TransferDirection::Receive);
    step.retries = 0;
    let plan = dispatch::plan_for(&step).unwrap().unwrap();

    for (pause_ms, past) in [(2_000, true), (2_000 - TICK_MS, false)] {
        let script = Script {
            pause_ms: HOUR,
            ..Script::default()
        };
        let mut world = World::new(Direction::Receive, script);
        let mut ex = Executor::new(plan.clone(), 0).unwrap();
        // Each step times its own pause: find the cycle where the step the pause
        // holds up first showed it, then end the equipment's pause `pause_ms` on.
        let mut shown: Option<(Option<u16>, u64)> = None;
        let mut out = ex.step(&world.inputs(), &mut world.events);
        while world.now < 500 {
            if out.paused && shown.is_none_or(|(step, _)| step != out.step) {
                shown = Some((out.step, world.now));
            }
            world.apply(&out);
            world.advance();
            out = ex.step(&world.inputs(), &mut world.events);
        }
        let (_, from) = shown.expect("the equipment paused");
        world.script.pause_ms = from + pause_ms - world.pause_from.unwrap();
        while !ex.is_over() && world.now < HOUR {
            world.apply(&out);
            world.advance();
            out = ex.step(&world.inputs(), &mut world.events);
        }
        let finished = world.finished().unwrap();
        if past {
            let failure = finished.unwrap_err();
            assert_eq!(failure.cause, Cause::EquipmentDelay, "{pause_ms} ms");
            assert!(
                world.events.contains(&Event::TimedOut(failure.step)),
                "{:?}",
                world.events
            );
        } else {
            assert_eq!(finished, Ok(()), "{pause_ms} ms: {:?}", world.events);
        }
    }
}

#[test]
fn no_link_at_the_contact_node_fails_with_no_signal() {
    let mut world = World::new(Direction::Receive, Script::default());
    world.link = false;
    let mut ex = Executor::new(receive_plan(1), 0).unwrap();
    let out = world.run(&mut ex, HOUR);
    let failure = world.finished().unwrap().unwrap_err();
    assert_eq!(failure.step, 0);
    assert_eq!(failure.cause, Cause::NoSignal);
    assert_eq!(world.now, 10_000, "the first step's time");
    assert_eq!(out.peer, None);
}

/// The first cycle of a [`receive_plan`] run, on the step's first lines; the
/// sample shows the equipment ready for it.
fn first_receive_cycle(ex: &mut Executor, events: &mut Vec<Event>) -> Inputs {
    let input = Inputs {
        now_ms: 0,
        pio: Some(equipment(MAT)),
        pio_current: true,
        pio_read: 0,
        own_load: Some(false),
        drive: None,
        transfer: None,
        device_at_goal: true,
        docked: true,
        full_stop: false,
        mode: Mode::Automatic,
        charge_contactor: None,
    };
    assert_eq!(ex.step(&input, events).step, Some(0));
    input
}

/// What the equipment shows before the robot's lines for a step were written, or
/// within the round trip after, is no answer to the step: the equipment answers
/// late. The answer is the first sample read once the round trip has passed. See
/// ADR-108.
#[test]
fn a_step_takes_its_answer_only_once_a_sample_after_its_lines_has_stood_the_round_trip() {
    let mut ex = Executor::new(receive_plan(0), 0).unwrap();
    let mut events = Vec::new();
    let mut input = first_receive_cycle(&mut ex, &mut events);

    input.pio_current = false;
    for _ in 0..5 {
        input.now_ms += TICK_MS;
        input.pio_read += 1;
        let out = ex.step(&input, &mut events);
        assert_eq!(
            out.step,
            Some(0),
            "read before the step's lines at {}",
            input.now_ms
        );
    }

    input.pio_current = true;
    let current_from = input.now_ms + TICK_MS;
    let left_at = loop {
        input.now_ms += TICK_MS;
        input.pio_read += 1;
        if ex.step(&input, &mut events).step != Some(0) {
            break input.now_ms;
        }
        assert!(input.now_ms < current_from + 10 * ANSWER_ROUND_TRIP_MS);
    };
    assert!(
        left_at > current_from + ANSWER_ROUND_TRIP_MS,
        "answered at {left_at}, on a read no later than the round trip from {current_from}"
    );
    assert_eq!(left_at, current_from + ANSWER_ROUND_TRIP_MS + TICK_MS);
}

/// A sample read after the step's lines but before the round trip passed is no
/// answer however long it is seen again, as when the PIO module's device thread
/// lags and its last sample stands: only a read after the round trip is. A stale
/// sample read since answers nothing either. See ADR-108.
#[test]
fn a_sample_read_inside_the_round_trip_is_no_answer_when_seen_again_later() {
    let mut ex = Executor::new(receive_plan(0), 0).unwrap();
    let mut events = Vec::new();
    let mut input = first_receive_cycle(&mut ex, &mut events);
    input.pio_read = 1;
    for _ in 0..3 * ANSWER_ROUND_TRIP_MS / TICK_MS {
        input.now_ms += TICK_MS;
        assert_eq!(
            ex.step(&input, &mut events).step,
            Some(0),
            "the read inside the round trip, seen again at {}",
            input.now_ms
        );
    }

    input.now_ms += TICK_MS;
    input.pio_read += 1;
    input.pio_current = false;
    assert_eq!(
        ex.step(&input, &mut events).step,
        Some(0),
        "a new read that is stale"
    );

    input.now_ms += TICK_MS;
    input.pio_read += 1;
    input.pio_current = true;
    assert_eq!(
        ex.step(&input, &mut events).step,
        Some(1),
        "a read after the round trip"
    );
}

#[test]
fn an_active_low_plan_inverts_at_the_lines() {
    let mut plan = receive_plan(0);
    plan.active_low = true;
    let mut ex = Executor::new(plan, 0).unwrap().with_answer_round_trip_ms(0);
    let mut events = Vec::new();
    // Every equipment line high = nothing asserted.
    let inputs = Inputs {
        now_ms: 0,
        pio: Some(PioSample {
            inputs: 0xFF,
            link: PioLink::Connected,
        }),
        pio_current: true,
        pio_read: 0,
        own_load: Some(false),
        drive: None,
        transfer: None,
        device_at_goal: true,
        docked: true,
        full_stop: false,
        mode: Mode::Automatic,
        charge_contactor: None,
    };
    let out = ex.step(&inputs, &mut events);
    assert_eq!(out.step, Some(0));
    assert_eq!(out.lines, 0xFF, "nothing raised = every line high");
    let out = ex.step(
        &Inputs {
            now_ms: TICK_MS,
            ..inputs
        },
        &mut events,
    );
    assert_eq!(out.step, Some(1));
    assert_eq!(out.lines, !VALID);
}

#[test]
fn a_branch_is_taken_on_the_equipments_answer_and_an_ambiguous_one_waits() {
    let mut plan = receive_plan(0);
    let tail = plan.steps.split_off(3);
    plan.branches = vec![
        Branch {
            when: U_REQ | MAT,
            opposite: false,
            steps: tail.clone(),
        },
        Branch {
            when: L_REQ,
            opposite: false,
            steps: vec![step(L_REQ, true, VALID, 10, None)],
        },
    ];
    let mut world = World::new(Direction::Receive, Script::default());
    let mut ex = Executor::new(plan.clone(), 0).unwrap();
    world.run(&mut ex, HOUR);
    assert_eq!(world.finished(), Some(Ok(())));
    assert_eq!(world.entered(), (0..=10).collect::<Vec<_>>());

    // Both branches pick: the step waits and times out.
    plan.branches[1].when = U_REQ;
    let mut world = World::new(Direction::Receive, Script::default());
    let mut ex = Executor::new(plan, 0).unwrap();
    world.run(&mut ex, HOUR);
    let failure = world.finished().unwrap().unwrap_err();
    assert_eq!(failure.step, 2);
    assert_eq!(failure.cause, Cause::EquipmentDelay);
    assert_eq!(failure.branch, None);
}

#[test]
fn plans_without_steps_or_with_an_unpickable_branch_are_refused() {
    let mut plan = receive_plan(0);
    plan.branches = vec![Branch {
        when: 0,
        opposite: false,
        steps: Vec::new(),
    }];
    assert_eq!(
        Executor::new(plan, 0).unwrap_err(),
        PlanError::UnpickableBranch(0)
    );
    let mut plan = receive_plan(0);
    plan.steps.clear();
    assert_eq!(Executor::new(plan, 0).unwrap_err(), PlanError::NoSteps);
}

/// The standard bidirectional protocol: the robot says it is ready in the shared
/// steps, and the equipment's request picks the load or the transfer branch.
fn bidirectional_plan(direction: Direction) -> Plan {
    let mut plan = receive_plan(0);
    let transfer = plan.steps.split_off(2);
    let load = deliver_plan().steps.split_off(2);
    plan.direction = Some(direction);
    plan.branches = vec![
        Branch {
            when: L_REQ,
            opposite: false,
            steps: load,
        },
        Branch {
            when: U_REQ,
            opposite: false,
            steps: transfer,
        },
    ];
    plan
}

#[test]
fn the_equipments_request_after_the_robot_is_ready_picks_the_branch() {
    // The request no longer matches "robot ready", which names no request: it is
    // that step's answer and the branch's first step's expectation at once.
    for direction in [Direction::Receive, Direction::Deliver] {
        let mut world = World::new(direction, Script::default());
        let mut ex = Executor::new(bidirectional_plan(direction), 0)
            .unwrap()
            .with_answer_round_trip_ms(0);
        world.run(&mut ex, HOUR);
        assert_eq!(
            world.finished(),
            Some(Ok(())),
            "{direction:?}: {:?}",
            world.events
        );
        assert_eq!(world.entered(), (0..=10).collect::<Vec<_>>());
        assert_eq!(world.on_equipment, direction == Direction::Deliver);
    }
}

#[test]
fn a_request_without_the_rest_of_the_branchs_expectation_is_not_yet_an_answer() {
    let mut ex = Executor::new(bidirectional_plan(Direction::Receive), 0)
        .unwrap()
        .with_answer_round_trip_ms(0);
    let mut events = Vec::new();
    let mut input = Inputs {
        now_ms: 0,
        pio: Some(equipment(MAT)),
        pio_current: true,
        pio_read: 0,
        own_load: Some(false),
        drive: None,
        transfer: None,
        device_at_goal: true,
        docked: true,
        full_stop: false,
        mode: Mode::Automatic,
        charge_contactor: None,
    };
    ex.step(&input, &mut events);
    input.now_ms += TICK_MS;
    assert_eq!(ex.step(&input, &mut events).step, Some(1));
    // The transfer branch also expects the material.
    input.now_ms += TICK_MS;
    input.pio = Some(equipment(U_REQ));
    assert_eq!(ex.step(&input, &mut events).step, Some(1));
    input.now_ms += TICK_MS;
    input.pio = Some(equipment(U_REQ | MAT));
    assert_eq!(ex.step(&input, &mut events).step, Some(2));
}

#[test]
fn an_answer_that_two_branches_take_waits_for_the_clock() {
    let mut plan = bidirectional_plan(Direction::Receive);
    plan.branches[0] = Branch {
        when: MAT,
        opposite: false,
        steps: plan.branches[1].steps.clone(),
    };
    let mut world = World::new(Direction::Receive, Script::default());
    let mut ex = Executor::new(plan, 0).unwrap();
    world.run(&mut ex, HOUR);
    let failure = world.finished().unwrap().unwrap_err();
    assert_eq!(failure.step, 1);
    assert_eq!(failure.cause, Cause::EquipmentDelay);
    assert_eq!(failure.branch, None);
}

// ── Against the plan's own simulated equipment ─────────────────────────

fn run_sim(plan: &Plan, scenario: Scenario) -> (Vec<Event>, Outputs, bool) {
    run_sim_on(plan, scenario, None)
}

/// Runs `plan` against [`SimEquipment`] taking `branch`, with a robot whose drive
/// takes two cycles and whose transfer device moves the payload in four; returns
/// the events, the last outputs and whether the payload ended on the equipment.
fn run_sim_on(
    plan: &Plan,
    scenario: Scenario,
    branch: Option<usize>,
) -> (Vec<Event>, Outputs, bool) {
    run_sim_timed(plan, scenario, branch, 0)
}

/// [`run_sim_on`] against equipment showing each change of its lines
/// `response_ms` after deciding on it.
fn run_sim_timed(
    plan: &Plan,
    scenario: Scenario,
    branch: Option<usize>,
    response_ms: u64,
) -> (Vec<Event>, Outputs, bool) {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    let material = Arc::new(AtomicBool::new(plan.direction == Some(Direction::Receive)));
    let mut equipment = SimEquipment::new(plan, material.clone())
        .with_scenario(scenario)
        .with_response_ms(response_ms);
    if let Some(branch) = branch {
        equipment = equipment.with_branch(branch);
    }
    let mut ex = Executor::new(plan.clone(), 0).unwrap();
    let mut events = Vec::new();
    let (mut drive_report, mut transfer_report) = (None, None);
    // (order id, cycles left)
    let mut drive_left: Option<(u32, u32)> = None;
    let mut moving: Option<(u32, u32)> = None;
    let (mut drive_seen, mut transfer_seen) = (0, 0);
    let mut lines = 0;
    let mut now = 0;
    loop {
        let pio = Some(match equipment.respond_at(lines, now) {
            Some(bits) => PioSample {
                inputs: bits,
                link: PioLink::Connected,
            },
            None => PioSample {
                inputs: 0,
                link: PioLink::Connecting,
            },
        });
        let inputs = Inputs {
            now_ms: now,
            pio,
            pio_current: true,
            pio_read: now / TICK_MS,
            own_load: Some(!material.load(Ordering::Acquire)),
            drive: drive_report,
            transfer: transfer_report,
            device_at_goal: true,
            docked: true,
            full_stop: false,
            mode: Mode::Automatic,
            charge_contactor: None,
        };
        let out = ex.step(&inputs, &mut events);
        if ex.is_over() || now > HOUR {
            return (events, out, material.load(Ordering::Acquire));
        }
        lines = if out.peer.is_some() { out.lines } else { 0 };
        if let Some(order) = out.drive
            && order.id != drive_seen
        {
            drive_seen = order.id;
            drive_left = Some((order.id, 2));
        }
        if let Some(order) = out.transfer
            && order.id != transfer_seen
        {
            transfer_seen = order.id;
            if order.kind == TransferCommand::Run {
                moving = Some((order.id, 4));
            }
            transfer_report = Some(Report {
                id: order.id,
                progress: if order.kind == TransferCommand::Run {
                    Progress::Running
                } else {
                    Progress::Done
                },
            });
        }
        now += TICK_MS;
        if let Some((id, left)) = drive_left {
            let progress = if left == 0 {
                drive_left = None;
                Progress::Done
            } else {
                drive_left = Some((id, left - 1));
                Progress::Running
            };
            drive_report = Some(Report { id, progress });
        }
        if let Some((id, left)) = moving {
            if left == 2 {
                let on = material.load(Ordering::Acquire);
                material.store(!on, Ordering::Release);
            }
            if left == 0 {
                moving = None;
                transfer_report = Some(Report {
                    id,
                    progress: Progress::Done,
                });
            } else {
                moving = Some((id, left - 1));
            }
        }
    }
}

fn finished(events: &[Event]) -> Option<Result<(), Failure>> {
    events.iter().find_map(|e| match e {
        Event::Finished(r) => Some(*r),
        _ => None,
    })
}

#[test]
fn the_standard_protocols_run_to_the_end_against_their_simulated_equipment() {
    let (events, out, on_equipment) = run_sim(&receive_plan(0), Scenario::Normal);
    assert_eq!(finished(&events), Some(Ok(())), "{events:?}");
    assert!(!on_equipment, "the payload is on the robot");
    assert_eq!(out.peer, None);

    let (events, _, on_equipment) = run_sim(&deliver_plan(), Scenario::Normal);
    assert_eq!(finished(&events), Some(Ok(())), "{events:?}");
    assert!(on_equipment, "the payload is on the equipment");
}

/// Equipment that answers each step a control cycle late, as real equipment
/// does, still takes a standard pick and drop to their ends.
#[test]
fn the_standard_protocols_run_to_the_end_against_equipment_answering_late() {
    let (events, _, on_equipment) = run_sim_timed(&receive_plan(0), Scenario::Normal, None, 200);
    assert_eq!(finished(&events), Some(Ok(())), "{events:?}");
    assert!(!on_equipment, "the payload is on the robot");

    let (events, _, on_equipment) = run_sim_timed(&deliver_plan(), Scenario::Normal, None, 200);
    assert_eq!(finished(&events), Some(Ok(())), "{events:?}");
    assert!(on_equipment, "the payload is on the equipment");
}

/// A response time holds each change of the equipment's lines back that long and
/// changes nothing else: once shown, the lines are those the equipment decided on.
/// Its first answer, the lines it stands with, shows at once.
#[test]
fn simulated_equipment_shows_a_change_of_its_lines_once_its_response_time_is_over() {
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    let plan = receive_plan(0);
    let mut late = SimEquipment::new(&plan, Arc::new(AtomicBool::new(true))).with_response_ms(200);
    let mut prompt = SimEquipment::new(&plan, Arc::new(AtomicBool::new(true)));

    let standing = prompt.respond(0);
    assert_eq!(
        late.respond_at(0, 1_000),
        standing,
        "the first answer shows at once"
    );

    let asked = plan.to_lines(plan.steps[1].outputs);
    let decided = prompt.respond(asked);
    assert_ne!(decided, standing, "the step changes the equipment's lines");
    assert_eq!(late.respond_at(asked, 1_020), standing);
    assert_eq!(
        late.respond_at(asked, 1_200),
        standing,
        "180 ms after deciding"
    );
    assert_eq!(
        late.respond_at(asked, 1_220),
        decided,
        "200 ms after deciding"
    );
    assert_eq!(late.respond_at(asked, 1_240), decided);
}

/// With a response time of zero the equipment answers at the clock as it does
/// without one.
#[test]
fn simulated_equipment_without_a_response_time_answers_on_the_cycle_it_reads() {
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    let plan = receive_plan(0);
    let mut timed = SimEquipment::new(&plan, Arc::new(AtomicBool::new(true))).with_response_ms(0);
    let mut untimed = SimEquipment::new(&plan, Arc::new(AtomicBool::new(true)));
    for (k, step) in plan.steps.iter().enumerate().take(4) {
        let lines = plan.to_lines(step.outputs);
        let now = u64::try_from(k).unwrap() * TICK_MS;
        assert_eq!(
            timed.respond_at(lines, now),
            untimed.respond(lines),
            "step {k}"
        );
    }
}

#[test]
fn simulated_equipment_that_stalls_errs_or_falls_silent_fails_the_handshake_its_way() {
    // Never ready: the robot waits in step 2 and fails before docking, no retry.
    let (events, ..) = run_sim(&receive_plan(1), Scenario::StallAt(2));
    let failure = finished(&events).unwrap().unwrap_err();
    assert_eq!((failure.step, failure.phase), (2, Phase::Before));
    assert_eq!(failure.retries_used, 0);

    // Never declares the transfer done: the payload had moved, so an emergency.
    let (events, out, _) = run_sim(&receive_plan(1), Scenario::StallAt(6));
    let failure = finished(&events).unwrap().unwrap_err();
    assert_eq!((failure.step, failure.phase), (6, Phase::During));
    assert!(events.iter().any(|e| matches!(e, Event::TransferFault(_))));
    assert!(out.transferring);

    // Its error once the robot is ready to receive: no retry.
    let (events, ..) = run_sim(&receive_plan(1), Scenario::ErrorAt(4));
    let failure = finished(&events).unwrap().unwrap_err();
    assert_eq!(failure.cause, Cause::Interlock);
    assert_eq!(failure.retries_used, 0);

    // Out of reach at the entry node.
    let (events, ..) = run_sim(&receive_plan(1), Scenario::Silent);
    let failure = finished(&events).unwrap().unwrap_err();
    assert_eq!((failure.step, failure.cause), (0, Cause::NoSignal));
}

#[test]
fn simulated_equipment_picks_its_branch_of_the_standard_bidirectional_protocol() {
    let plan = bidirectional_plan(Direction::Receive);
    let (events, _, on_equipment) = run_sim_on(&plan, Scenario::Normal, Some(1));
    assert_eq!(finished(&events), Some(Ok(())), "{events:?}");
    assert!(!on_equipment, "the payload is on the robot");

    let plan = bidirectional_plan(Direction::Deliver);
    let (events, _, on_equipment) = run_sim_on(&plan, Scenario::Normal, Some(0));
    assert_eq!(finished(&events), Some(Ok(())), "{events:?}");
    assert!(on_equipment, "the payload is on the equipment");

    // Equipment that has chosen nothing never raises a request.
    let plan = bidirectional_plan(Direction::Receive);
    let (events, ..) = run_sim_on(&plan, Scenario::Normal, None);
    let failure = finished(&events).unwrap().unwrap_err();
    assert_eq!((failure.step, failure.branch), (1, None));
}

#[test]
fn simulated_equipment_with_inverted_lines_keeps_the_protocol() {
    let mut plan = receive_plan(0);
    plan.active_low = true;
    let (events, ..) = run_sim(&plan, Scenario::Normal);
    assert_eq!(finished(&events), Some(Ok(())), "{events:?}");
}

// ── Failures around the docking, cycle by cycle ─────────────────────────

/// Steps a receive `plan` up to the cycle that orders the docking, with the
/// equipment holding its request and material and the robot reading empty.
fn dock_started(plan: Plan) -> (Executor, Inputs, Outputs, Vec<Event>) {
    let mut ex = Executor::new(plan, 0).unwrap().with_answer_round_trip_ms(0);
    let mut events = Vec::new();
    let mut input = Inputs {
        now_ms: 0,
        pio: Some(equipment(MAT)),
        pio_current: true,
        pio_read: 0,
        own_load: Some(false),
        drive: None,
        transfer: None,
        device_at_goal: true,
        docked: true,
        full_stop: false,
        mode: Mode::Automatic,
        charge_contactor: None,
    };
    let mut out = ex.step(&input, &mut events);
    for bits in [MAT, MAT, U_REQ | MAT, U_REQ | MAT] {
        input.now_ms += TICK_MS;
        input.pio = Some(equipment(bits));
        out = ex.step(&input, &mut events);
    }
    assert_eq!(out.step, Some(3));
    assert_eq!(out.drive.unwrap().kind, DriveTo::Dock);
    (ex, input, out, events)
}

fn report(order: Option<Order<DriveTo>>, progress: Progress) -> Report {
    Report {
        id: order.unwrap().id,
        progress,
    }
}

fn equipment(bits: u8) -> PioSample {
    PioSample {
        inputs: bits,
        link: PioLink::Connected,
    }
}

/// Makes the docking fail one way, given the docking order's id.
type FailDocking = fn(&mut Inputs, u32);

#[test]
fn a_failure_while_the_robot_is_still_docking_backs_out_with_the_lines_held() {
    // The robot is partway in: the step times out, the equipment errs, or the drive
    // gives up. Each must drive back to the entry node before the lines drop.
    let variants: [(&str, FailDocking); 3] = [
        ("timeout", |input, id| {
            input.now_ms += 300_000;
            input.drive = Some(Report {
                id,
                progress: Progress::Running,
            });
        }),
        ("equipment error", |input, id| {
            input.pio = Some(equipment(U_REQ | MAT | E_ERROR));
            input.drive = Some(Report {
                id,
                progress: Progress::Running,
            });
        }),
        ("drive blocked", |input, id| {
            input.drive = Some(Report {
                id,
                progress: Progress::Failed(ActionFailure::Blocked),
            });
        }),
    ];
    for (name, fail) in variants {
        let (mut ex, mut input, out, mut events) = dock_started(receive_plan(0));
        let docking = out.drive.unwrap();
        input.now_ms += TICK_MS;
        fail(&mut input, docking.id);
        let failed = ex.step(&input, &mut events);
        let returning = failed.drive.unwrap();
        assert_ne!(returning.id, docking.id, "{name}: a new order");
        assert_eq!(returning.kind, DriveTo::EntryNode, "{name}");
        assert_eq!(failed.lines, VALID | TR_REQ, "{name}: lines held");

        input.pio = Some(equipment(U_REQ | MAT));
        input.now_ms += TICK_MS;
        input.drive = Some(report(failed.drive, Progress::Running));
        let on_the_way = ex.step(&input, &mut events);
        assert_eq!(on_the_way.lines, VALID | TR_REQ, "{name}");
        input.now_ms += TICK_MS;
        input.drive = Some(report(failed.drive, Progress::Done));
        let back = ex.step(&input, &mut events);
        assert_eq!(back.lines, 0, "{name}: back, so down");
    }
}

#[test]
fn a_failure_while_docking_halts_with_the_lines_held_when_the_way_back_fails() {
    let (mut ex, mut input, out, mut events) = dock_started(receive_plan(0));
    input.now_ms += TICK_MS;
    input.drive = Some(report(out.drive, Progress::Failed(ActionFailure::Blocked)));
    let failed = ex.step(&input, &mut events);
    input.now_ms += TICK_MS;
    input.drive = Some(report(
        failed.drive,
        Progress::Failed(ActionFailure::Blocked),
    ));
    let halted = ex.step(&input, &mut events);
    assert!(ex.is_over());
    assert_eq!(halted.lines, VALID | TR_REQ | R_ERROR);
    assert!(halted.peer.is_some());
}

/// A lift short of its height stops the robot where it stands: no drive back out,
/// the lines held as they were inside the equipment, and the failure names the lift.
#[test]
fn a_lift_short_of_its_height_halts_where_it_stands() {
    let (mut ex, mut input, out, mut events) = dock_started(receive_plan(1));
    input.now_ms += TICK_MS;
    input.drive = Some(report(
        out.drive,
        Progress::Failed(ActionFailure::LiftHeight),
    ));
    let halted = ex.step(&input, &mut events);
    assert!(ex.is_over(), "no retry");
    assert!(
        halted.drive.is_none_or(|d| d.kind != DriveTo::EntryNode),
        "no drive back out"
    );
    assert_eq!(halted.lines, VALID | TR_REQ | R_ERROR);
    assert!(events.iter().any(|e| matches!(
        e,
        Event::Finished(Err(f)) if f.cause == Cause::LiftHeight
    )));
}

/// A lift stopped short of its height on the transfer halts the same way, even
/// with the payload moving: no transfer fault, no drive back out.
#[test]
fn a_lift_short_of_its_height_on_the_transfer_halts_where_it_stands() {
    let (mut ex, mut input, out, mut events) = transfer_started(receive_plan(1));
    input.now_ms += TICK_MS;
    input.transfer = Some(Report {
        id: out.transfer.unwrap().id,
        progress: Progress::Running,
    });
    input.own_load = Some(true);
    ex.step(&input, &mut events);
    input.now_ms += TICK_MS;
    input.transfer = Some(Report {
        id: out.transfer.unwrap().id,
        progress: Progress::Failed(ActionFailure::LiftHeight),
    });
    let halted = ex.step(&input, &mut events);
    assert!(ex.is_over(), "no retry");
    assert!(
        halted.drive.is_none_or(|d| d.kind != DriveTo::EntryNode),
        "no drive back out"
    );
    assert!(!events.iter().any(|e| matches!(e, Event::TransferFault(_))));
    let failure = finished(&events).unwrap().unwrap_err();
    assert_eq!(failure.cause, Cause::LiftHeight);
    assert_eq!(failure.phase, Phase::During);
}

/// Steps a receive `plan` on from the docking to the cycle that runs the
/// transfer device.
fn transfer_started(plan: Plan) -> (Executor, Inputs, Outputs, Vec<Event>) {
    let (mut ex, mut input, out, mut events) = dock_started(plan);
    input.now_ms += TICK_MS;
    input.drive = Some(report(out.drive, Progress::Done));
    ex.step(&input, &mut events);
    input.pio = Some(equipment(U_REQ | MAT | E_SEND));
    let mut out = ex.step(&input, &mut events);
    while out.transfer.is_none() {
        input.now_ms += TICK_MS;
        out = ex.step(&input, &mut events);
    }
    assert_eq!(out.transfer.unwrap().kind, TransferCommand::Run);
    (ex, input, out, events)
}

/// No payload found once the fork is in, before it lifts: the robot backs out to
/// the entry node and fails without a retry, the payload never having moved.
#[test]
fn no_payload_found_before_the_lift_backs_out_and_is_not_retried() {
    let (mut ex, mut input, out, mut events) = transfer_started(receive_plan(1));
    input.now_ms += TICK_MS;
    input.transfer = Some(Report {
        id: out.transfer.unwrap().id,
        progress: Progress::Failed(ActionFailure::PayloadAbsent),
    });
    let leaving = ex.step(&input, &mut events);
    assert_eq!(leaving.drive.unwrap().kind, DriveTo::EntryNode);
    input.now_ms += TICK_MS;
    input.drive = Some(report(leaving.drive, Progress::Done));
    ex.step(&input, &mut events);
    input.now_ms += TICK_MS;
    input.pio = Some(equipment(MAT));
    ex.step(&input, &mut events);
    let failure = finished(&events).unwrap().unwrap_err();
    assert_eq!(failure.cause, Cause::PayloadAbsent);
    assert_eq!(failure.phase, Phase::Before);
    assert_eq!(failure.retries_used, 0);
    assert!(!events.iter().any(|e| matches!(e, Event::TransferFault(_))));
}

/// A transfer the device has run, reported failed with the sample that first shows
/// the payload left the equipment, failed while the payload moved: the robot stays
/// where it stands with a transfer fault and does not back out. So does one whose
/// link drops as the failure comes.
#[test]
fn a_run_transfer_failing_as_the_payload_moves_halts_where_it_stands() {
    for lost_link in [false, true] {
        let (mut ex, mut input, out, mut events) = transfer_started(receive_plan(0));
        let id = out.transfer.unwrap().id;
        input.now_ms += TICK_MS;
        input.transfer = Some(Report {
            id,
            progress: Progress::Running,
        });
        ex.step(&input, &mut events);
        assert!(!ex.is_over(), "started, not yet moving");

        events.clear();
        input.now_ms += TICK_MS;
        input.pio = (!lost_link).then(|| equipment(U_REQ | E_SEND));
        input.transfer = Some(Report {
            id,
            progress: Progress::Failed(ActionFailure::Blocked),
        });
        let stopped = ex.step(&input, &mut events);
        assert!(ex.is_over(), "lost link {lost_link}");
        assert!(
            stopped.drive.is_none_or(|d| d.kind != DriveTo::EntryNode),
            "lost link {lost_link}: no backing out"
        );
        assert!(
            events.iter().any(|e| matches!(e, Event::TransferFault(_))),
            "lost link {lost_link}"
        );
        assert_eq!(
            finished(&events).unwrap().unwrap_err().phase,
            Phase::During,
            "lost link {lost_link}"
        );
    }
}

/// A place found taken before the robot drives in fails the docking where the
/// robot stands, at the entry node: nothing to drive back out of, no retry.
#[test]
fn a_place_found_taken_before_driving_in_stays_at_the_entry_node_and_is_not_retried() {
    let (mut ex, mut input, out, mut events) = dock_started(receive_plan(1));
    let docking = out.drive.unwrap();
    input.now_ms += TICK_MS;
    input.drive = Some(report(
        out.drive,
        Progress::Failed(ActionFailure::PlaceOccupied),
    ));
    let staying = ex.step(&input, &mut events);
    assert_eq!(staying.drive, Some(docking), "no drive back out");
    input.now_ms += TICK_MS;
    let down = ex.step(&input, &mut events);
    assert_eq!(down.lines, 0, "at the entry node, so down at once");
    input.now_ms += TICK_MS;
    input.pio = Some(equipment(MAT));
    ex.step(&input, &mut events);
    let failure = finished(&events).unwrap().unwrap_err();
    assert_eq!(failure.cause, Cause::PlaceOccupied);
    assert_eq!(failure.retries_used, 0);
}

/// A payload sensor that disagrees after the transfer stops the robot where it
/// stands: no drive back out, and no transfer fault, which is the linked
/// equipment's emergency.
#[test]
fn a_load_that_disagrees_after_the_transfer_halts_where_it_stands() {
    let (mut ex, mut input, out, mut events) = transfer_started(receive_plan(1));
    input.now_ms += TICK_MS;
    input.transfer = Some(Report {
        id: out.transfer.unwrap().id,
        progress: Progress::Failed(ActionFailure::LoadMismatch),
    });
    let halted = ex.step(&input, &mut events);
    assert!(ex.is_over(), "no retry");
    assert!(
        halted.drive.is_none_or(|d| d.kind != DriveTo::EntryNode),
        "no drive back out"
    );
    assert!(!events.iter().any(|e| matches!(e, Event::TransferFault(_))));
    assert_eq!(
        finished(&events).unwrap().unwrap_err().cause,
        Cause::LoadMismatch
    );
}

/// Fails a docking outside its tolerance with the robot's sensor at `own_load`,
/// backs out to read `back_load`, then shows the equipment's `after` bits; returns
/// whether the executor started again.
fn retries_after_backing_out(own_load: Option<bool>, back_load: Option<bool>, after: u8) -> bool {
    let (mut ex, mut input, out, mut events) = dock_started(receive_plan(1));
    input.now_ms += TICK_MS;
    input.own_load = own_load;
    input.drive = Some(report(
        out.drive,
        Progress::Failed(ActionFailure::PoseTolerance),
    ));
    let leaving = ex.step(&input, &mut events);
    input.now_ms += TICK_MS;
    input.own_load = back_load;
    input.drive = Some(report(leaving.drive, Progress::Done));
    ex.step(&input, &mut events);
    input.now_ms += TICK_MS;
    input.pio = Some(equipment(after));
    ex.step(&input, &mut events);
    let again = events.iter().any(|e| matches!(e, Event::Retrying { .. }));
    assert_eq!(!again, ex.is_over(), "{events:?}");
    again
}

#[test]
fn a_retry_needs_both_load_sensors_at_their_starting_state() {
    // At the starting state: the robot reads empty, the equipment holds its material.
    assert!(retries_after_backing_out(Some(false), Some(false), MAT));
    // The robot's sensor reads loaded, or cannot be read, when the docking fails.
    assert!(!retries_after_backing_out(Some(true), Some(false), MAT));
    assert!(!retries_after_backing_out(None, Some(false), MAT));
    // Both read as they started when the docking fails, but not once the robot is
    // back: the payload may have moved meanwhile.
    assert!(!retries_after_backing_out(Some(false), Some(true), MAT));
    assert!(!retries_after_backing_out(Some(false), Some(false), 0));
}

/// The receive plan with its steps from the docking on moved into a branch.
fn branched_receive_plan(retries: u8) -> Plan {
    let mut plan = receive_plan(retries);
    let tail = plan.steps.split_off(3);
    plan.branches = vec![Branch {
        when: U_REQ | MAT,
        opposite: false,
        steps: tail,
    }];
    plan
}

#[test]
fn a_docking_in_a_branch_makes_a_later_timeout_retryable() {
    let (mut ex, mut input, out, mut events) = dock_started(branched_receive_plan(1));
    input.now_ms += TICK_MS;
    input.drive = Some(report(out.drive, Progress::Done));
    assert_eq!(ex.step(&input, &mut events).step, Some(4));
    input.now_ms += TICK_MS;
    assert_eq!(ex.step(&input, &mut events).step, Some(5));
    // The equipment never sends.
    input.now_ms += 60_000;
    let leaving = ex.step(&input, &mut events);
    assert_eq!(leaving.drive.unwrap().kind, DriveTo::EntryNode);
    input.now_ms += TICK_MS;
    input.drive = Some(report(leaving.drive, Progress::Done));
    ex.step(&input, &mut events);
    input.now_ms += TICK_MS;
    input.pio = Some(equipment(MAT));
    let again = ex.step(&input, &mut events);
    assert!(
        events.contains(&Event::Retrying { attempt: 1 }),
        "{events:?}"
    );
    assert_eq!(again.step, Some(1));
}

/// The docking step timing out with the docking's drive reported as `driven`, the
/// equipment having dropped its request once the robot was in: the events up to
/// the robot's next step, once it has backed out to the entry node.
fn docking_step_timed_out(driven: Progress) -> (Vec<Event>, Option<u16>) {
    let (mut ex, mut input, out, mut events) = dock_started(receive_plan(1));
    input.now_ms += TICK_MS;
    input.pio = Some(equipment(MAT));
    input.drive = Some(report(out.drive, driven));
    assert_eq!(ex.step(&input, &mut events).step, Some(3));
    input.now_ms += 300_000;
    let leaving = ex.step(&input, &mut events);
    assert_eq!(leaving.drive.unwrap().kind, DriveTo::EntryNode);
    input.now_ms += TICK_MS;
    input.drive = Some(report(leaving.drive, Progress::Done));
    ex.step(&input, &mut events);
    input.now_ms += TICK_MS;
    let next = ex.step(&input, &mut events);
    (events, next.step)
}

#[test]
fn equipment_signals_lost_on_the_docking_step_once_docked_are_retried() {
    let (events, step) = docking_step_timed_out(Progress::Done);
    assert!(
        events.contains(&Event::Retrying { attempt: 1 }),
        "{events:?}"
    );
    assert_eq!(step, Some(1));
}

#[test]
fn a_docking_step_timing_out_before_the_robot_is_in_is_not_retried() {
    let (events, _) = docking_step_timed_out(Progress::Running);
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, Event::Retrying { .. })),
        "{events:?}"
    );
    assert!(
        events
            .iter()
            .any(|event| matches!(event, Event::Finished(Err(_)))),
        "{events:?}"
    );
}

#[test]
fn backing_out_of_a_docking_in_a_branch_has_the_docking_steps_time() {
    let (mut ex, mut input, out, mut events) = dock_started(branched_receive_plan(1));
    input.now_ms += TICK_MS;
    input.drive = Some(report(
        out.drive,
        Progress::Failed(ActionFailure::PoseTolerance),
    ));
    let leaving = ex.step(&input, &mut events);
    input.now_ms += 11_000;
    input.drive = Some(report(leaving.drive, Progress::Running));
    let still_leaving = ex.step(&input, &mut events);
    assert!(!ex.is_over(), "the docking step allows 300 s: {events:?}");
    assert_eq!(still_leaving.lines, VALID | TR_REQ);
    input.now_ms += 300_000;
    ex.step(&input, &mut events);
    assert!(ex.is_over(), "but not more");
}

// ── From the seeded standard protocols ─────────────────────────────────

/// The standard bodies as the Solution seeds them: transfer, load and
/// bidirectional. The radio templates carry the same bodies.
fn seeded_bodies() -> [ProtocolBody; 3] {
    const SEED: &str = probe_world::seeded::SOLUTION_MIGRATIONS;
    [
        "Probe standard transfer IR",
        "Probe standard load IR",
        "Probe standard bidirectional IR",
    ]
    .map(|name| probe_world::protocol::seeded_body(SEED, name).unwrap())
}

fn pinned(body: ProtocolBody, medium: &str) -> PinnedProtocol {
    PinnedProtocol::new("p-1".into(), 2, medium.into(), false, body)
}

fn radio_plan(
    body: &ProtocolBody,
    direction: Direction,
    retries: u8,
) -> Result<Plan, ConvertError> {
    Plan::from_protocol(
        &pinned(body.clone(), "RF"),
        Some("STK02A"),
        Some(direction),
        retries,
    )
}

#[test]
fn the_seeded_standard_protocols_become_the_plans_the_executor_runs() {
    let [transfer, load, both] = seeded_bodies();
    assert_eq!(
        radio_plan(&transfer, Direction::Receive, 0),
        Ok(receive_plan(0))
    );
    assert_eq!(radio_plan(&load, Direction::Deliver, 0), Ok(deliver_plan()));
    for direction in [Direction::Receive, Direction::Deliver] {
        let mut expected = bidirectional_plan(direction);
        expected.branches[0].opposite = direction == Direction::Receive;
        expected.branches[1].opposite = direction == Direction::Deliver;
        assert_eq!(
            radio_plan(&both, direction, 0),
            Ok(expected),
            "{direction:?}"
        );
    }
    let infrared = Plan::from_protocol(&pinned(transfer, "IR"), None, Some(Direction::Receive), 0);
    assert_eq!(infrared.unwrap().peer, Some(PioPeer::ir()));
}

#[test]
fn the_seeded_standard_protocols_run_to_the_end_against_simulated_equipment() {
    let [transfer, load, both] = seeded_bodies();
    let runs = [
        (radio_plan(&transfer, Direction::Receive, 0), None),
        (radio_plan(&load, Direction::Deliver, 0), None),
        (radio_plan(&both, Direction::Receive, 0), Some(1)),
        (radio_plan(&both, Direction::Deliver, 0), Some(0)),
    ];
    for (plan, branch) in runs {
        let plan = plan.unwrap();
        let (events, _, on_equipment) = run_sim_on(&plan, Scenario::Normal, branch);
        assert_eq!(finished(&events), Some(Ok(())), "{events:?}");
        assert_eq!(on_equipment, plan.direction == Some(Direction::Deliver));
    }
}

#[test]
fn equipment_asking_for_the_other_way_fails_at_once_and_is_not_retried() {
    let [_, _, both] = seeded_bodies();
    // The robot brings a payload; the equipment holds one and asks to hand it over.
    let plan = radio_plan(&both, Direction::Deliver, 2).unwrap();
    let mut ex = Executor::new(plan, 0).unwrap().with_answer_round_trip_ms(0);
    let mut events = Vec::new();
    let mut input = Inputs {
        now_ms: 0,
        pio: Some(equipment(MAT)),
        pio_current: true,
        pio_read: 0,
        own_load: Some(true),
        drive: None,
        transfer: None,
        device_at_goal: true,
        docked: true,
        full_stop: false,
        mode: Mode::Automatic,
        charge_contactor: None,
    };
    ex.step(&input, &mut events);
    input.now_ms += TICK_MS;
    assert_eq!(ex.step(&input, &mut events).step, Some(1));
    input.now_ms += TICK_MS;
    input.pio = Some(equipment(U_REQ | MAT));
    let failed = ex.step(&input, &mut events);
    assert_eq!(failed.step, None, "no waiting for the step's 60 s");
    assert_eq!(failed.drive, None, "not docked, nothing to back out of");
    // Lines down, then the equipment drops its request.
    input.now_ms += TICK_MS;
    assert_eq!(ex.step(&input, &mut events).lines, 0);
    input.now_ms += TICK_MS;
    input.pio = Some(equipment(MAT));
    ex.step(&input, &mut events);
    assert!(ex.is_over());
    assert_eq!(
        finished(&events),
        Some(Err(Failure {
            phase: Phase::Before,
            step: 1,
            branch: Some(1),
            cause: Cause::DirectionMismatch,
            retries_used: 0,
            payload: Payload::Robot,
        }))
    );
}

#[test]
fn a_direction_mismatch_is_not_retried_even_with_both_sensors_at_their_start() {
    // An opposite branch whose first step does not look at the material, so both
    // sensors still read as a receive starts when the equipment picks it.
    let mut plan = bidirectional_plan(Direction::Receive);
    plan.retries = 1;
    plan.branches[0].opposite = true;
    plan.branches[0].steps[0].must_off &= !MAT;
    let mut ex = Executor::new(plan, 0).unwrap().with_answer_round_trip_ms(0);
    let mut events = Vec::new();
    let mut input = Inputs {
        now_ms: 0,
        pio: Some(equipment(MAT)),
        pio_current: true,
        pio_read: 0,
        own_load: Some(false),
        drive: None,
        transfer: None,
        device_at_goal: true,
        docked: true,
        full_stop: false,
        mode: Mode::Automatic,
        charge_contactor: None,
    };
    ex.step(&input, &mut events);
    input.now_ms += TICK_MS;
    ex.step(&input, &mut events);
    input.now_ms += TICK_MS;
    input.pio = Some(equipment(L_REQ | MAT));
    ex.step(&input, &mut events);
    input.pio = Some(equipment(MAT));
    for _ in 0..3 {
        input.now_ms += TICK_MS;
        ex.step(&input, &mut events);
    }
    assert!(ex.is_over(), "{events:?}");
    let failure = finished(&events).unwrap().unwrap_err();
    assert_eq!(failure.cause, Cause::DirectionMismatch);
    assert_eq!(failure.retries_used, 0);
}

#[test]
fn a_protocol_that_cannot_run_is_refused_before_the_handshake() {
    let [transfer, _, both] = seeded_bodies();
    let plan = |body: &ProtocolBody, medium: &str, comm_id: Option<&str>| {
        Plan::from_protocol(
            &pinned(body.clone(), medium),
            comm_id,
            Some(Direction::Receive),
            0,
        )
    };
    assert_eq!(
        plan(&transfer, "RF", None),
        Err(ConvertError::Address(PioAddressError::Empty))
    );
    assert_eq!(
        plan(&transfer, "RF", Some("0123456789ABCDEFG")),
        Err(ConvertError::Address(PioAddressError::TooLong { len: 17 }))
    );
    assert_eq!(
        plan(&transfer, "USB", None),
        Err(ConvertError::UnknownMedium("USB".into()))
    );

    let mut unknown = transfer;
    unknown.stages[2].expect.push("READY".into());
    assert_eq!(
        plan(&unknown, "IR", None),
        Err(ConvertError::UnknownSignal("READY".into()))
    );

    // Without the material's role no branch tells which way it goes.
    let mut unmarked = both.clone();
    for signal in &mut unmarked.signals.equipment_to_robot {
        if signal.role == Some(SignalRole::Material) {
            signal.role = None;
        }
    }
    assert_eq!(
        plan(&unmarked, "IR", None),
        Err(ConvertError::BranchDirectionUnknown("load".into()))
    );

    // A branch naming the material only once the payload has moved: what it says
    // there is the end state, not the start.
    let mut late = both.clone();
    for stage in &mut late.branches[0].stages[..4] {
        stage.expect_off.clear();
    }
    assert_eq!(
        plan(&late, "IR", None),
        Err(ConvertError::BranchDirectionUnknown("load".into()))
    );

    // Only the load branch left, for a run that receives.
    let mut load_only = both;
    load_only.branches.truncate(1);
    assert_eq!(
        plan(&load_only, "IR", None),
        Err(ConvertError::Plan(PlanError::NoBranchForDirection))
    );
}

// ── From a dispatch and back ───────────────────────────────────────────

fn equipment_step(protocol: Option<PinnedProtocol>, direction: TransferDirection) -> EquipmentStep {
    EquipmentStep {
        slot: None,
        midway: false,
        already_docked: false,
        equipment_id: "eq-7".into(),
        port: "p-1".into(),
        contact_node: "n-12".into(),
        level: None,
        contact_offset: None,
        dock_tolerance: None,
        direction: Some(direction),
        protocol,
        comm_id: Some("STK02A".into()),
        retries: 1,
    }
}

#[test]
fn a_dispatch_gives_the_plan_or_no_handshake() {
    let [_, _, both] = seeded_bodies();
    let step = equipment_step(None, TransferDirection::Receive);
    assert_eq!(
        dispatch::plan_for(&step),
        Ok(None),
        "the port runs no handshake"
    );

    for (direction, wire) in [
        (Direction::Receive, TransferDirection::Receive),
        (Direction::Deliver, TransferDirection::Deliver),
    ] {
        let step = equipment_step(Some(pinned(both.clone(), "RF")), wire);
        assert_eq!(
            dispatch::plan_for(&step),
            Ok(Some(radio_plan(&both, direction, 1).unwrap()))
        );
    }

    let no_payload = EquipmentStep {
        direction: None,
        ..equipment_step(Some(pinned(both, "RF")), TransferDirection::Receive)
    };
    assert_eq!(
        dispatch::plan_for(&no_payload),
        Err(ConvertError::NoTransfer)
    );
}

/// A run either moves a payload or charges: a pick at a protocol that charges is
/// refused before the robot moves.
#[test]
fn a_transfer_whose_protocol_charges_is_refused() {
    use probe_world::protocol::StageAction;
    let [mut charging, _, _] = seeded_bodies();
    charging.stages[5].action = Some(StageAction::ChargeConnect);
    let step = equipment_step(Some(pinned(charging, "RF")), TransferDirection::Receive);
    assert_eq!(
        dispatch::plan_for(&step),
        Err(ConvertError::Plan(PlanError::WorkMismatch))
    );
}

#[test]
fn a_failure_is_reported_with_the_branchs_key() {
    let [transfer, _, both] = seeded_bodies();
    let mismatch = Failure {
        phase: Phase::Before,
        step: 1,
        branch: Some(1),
        cause: Cause::DirectionMismatch,
        retries_used: 0,
        payload: Payload::Robot,
    };
    assert_eq!(
        dispatch::report(&mismatch, &pinned(both, "RF")),
        HandshakeFailure {
            phase: TransferPhase::Before,
            stage: 1,
            branch: Some("transfer".into()),
            cause: Some(HandshakeCause::DirectionMismatch),
            retries_used: 0,
            payload: PayloadHolder::Robot,
        }
    );

    let fault = Failure {
        phase: Phase::During,
        step: 6,
        branch: None,
        cause: Cause::NoSignal,
        retries_used: 1,
        payload: Payload::Unknown,
    };
    let reported = dispatch::report(&fault, &pinned(transfer, "RF"));
    assert_eq!(reported.phase, TransferPhase::During);
    assert_eq!(reported.branch, None);
    assert_eq!(reported.cause, Some(HandshakeCause::NoSignal));
    assert_eq!(reported.payload, PayloadHolder::Unknown);
}

/// A bidirectional protocol settles its way before the robot moves, so a shared
/// step that docks or transfers is refused when the task starts, also for a body
/// pinned before saving refused it. A one-way protocol acts in its steps as before.
#[test]
fn a_bidirectional_body_that_acts_in_its_shared_steps_is_refused() {
    use probe_world::protocol::StageAction;
    let [transfer, _, both] = seeded_bodies();
    let last_shared = both.stages.len() - 1;
    for (at, action) in [(0, StageAction::Dock), (last_shared, StageAction::Transfer)] {
        let mut body = both.clone();
        body.stages[at].action = Some(action);
        for branch in &mut body.branches {
            for stage in &mut branch.stages {
                if stage.action == Some(action) {
                    stage.action = None;
                }
            }
        }
        for direction in [Direction::Receive, Direction::Deliver] {
            assert_eq!(
                radio_plan(&body, direction, 0),
                Err(ConvertError::Plan(PlanError::ActionBeforeFork(at))),
                "{action:?} at {at}, {direction:?}"
            );
        }
    }
    assert!(radio_plan(&transfer, Direction::Receive, 0).is_ok());

    let mut plan = bidirectional_plan(Direction::Receive);
    plan.steps[0].action = Some(StepAction::Dock);
    assert_eq!(
        Executor::new(plan, 0).unwrap_err(),
        PlanError::ActionBeforeFork(0)
    );
}

/// A run reports success only once the step awaiting the transfer has seen the
/// device stop with the payload arrived, so a run that starts the transfer must
/// reach that step on every path. Signal steps after the transfer do not stand in
/// for it; a protocol that never transfers is not asked.
#[test]
fn a_run_that_starts_the_transfer_must_await_it() {
    use probe_world::protocol::StageAction;
    let [transfer, load, both] = seeded_bodies();
    for (body, direction) in [(&transfer, Direction::Receive), (&load, Direction::Deliver)] {
        let awaited = body
            .stages
            .iter()
            .position(|s| s.action == Some(StageAction::TransferDone))
            .unwrap();
        for keep in [awaited - 1, awaited] {
            let mut cut = body.clone();
            cut.stages.truncate(keep);
            assert_eq!(
                radio_plan(&cut, direction, 0),
                Err(ConvertError::Plan(PlanError::UnawaitedTransfer)),
                "{direction:?} cut to {keep} stages"
            );
        }
        let mut cut = body.clone();
        cut.stages.truncate(awaited + 1);
        assert!(radio_plan(&cut, direction, 0).is_ok(), "{direction:?}");

        let mut signals_only = body.clone();
        for stage in &mut signals_only.stages {
            stage.action = None;
        }
        assert!(
            radio_plan(&signals_only, direction, 0).is_ok(),
            "{direction:?}"
        );
    }

    let mut one_branch = both;
    for stage in &mut one_branch.branches[1].stages {
        if stage.action == Some(StageAction::TransferDone) {
            stage.action = None;
        }
    }
    assert_eq!(
        radio_plan(&one_branch, Direction::Deliver, 0),
        Err(ConvertError::Plan(PlanError::UnawaitedTransfer))
    );

    let mut plan = receive_plan(0);
    plan.steps.truncate(6);
    assert_eq!(
        Executor::new(plan, 0).unwrap_err(),
        PlanError::UnawaitedTransfer
    );
}

/// Runs a drop that docks outside its tolerance and backs out, with the
/// equipment's material reading `material_after` once the robot is back at the
/// entry node; returns whether the executor retried.
fn retried_after_a_failed_docking(body: &ProtocolBody, material_after: u8) -> bool {
    let plan = radio_plan(body, Direction::Deliver, 1).unwrap();
    let mut ex = Executor::new(plan, 0).unwrap().with_answer_round_trip_ms(0);
    let mut events = Vec::new();
    let mut input = Inputs {
        now_ms: 0,
        pio: Some(equipment(0)),
        pio_current: true,
        pio_read: 0,
        own_load: Some(true),
        drive: None,
        transfer: None,
        device_at_goal: true,
        docked: true,
        full_stop: false,
        mode: Mode::Automatic,
        charge_contactor: None,
    };
    let mut out = ex.step(&input, &mut events);
    for bits in [0, 0, L_REQ, L_REQ] {
        input.now_ms += TICK_MS;
        input.pio = Some(equipment(bits));
        out = ex.step(&input, &mut events);
    }
    assert_eq!(out.drive.unwrap().kind, DriveTo::Dock);
    input.now_ms += TICK_MS;
    input.pio = Some(equipment(L_REQ | material_after));
    input.drive = Some(report(
        out.drive,
        Progress::Failed(ActionFailure::PoseTolerance),
    ));
    let leaving = ex.step(&input, &mut events);
    assert_eq!(leaving.drive.unwrap().kind, DriveTo::EntryNode);
    input.now_ms += TICK_MS;
    input.drive = Some(report(leaving.drive, Progress::Done));
    ex.step(&input, &mut events);
    input.now_ms += TICK_MS;
    input.pio = Some(equipment(material_after));
    ex.step(&input, &mut events);
    events.iter().any(|e| matches!(e, Event::Retrying { .. }))
}

/// A retry needs the equipment's material sensor read at its starting state. A
/// protocol whose signals give no material role leaves it unread, so the drop is
/// not retried whatever the equipment holds; with the role, an empty equipment is
/// retried and a full one is not.
#[test]
fn a_retry_needs_the_equipments_material_role() {
    let [_, load, _] = seeded_bodies();
    let mut roleless = load.clone();
    for signal in &mut roleless.signals.equipment_to_robot {
        if signal.role == Some(SignalRole::Material) {
            signal.role = None;
        }
    }
    assert!(!retried_after_a_failed_docking(&roleless, MAT));
    assert!(!retried_after_a_failed_docking(&roleless, 0));
    assert!(retried_after_a_failed_docking(&load, 0));
    assert!(!retried_after_a_failed_docking(&load, MAT));
}

#[test]
fn an_equipment_scenario_reads_from_its_spec() {
    assert_eq!("normal".parse(), Ok(Scenario::Normal));
    assert_eq!("".parse(), Ok(Scenario::Normal));
    assert_eq!(" silent ".parse(), Ok(Scenario::Silent));
    assert_eq!("stall:3".parse(), Ok(Scenario::StallAt(3)));
    assert_eq!("error:4".parse(), Ok(Scenario::ErrorAt(4)));
    assert_eq!("misplaced".parse(), Ok(Scenario::Misplaced));
    assert_eq!("midway".parse(), Ok(Scenario::Midway));
    for bad in [
        "error",
        "error:x",
        "stall:-1",
        "jam:2",
        "loud",
        "misplaced:1",
    ] {
        assert!(bad.parse::<Scenario>().is_err(), "{bad}");
    }
}

/// Equipment that did not look while the robot passed a step still follows the
/// robot: a robot that finds a step already answered can leave it before the
/// equipment looks again, and equipment keeping the protocol reads where the robot
/// is, not every step it went through on the way.
#[test]
fn simulated_equipment_catches_up_with_a_robot_that_passed_a_step_unseen() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let [transfer, _, _] = seeded_bodies();
    let plan = radio_plan(&transfer, Direction::Receive, 0).unwrap();
    let material = std::sync::Arc::new(AtomicBool::new(true));
    let mut equipment = SimEquipment::new(&plan, std::sync::Arc::clone(&material));
    for step in &plan.steps[..=6] {
        equipment.respond(plan.to_lines(step.outputs));
    }
    // The payload has moved onto the robot.
    material.store(false, Ordering::Release);
    equipment.respond(plan.to_lines(plan.steps[6].outputs));

    let seen = equipment
        .respond(plan.to_lines(plan.steps[8].outputs))
        .map(|lines| plan.from_lines(lines))
        .unwrap();
    let finish = &plan.steps[9];
    assert_eq!(seen & finish.must_on, finish.must_on, "{seen:#010b}");
    assert_eq!(
        seen & finish.must_off,
        0,
        "the equipment let go: {seen:#010b}"
    );
}

mod begun_in_the_dock;
mod charge;
mod door;
mod followed_on;
mod midway;
mod signal_less;
mod taken_over;
