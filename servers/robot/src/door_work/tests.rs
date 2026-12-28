//! Door passes against a simulated door, the runtime's paths played by the test.

use probe_device::{PioLink, PioSample};
use probe_fleet_interface::equipment::{DoorPass, DoorPlace};
use probe_handshake::{DoorCause, SimDoor};
use probe_robot::types::Waypoint;
use probe_robot::{RobotFaultState, RobotModeState, RobotRunState};
use probe_runtime::control_thread::DutySample;
use probe_runtime::pio_binding::PioHeard;
use probe_world::protocol::PinnedProtocol;
use uuid::Uuid;

use super::{CYCLE_MS, DoorCommands, DoorSensed, DoorWork, Stands, in_the_way};

// Robot → door, as the standard door maps them.
const VALID: u8 = 1 << 0;
const HOLD: u8 = 1 << 2;

/// Longer than any run here may take, in ms.
const LIMIT_MS: u64 = 1_200_000;

fn door() -> DoorPass {
    let body = probe_world::seeded::standard_body("Probe standard door RF");
    DoorPass {
        equipment_id: "door-1".into(),
        port: "west".into(),
        before: "n-1".into(),
        after: "n-3".into(),
        protocol: PinnedProtocol::new("p-door".into(), 1, "RF".into(), false, body),
        comm_id: Some("DOOR01".into()),
        retries: 0,
    }
}

/// The route through the door: before it, in it, past it.
fn through() -> Vec<Waypoint> {
    vec![
        Waypoint::new(0.0, 0.0),
        Waypoint::new(2.0, 0.0),
        Waypoint::new(4.0, 0.0),
    ]
}

/// The door, the robot's runtime and the clock, one cycle at a time.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag sets one thing apart for a test"
)]
struct Bench {
    now: u64,
    door: SimDoor,
    lines: u8,
    duty: DutySample,
    /// The path the runtime drives, and the cycles left until it completes.
    driving: Option<(Uuid, u32)>,
    completed: Vec<Uuid>,
    dropped: Vec<Uuid>,
    stopped: Vec<(Uuid, RobotFaultState)>,
    left: bool,
    stands: Stands,
    sent: Vec<Vec<Waypoint>>,
    seen: Vec<DoorCommands>,
    /// The PIO module never writes the lines the work declares.
    stale: bool,
    /// The runtime refuses every path, as one under a stop does.
    refuses: bool,
    /// The PIO module's device thread lags while this is set: the work hears the
    /// first sample read since, `frozen`, again and again, its read count standing.
    freeze: bool,
    frozen: Option<PioHeard>,
    /// How long the runtime takes to take a path up, in ms.
    take_up_ms: u64,
    /// The path sent and not yet taken up, and when it is.
    taking_up: Option<(Uuid, u64)>,
}

impl Bench {
    fn new(cause: Option<DoorCause>) -> Self {
        let plan = probe_handshake::dispatch::door_plan(&door()).unwrap();
        let mut door = SimDoor::new(&plan).unwrap();
        door.set_cause(cause);
        Self {
            now: 0,
            door,
            lines: 0,
            duty: DutySample {
                mode: RobotModeState::Automatic,
                localized: true,
                ..DutySample::START
            },
            driving: None,
            completed: Vec::new(),
            dropped: Vec::new(),
            stopped: Vec::new(),
            left: false,
            stands: Stands::InFront,
            sent: Vec::new(),
            seen: Vec::new(),
            stale: false,
            refuses: false,
            freeze: false,
            frozen: None,
            take_up_ms: 0,
            taking_up: None,
        }
    }

    fn cycle(&mut self, work: &mut DoorWork) -> DoorCommands {
        let heard = self.frozen.unwrap_or(PioHeard {
            sample: self
                .door
                .respond(self.lines, self.now)
                .map(|inputs| PioSample {
                    inputs,
                    link: PioLink::Connected,
                }),
            reads: self.now / CYCLE_MS + 1,
            refused: false,
            stale: self.stale,
            ..PioHeard::default()
        });
        self.frozen = self.freeze.then_some(heard);
        let sensed = DoorSensed {
            now_ms: self.now,
            pio: heard,
            duty: self.duty,
            completed: &self.completed,
            dropped: &self.dropped,
            stopped: &self.stopped,
            left: self.left,
            stands: self.stands,
        };
        let commands = work.cycle(&sensed);
        self.completed.clear();
        self.dropped.clear();
        self.stopped.clear();
        self.lines = commands.pio.lines;
        if commands.cancel_navigation {
            self.driving = None;
            self.duty.task = None;
        }
        if let Some((path, waypoints)) = &commands.navigate {
            self.sent.push(waypoints.clone());
            self.taking_up = Some((*path, self.now + self.take_up_ms));
        }
        if let Some((path, at)) = self.taking_up
            && self.now >= at
        {
            self.taking_up = None;
            if self.duty.mode.is_automatic() && !self.refuses {
                self.driving = Some((path, 100));
                self.duty.task = Some(path);
                self.duty.path = Some((path, 1));
                self.duty.run = RobotRunState::Navigating;
            } else {
                self.dropped.push(path);
            }
        }
        // The robot stands still while a stop, a shut door or its switch holds it.
        if let Some((path, left)) = &mut self.driving
            && self.duty.fault == RobotFaultState::None
            && self.duty.mode.is_automatic()
            && !commands.door_not_open
        {
            *left = left.saturating_sub(1);
            if *left == 0 {
                self.completed.push(*path);
                self.duty.task = None;
                self.duty.run = RobotRunState::Idle;
                self.driving = None;
            }
        }
        self.now += CYCLE_MS;
        self.seen.push(commands.clone());
        commands
    }

    fn run_until(
        &mut self,
        work: &mut DoorWork,
        stop: impl Fn(&DoorCommands) -> bool,
    ) -> DoorCommands {
        loop {
            let commands = self.cycle(work);
            if commands.finished.is_some() || stop(&commands) || self.now > LIMIT_MS {
                return commands;
            }
        }
    }

    /// An emergency stop: the runtime drops the path, as every stop does.
    fn emergency_stop(&mut self) {
        self.duty.fault = RobotFaultState::EmergencyStop;
        self.duty.task = None;
        self.duty.run = RobotRunState::Idle;
        self.driving = None;
    }
}

fn start() -> DoorWork {
    DoorWork::start(&door(), through(), Uuid::new_v4(), 0).unwrap()
}

#[test]
fn a_robot_opens_the_door_drives_through_and_closes_it() {
    let mut work = start();
    let mut bench = Bench::new(None);
    let end = bench.run_until(&mut work, |_| false);

    assert_eq!(end.finished, Some(Ok(())));
    assert_eq!(bench.sent, vec![through()], "one drive through, as drawn");
    assert_eq!(end.pio.lines, 0);
    assert!(!bench.door.is_open());
    assert!(
        !bench
            .seen
            .iter()
            .any(|c| c.door_not_open || c.halted_in_door)
    );
}

/// Samples read before the work's lines were written answer the lines before:
/// the robot never takes the door for open and never drives in. See ADR-108.
#[test]
fn samples_that_answer_the_lines_before_never_send_the_robot_through() {
    let mut work = start();
    let mut bench = Bench::new(None);
    bench.stale = true;
    let end = bench.run_until(&mut work, |_| false);

    assert!(matches!(end.finished, Some(Err(_))), "{:?}", end.finished);
    assert!(bench.sent.is_empty(), "never drove in");
}

/// A lagging device thread leaves the first sample read after the hold for the
/// pass standing. It shows the door open, as the pass waits for, but from before
/// the door acted on the hold: seen again past the round trip, it still does not
/// send the robot in. A new read does. See ADR-108.
#[test]
fn a_sample_seen_again_past_the_round_trip_does_not_send_the_robot_through() {
    let mut work = start();
    let mut bench = Bench::new(None);
    while bench.lines & HOLD == 0 {
        bench.cycle(&mut work);
        assert!(bench.now < LIMIT_MS, "never asked the door to hold");
    }
    assert!(bench.door.is_open());
    assert!(bench.sent.is_empty());

    bench.freeze = true;
    for _ in 0..4 {
        bench.cycle(&mut work);
    }
    assert!(
        bench.sent.is_empty(),
        "drove in on a sample from inside the round trip"
    );

    bench.freeze = false;
    let end = bench.run_until(&mut work, |_| false);
    assert_eq!(end.finished, Some(Ok(())));
    assert_eq!(bench.sent, vec![through()]);
}

#[test]
fn an_emergency_stop_in_the_door_holds_the_lines_and_drives_on_after_the_reset() {
    let mut work = start();
    let mut bench = Bench::new(None);
    bench.run_until(&mut work, |c| c.navigate.is_some());
    bench.cycle(&mut work);

    bench.emergency_stop();
    for _ in 0..50 {
        let held = bench.cycle(&mut work);
        assert_eq!(
            held.pio.lines & HOLD,
            HOLD,
            "the door stays open over the robot"
        );
        assert!(held.finished.is_none());
    }
    bench.duty.fault = RobotFaultState::None;
    let end = bench.run_until(&mut work, |_| false);

    assert_eq!(end.finished, Some(Ok(())));
    assert_eq!(bench.sent.len(), 2, "sent again once reset");
    let again = &bench.sent[1];
    assert_eq!(again.len(), 2, "from the leg the robot stood on");
    assert_eq!(again[0].from, Some((0.0, 0.0)), "driven on along its link");
}

/// Longer than any stage of the standard door may take, in ms.
const AWAY_MS: u64 = 600_000;

/// Goes on with the switch away for [`AWAY_MS`], the robot sent nowhere meanwhile, then
/// on automatic to the end.
fn back_later(work: &mut DoorWork, bench: &mut Bench, told: &str) -> DoorCommands {
    let until = bench.now + AWAY_MS;
    while bench.now < until {
        let waiting = bench.cycle(work);
        assert_eq!(waiting.finished, None, "{told}");
        assert!(waiting.navigate.is_none(), "{told}");
    }
    bench.duty.mode = RobotModeState::Automatic;
    let end = bench.run_until(work, |_| false);
    assert!(
        bench.seen.iter().all(|c| c.stage_timeout.is_none()),
        "{told}: no stage timed out"
    );
    end
}

/// Off automatic the robot waits, before the door or in it, and goes on once it is
/// back, however long that takes. One that stands in the door keeps it open.
#[test]
fn a_switch_off_automatic_only_delays_the_drive_through() {
    for mode in [RobotModeState::Manual, RobotModeState::Unknown] {
        let told = format!("{mode:?}, in front of the door");
        let mut work = start();
        let mut bench = Bench::new(None);
        bench.duty.mode = mode;
        let end = back_later(&mut work, &mut bench, &told);
        assert_eq!(end.finished, Some(Ok(())), "{told}");
        assert_eq!(bench.sent, vec![through()], "{told}");

        let told = format!("{mode:?}, in the door");
        let mut work = start();
        let mut bench = Bench::new(None);
        bench.run_until(&mut work, |c| c.navigate.is_some());
        bench.cycle(&mut work);
        bench.duty.mode = mode;
        assert_eq!(bench.cycle(&mut work).pio.lines & HOLD, HOLD, "{told}");
        let end = back_later(&mut work, &mut bench, &told);
        assert_eq!(end.finished, Some(Ok(())), "{told}");
        assert_eq!(bench.sent, vec![through()], "{told}: driven on, not again");
    }
}

/// A person who moved the robot off its way in the door and turned it back to
/// automatic: it drives no further, and the door is held open over it until a person
/// has seen to it.
#[test]
fn a_robot_moved_off_its_way_in_the_door_halts_there_with_the_door_held() {
    let mut work = start();
    let mut bench = Bench::new(None);
    bench.run_until(&mut work, |c| c.navigate.is_some());
    bench.cycle(&mut work);
    bench.duty.mode = RobotModeState::Manual;
    bench.cycle(&mut work);
    bench.duty.mode = RobotModeState::Automatic;
    bench.duty.awaits_route = true;
    let end = bench.run_until(&mut work, |_| false);

    assert_eq!(end.finished.unwrap().unwrap_err().place, DoorPlace::Inside);
    assert!(end.halted_in_door);
    assert_eq!(end.pio.lines & HOLD, HOLD);
    assert_eq!(bench.sent.len(), 1, "sent through once");
    assert_eq!(bench.duty.task, None, "the path is stopped");
}

/// A person moved the robot from in front of the door before it went in: back on
/// automatic it is not sent through from where it stands. The door is let shut, and
/// the pass is to be begun anew.
#[test]
fn a_robot_moved_from_in_front_of_the_door_is_not_sent_through() {
    let mut work = start();
    let mut bench = Bench::new(None);
    bench.cycle(&mut work);
    bench.duty.mode = RobotModeState::Manual;
    bench.stands = Stands::Elsewhere;
    for _ in 0..500 {
        assert!(
            bench.cycle(&mut work).finished.is_none(),
            "waits off automatic"
        );
    }
    bench.duty.mode = RobotModeState::Automatic;
    let end = bench.run_until(&mut work, |_| false);

    assert_eq!(end.finished, Some(Ok(())));
    assert!(work.turned_back());
    assert!(bench.sent.is_empty(), "sent nowhere");
    assert_eq!(end.pio.lines, 0);
    assert!(!bench.door.is_open());
}

/// A switch turned while the path waits in the runtime's queue has the runtime refuse
/// it: it is sent again, whole, once the robot is back on automatic.
#[test]
fn a_path_refused_for_the_switch_is_sent_again_on_automatic() {
    for mode in [RobotModeState::Manual, RobotModeState::Unknown] {
        let told = format!("{mode:?}");
        let mut work = start();
        let mut bench = Bench::new(None);
        bench.take_up_ms = 3 * CYCLE_MS;
        bench.run_until(&mut work, |c| c.navigate.is_some());
        bench.duty.mode = mode;
        let end = back_later(&mut work, &mut bench, &told);
        assert_eq!(end.finished, Some(Ok(())), "{told}");
        assert_eq!(bench.sent, vec![through(); 2], "{told}");
    }
}

/// One the robot left meanwhile is not sent again.
#[test]
fn a_path_refused_for_the_switch_on_a_task_the_robot_left_is_not_sent_again() {
    let mut work = start();
    let mut bench = Bench::new(None);
    bench.take_up_ms = 3 * CYCLE_MS;
    bench.run_until(&mut work, |c| c.navigate.is_some());
    bench.duty.mode = RobotModeState::Manual;
    bench.left = true;
    let end = bench.run_until(&mut work, |_| false);

    assert!(end.finished.unwrap().is_err());
    assert_eq!(bench.sent.len(), 1);
}

/// A fault that stops the robot in the door shows the door the robot's error signal, as
/// an emergency stop does.
#[test]
fn a_fault_in_the_door_raises_the_robots_error_signal() {
    let plan = probe_handshake::dispatch::door_plan(&door()).unwrap();
    let error = plan.roles.robot_error;
    assert_ne!(error, 0, "the door's protocol has the robot's error signal");
    for fault in [RobotFaultState::EmergencyStop, RobotFaultState::Fault] {
        let mut work = start();
        let mut bench = Bench::new(None);
        bench.run_until(&mut work, |c| c.navigate.is_some());
        bench.cycle(&mut work);
        bench.duty.fault = fault;
        let shown = plan.to_lines(bench.cycle(&mut work).pio.lines);
        assert_eq!(shown & (error | HOLD), error | HOLD, "{fault:?}");
    }
}

/// Sends the robot in, and lets its path go for `stop` before a cycle saw it in the
/// runtime: only the event tells of it.
fn let_go_unseen(work: &mut DoorWork, stop: RobotFaultState) -> Bench {
    let mut bench = Bench::new(None);
    bench.take_up_ms = LIMIT_MS;
    let sent = bench.run_until(work, |c| c.navigate.is_some());
    let (path, _) = sent.navigate.unwrap();
    bench.taking_up = None;
    bench.take_up_ms = 0;
    bench.duty.fault = stop;
    bench.stopped.push((path, stop));
    bench
}

/// A path an emergency stop took between two cycles is sent again once the robot is
/// reset, as one seen in the runtime is, not waited on until its stage times out.
#[test]
fn a_path_an_emergency_stop_took_unseen_is_sent_again_after_the_reset() {
    let mut work = start();
    let mut bench = let_go_unseen(&mut work, RobotFaultState::EmergencyStop);
    for _ in 0..50 {
        assert!(bench.cycle(&mut work).finished.is_none());
    }
    assert_eq!(bench.sent.len(), 1, "not while the stop stands");
    bench.duty.fault = RobotFaultState::None;
    let end = bench.run_until(&mut work, |_| false);

    assert_eq!(end.finished, Some(Ok(())));
    assert_eq!(bench.sent, vec![through(); 2], "sent again whole");
}

/// The event of an emergency stop may be read a moment before the robot's fault shows
/// it: a fault still reading clear is not the reset the path waits for. Sent then, the
/// path would be refused and the pass fail for good.
#[test]
fn a_stop_told_of_before_the_fault_shows_it_is_waited_out() {
    let mut work = start();
    let mut bench = let_go_unseen(&mut work, RobotFaultState::EmergencyStop);
    bench.duty.fault = RobotFaultState::None;
    bench.cycle(&mut work);
    assert_eq!(bench.sent.len(), 1, "the stop is yet to show");
    bench.duty.fault = RobotFaultState::EmergencyStop;
    for _ in 0..50 {
        assert!(bench.cycle(&mut work).finished.is_none());
    }
    assert_eq!(bench.sent.len(), 1);
    bench.duty.fault = RobotFaultState::None;
    let end = bench.run_until(&mut work, |_| false);
    assert_eq!(end.finished, Some(Ok(())));
    assert_eq!(bench.sent, vec![through(); 2]);
}

/// A path a fault took between two cycles halts the robot in the door at once, as
/// one seen in the runtime does, not once its stage times out.
#[test]
fn a_path_a_fault_took_unseen_halts_the_robot_at_once() {
    let mut work = start();
    let mut bench = let_go_unseen(&mut work, RobotFaultState::Fault);
    let from = bench.now;
    let end = bench.run_until(&mut work, |_| false);

    assert!(end.finished.unwrap().is_err());
    assert!(end.halted_in_door);
    assert!(
        bench.seen.iter().all(|c| c.stage_timeout.is_none()),
        "ended by its stage's time, {} ms on",
        bench.now - from
    );
}

#[test]
fn a_stop_on_a_task_the_robot_left_halts_it_in_the_door() {
    let mut work = start();
    let mut bench = Bench::new(None);
    bench.run_until(&mut work, |c| c.navigate.is_some());
    bench.cycle(&mut work);

    bench.emergency_stop();
    bench.left = true;
    let end = bench.run_until(&mut work, |_| false);

    let failure = end.finished.unwrap().unwrap_err();
    assert_eq!(failure.place, DoorPlace::Inside);
    assert!(end.halted_in_door);
    assert_eq!(end.pio.lines & HOLD, HOLD);
    assert_eq!(bench.sent.len(), 1, "never sent again");
}

/// An emergency stop that leaves the task before the door opens ends the pass
/// there: once the stop is reset and the door opens, the robot does not drive in
/// on a task no longer its own.
#[test]
fn a_robot_that_left_its_task_before_the_door_opened_never_drives_through() {
    let mut work = start();
    let mut bench = Bench::new(None);
    bench.cycle(&mut work);
    assert!(bench.sent.is_empty());

    bench.emergency_stop();
    bench.left = true;
    bench.cycle(&mut work);
    bench.duty.fault = RobotFaultState::None;
    let end = bench.run_until(&mut work, |_| false);

    assert!(end.finished.is_some(), "the pass ends: {:?}", end.finished);
    assert!(bench.sent.is_empty(), "never drove in: {:?}", bench.sent);
    assert!(!end.halted_in_door);
}

/// A path through the door the runtime takes up late, as on a loaded host, is
/// waited for and the pass goes on: load makes it slow, never failed.
#[test]
fn a_path_taken_up_late_is_waited_for_and_the_robot_drives_through() {
    let mut work = start();
    let mut bench = Bench::new(None);
    bench.take_up_ms = super::DRIVE_TAKE_UP_MS + 500;
    let end = bench.run_until(&mut work, |_| false);

    assert_eq!(end.finished, Some(Ok(())));
    assert_eq!(bench.sent, vec![through()], "one drive through, as drawn");
    assert!(!bench.door.is_open());
}

/// A path through the door the runtime never takes up, and says nothing of, is
/// waited for no longer than the pass's own time: the stage times out with its
/// alarm, so the pass never stands silent on it.
#[test]
fn a_path_never_taken_up_ends_by_the_pass_time_with_the_timeout_alarm() {
    let mut work = start();
    let mut bench = Bench::new(None);
    bench.take_up_ms = LIMIT_MS;
    let end = bench.run_until(&mut work, |_| false);

    let failure = end.finished.unwrap().unwrap_err();
    let timed_out: Vec<u16> = bench.seen.iter().filter_map(|c| c.stage_timeout).collect();
    assert_eq!(timed_out, [u16::try_from(failure.stage).unwrap()]);
    assert!(
        bench.now > super::DRIVE_TAKE_UP_MS,
        "waited past the take-up time"
    );
    assert!(
        bench.now < LIMIT_MS,
        "ended by the pass's time, at {} ms",
        bench.now
    );
}

#[test]
fn a_path_the_runtime_gives_up_halts_the_robot_in_the_door() {
    let mut work = start();
    let mut bench = Bench::new(None);
    let sent = bench.run_until(&mut work, |c| c.navigate.is_some());
    let (path, _) = sent.navigate.unwrap();
    bench.cycle(&mut work);

    bench.dropped.push(path);
    bench.duty.task = None;
    bench.driving = None;
    let end = bench.run_until(&mut work, |_| false);

    let failure = end.finished.unwrap().unwrap_err();
    assert_eq!(failure.place, DoorPlace::Inside);
    assert!(end.halted_in_door);
    let plan = probe_handshake::dispatch::door_plan(&door()).unwrap();
    let error = plan.to_lines(plan.roles.robot_error);
    assert_eq!(end.pio.lines, VALID | HOLD | error);
}

#[test]
fn a_door_closing_on_the_robot_pauses_it_until_the_pass_runs_out() {
    let mut work = start();
    let mut bench = Bench::new(Some(DoorCause::ClosesOnPass));
    let end = bench.run_until(&mut work, |_| false);

    assert!(bench.seen.iter().any(|c| c.door_not_open));
    assert!(end.halted_in_door);
    assert!(bench.seen.iter().any(|c| c.stage_timeout == Some(4)));
    assert!(!end.settle_timeouts, "the robot is still inside");
}

#[test]
fn a_door_that_never_opens_times_out_in_front_of_it_and_settles_there() {
    let mut work = start();
    let mut bench = Bench::new(Some(DoorCause::StuckClosed));
    let end = bench.run_until(&mut work, |_| false);

    let failure = end.finished.unwrap().unwrap_err();
    assert_eq!(failure.place, DoorPlace::Before);
    assert_eq!(failure.stage, 3);
    assert!(bench.seen.iter().any(|c| c.stage_timeout == Some(3)));
    assert!(end.settle_timeouts);
    assert!(bench.sent.is_empty());
    assert_eq!(end.pio.lines, 0);
}

#[test]
fn a_door_left_open_is_reported_past_it() {
    let mut work = start();
    let mut bench = Bench::new(Some(DoorCause::StuckOpen));
    let end = bench.run_until(&mut work, |_| false);

    let failure = end.finished.unwrap().unwrap_err();
    assert_eq!(failure.place, DoorPlace::After);
    assert!(end.settle_timeouts);
    assert!(!end.halted_in_door);
    assert_eq!(end.pio.lines, 0);
}

/// A robot a person left between the nodes before and past the door may stand in it: the
/// door is held open over it and the run ends there for people, whether the robot is back
/// on automatic there or the fleet calls the pass off meanwhile.
#[test]
fn a_robot_left_in_the_doorway_keeps_the_door_open() {
    for called_off in [false, true] {
        let mut work = start();
        let mut bench = Bench::new(None);
        bench.cycle(&mut work);
        bench.duty.mode = RobotModeState::Manual;
        for _ in 0..3_000 {
            assert!(bench.cycle(&mut work).finished.is_none());
        }
        assert!(bench.door.is_open() && bench.lines & HOLD == HOLD);
        bench.stands = Stands::InTheWay;
        for _ in 0..500 {
            assert!(bench.cycle(&mut work).finished.is_none());
        }
        assert!(bench.door.is_open(), "the person has the robot in it");

        if called_off {
            work.call_off();
        } else {
            bench.duty.mode = RobotModeState::Automatic;
        }
        let end = bench.run_until(&mut work, |_| false);
        assert!(end.halted_in_door, "{called_off}: says why it stands");
        let failure = end.finished.unwrap().unwrap_err();
        assert_eq!(failure.place, DoorPlace::Inside, "{called_off}");
        assert!(!work.turned_back() && bench.sent.is_empty());
        assert!(bench.door.is_open(), "{called_off}: shut over the robot");
        assert_eq!(bench.lines & HOLD, HOLD, "{called_off}");
    }
}

/// A robot that does not know its place is not taken for moved: the door waits for it to
/// find itself, and it drives through from where it stood all along.
#[test]
fn a_robot_that_lost_its_place_is_not_taken_for_moved() {
    let mut work = start();
    let mut bench = Bench::new(None);
    bench.cycle(&mut work);
    bench.duty.localized = false;
    bench.stands = Stands::Elsewhere;
    for _ in 0..3_000 {
        let waiting = bench.cycle(&mut work);
        assert!(waiting.finished.is_none() && waiting.navigate.is_none());
    }
    bench.duty.localized = true;
    bench.stands = Stands::InFront;
    let end = bench.run_until(&mut work, |_| false);
    assert_eq!(end.finished, Some(Ok(())));
    assert!(!work.turned_back());
    assert_eq!(bench.sent, vec![through()]);
}

/// Where a robot stands against the way through a door, by the way's nearest point.
#[test]
fn a_robot_is_in_the_way_between_the_nodes_and_near_the_line() {
    let way = [Waypoint::new(2.0, 0.0), Waypoint::new(4.0, 0.0)];
    let at = |x, y| in_the_way((x, y), (0.0, 0.0), 0.2, &way);
    for inside in [(0.3, 0.0), (1.0, 0.5), (2.0, 1.9), (3.9, 0.0)] {
        assert!(at(inside.0, inside.1), "{inside:?}");
    }
    for clear in [(0.1, 0.0), (-0.5, 0.0), (4.3, 0.0), (2.0, 2.5), (-1.0, 1.0)] {
        assert!(!at(clear.0, clear.1), "{clear:?}");
    }
}

/// The robot's fault may show an emergency stop long after the event of it on a busy host:
/// the path sent again meanwhile is refused, which is no failure of the pass.
#[test]
fn a_fault_that_shows_late_does_not_fail_the_pass() {
    let mut work = start();
    let mut bench = Bench::new(None);
    bench.run_until(&mut work, |c| c.navigate.is_some());
    for _ in 0..5 {
        bench.cycle(&mut work);
    }
    let (path, _) = bench.driving.take().unwrap();
    bench.duty.task = None;
    bench.stopped.push((path, RobotFaultState::EmergencyStop));
    bench.refuses = true;
    for _ in 0..50 {
        assert_eq!(bench.cycle(&mut work).finished, None, "a second late");
    }
    bench.duty.fault = RobotFaultState::EmergencyStop;
    for _ in 0..50 {
        assert_eq!(bench.cycle(&mut work).finished, None);
    }
    bench.duty.fault = RobotFaultState::None;
    bench.refuses = false;
    let end = bench.run_until(&mut work, |_| false);
    assert_eq!(end.finished, Some(Ok(())));
}
