use super::super::tests::{
    charge_core, core_with_world, input, nav_mission_to, sent_to, task_mismatch, tick,
};
use super::super::{
    BTreeSet, ChargeStage, DEFAULT_TICK_DT_MS, ENDED_TASK_GRACE_MS, FleetCore, Interrupt,
    Overrides, ParkMove, RobotInput, RouteRelease, TickDecision, UnclaimedWork, Uuid,
};
use super::{GRACE_MS, HOLD_RESEND_EVERY_MS, STOPPING_GRACE_MS};
use crate::ids::MissionId;
use crate::place_check::PlaceMotion;
use std::collections::HashMap;

/// A robot on the line `A` to `B`, which goes along it at `mps`.
struct Walk {
    core: FleetCore,
    robot: RobotInput,
    mps: f64,
    /// How far it has gone, m.
    gone: f64,
    /// Where it begins at `A` again, m.
    turns_at: f64,
}

impl Walk {
    /// Heard standing with nothing to do for longer than any grace, by a fleet with work
    /// for nobody. It drives, says so, and its place shows it.
    fn idle(core: FleetCore) -> Self {
        let mut walk = Self {
            core,
            robot: input(Uuid::new_v4(), 5.0, 0.0, true),
            mps: 0.0,
            gone: 0.0,
            turns_at: 10.0,
        };
        walk.ticks(STOPPING_GRACE_MS);
        walk.goes(1.0, PlaceMotion::Moves);
        walk
    }

    fn goes(&mut self, mps: f64, motion: PlaceMotion) {
        self.mps = mps;
        self.robot.placing.motion = motion;
        self.robot.drive.speed = if motion == PlaceMotion::Moves {
            mps
        } else {
            0.0
        };
    }

    fn stands(&mut self) {
        self.goes(0.0, PlaceMotion::Stands);
    }

    fn tick(&mut self) -> TickDecision {
        #[allow(clippy::cast_precision_loss, reason = "a fifth of a second")]
        let step = self.mps * DEFAULT_TICK_DT_MS as f64 / 1_000.0;
        self.gone += step;
        self.robot.position.0 = (self.gone + 5.0) % self.turns_at;
        tick(&mut self.core, std::slice::from_ref(&self.robot))
    }

    /// Lets `ms` pass and returns when, in ms from now, the robot was told to stand.
    fn ticks(&mut self, ms: u64) -> Vec<u64> {
        let from = self.core.sim_time_ms();
        let mut told = Vec::new();
        while self.core.sim_time_ms() - from < ms {
            let decision = self.tick();
            if sent_to(&decision, self.robot.robot_id, &Interrupt::Pause) {
                told.push(self.core.sim_time_ms() - from);
            }
        }
        told
    }

    fn mismatch(&self) -> Option<String> {
        task_mismatch(&self.core, self.robot.robot_id)
    }

    /// Whether the fleet holds that it moves on its own.
    fn is_caught(&self) -> bool {
        self.core.is_stray(self.robot.robot_id)
    }
}

/// Whatever it says of its work, a robot on automatic that goes away from where it stood
/// with no order is told to stand for as long as it moves, and a person is told.
#[test]
fn a_robot_that_moves_with_no_order_is_told_to_stand_whatever_it_says() {
    for variant in ["no_task", "unknown", "ended_kept", "taken"] {
        let mut core = core_with_world();
        let task = Uuid::new_v4();
        let says = match variant {
            "no_task" => None,
            "ended_kept" => {
                core.note_ended_tasks([task]);
                Some(task)
            }
            "taken" => {
                let (mission, task) = nav_mission_to("B");
                core.submit_mission(mission).expect("a mission");
                assert!(core.reconcile_binding(task, Uuid::new_v4()));
                Some(task)
            }
            _ => Some(task),
        };
        let mut walk = Walk::idle(core);
        walk.robot.reported_executing = says;
        walk.robot.reported_task = says;
        // What it says it is on began as it set off.
        let within = STOPPING_GRACE_MS + 5_000;
        let told = walk.ticks(within + 10 * HOLD_RESEND_EVERY_MS);
        assert!(told[0] <= within, "{variant}: {told:?}");
        assert!(
            told.windows(2)
                .all(|two| two[1] - two[0] == HOLD_RESEND_EVERY_MS),
            "{variant}: {told:?}"
        );
        assert_eq!(walk.mismatch().as_deref(), Some(variant));

        let mut alarms = walk.core.active_alarms();
        let alarm = alarms.find(|a| a.code.as_str() == "robot_task_mismatch");
        let params = alarm.expect("it stands").params.clone();
        assert_eq!(params["mode"], "Automatic", "{variant}");
        assert!(params["moved_m"].parse::<f64>().expect("metres") >= 1.0);
        let task = says.map(|task| task.to_string()).unwrap_or_default();
        assert_eq!(params["task"], task, "{variant}");
        let since: u64 = params["mode_since_ms"].parse().expect("a time");
        assert!(since > 1_600_000_000_000, "the wall clock: {since}");
    }
}

/// It took the Pause and stands. The alarm calls a person until one has it: it is given
/// no work, called to no charger and pushed nowhere, and nothing lets it go.
#[test]
fn a_robot_stopped_for_it_is_given_nothing_until_a_person_has_it() {
    let mut walk = Walk::idle(charge_core());
    assert!(!walk.ticks(10_000).is_empty());
    walk.stands();
    walk.robot.paused = true;
    // Low as well: the charger would have it.
    for battery in [1.0, 0.2] {
        walk.robot.battery = battery;
        let (mission, _) = nav_mission_to("M");
        walk.core.submit_mission(mission).expect("a mission");
        for _ in 0..200 {
            let decision = walk.tick();
            assert!(decision.dispatches.is_empty(), "{:?}", decision.dispatches);
            assert!(decision.interrupts.is_empty(), "{:?}", decision.interrupts);
        }
    }
    let robot = walk.robot.robot_id;
    assert!(walk.core.busy_robots().contains(&robot), "nor is it pushed");
    assert!(walk.core.has_stopped(robot), "others go round it");
    assert_eq!(walk.mismatch().as_deref(), Some("no_task"));

    walk.robot.battery = 1.0;
    walk.robot.automatic = false;
    walk.robot.available = false;
    let mut resumed = false;
    for _ in 0..10 {
        let decision = walk.tick();
        resumed |= sent_to(&decision, robot, &Interrupt::Resume);
        assert_eq!(walk.mismatch(), None);
    }
    assert!(
        resumed,
        "it would stand once on automatic, for no reason told"
    );
    walk.robot.paused = false;
    walk.robot.automatic = true;
    walk.robot.available = true;
    let sent = (0..10).any(|_| !walk.tick().dispatches.is_empty());
    assert!(sent, "it is given work again");
}

/// A robot stopped for it goes silent, and its alarm stands. Released, that goes with no word
/// of the robot. One that named work that is not its own keeps the alarm for that alone, which
/// no release lets go. One that kept ended work is told to stop again once it is heard.
#[test]
fn a_robot_released_while_it_is_silent_loses_the_alarm_of_its_move_alone() {
    for (variant, after) in [
        ("no_task", None),
        ("unknown", Some("unknown")),
        ("ended_kept", None),
    ] {
        let mut core = core_with_world();
        let task = Uuid::new_v4();
        if variant == "ended_kept" {
            core.note_ended_tasks([task]);
        }
        let mut walk = Walk::idle(core);
        let robot = walk.robot.robot_id;
        let says = (variant != "no_task").then_some(task);
        walk.robot.reported_executing = says;
        walk.robot.reported_task = says;
        walk.ticks(STOPPING_GRACE_MS + 5_000);
        walk.stands();
        walk.robot.silent = true;
        walk.ticks(5_000);
        assert_eq!(walk.mismatch().as_deref(), Some(variant), "silent");
        let moved = |walk: &Walk| {
            let mut alarms = walk.core.active_alarms();
            alarms.any(|a| a.params.contains_key("moved_m"))
        };
        assert!(moved(&walk), "{variant}: silent");

        assert!(walk.core.let_stray_go(robot));
        for _ in 0..3 {
            let decision = walk.tick();
            assert!(decision.interrupts.is_empty(), "{variant}: it hears none");
            assert_eq!(walk.mismatch().as_deref(), after, "{variant}: released");
            assert!(!moved(&walk), "{variant}: released");
        }
        walk.robot.silent = false;
        let heard = walk.tick();
        let stop = Interrupt::CancelTask { task_id: task };
        let stopped = sent_to(&heard, robot, &stop);
        assert_eq!(stopped, variant == "ended_kept", "{variant}");
        assert_eq!(walk.mismatch().as_deref(), after, "{variant}: heard");
        assert!(!walk.is_caught(), "{variant}");
    }
}

/// A silent robot that said it is on work that is not its own keeps the alarm of that, held for
/// a move of its own or not: what the fleet has of it by then is not the robot's word.
#[test]
fn a_silent_robots_alarm_about_its_work_stays_as_it_was() {
    for held in [false, true] {
        let mut walk = Walk::idle(core_with_world());
        if held {
            walk.ticks(10_000);
        }
        walk.stands();
        assert_eq!(walk.is_caught(), held);
        let task = Some(Uuid::new_v4());
        walk.robot.reported_executing = task;
        walk.robot.reported_task = task;
        walk.tick();
        assert_eq!(walk.mismatch().as_deref(), Some("unknown"));
        walk.robot.silent = true;
        walk.robot.reported_executing = None;
        walk.robot.reported_task = None;
        walk.tick();
        assert_eq!(walk.mismatch().as_deref(), Some("unknown"), "{held}");
    }
}

/// What a handover says of the pause stands too: the robot lets go of one it does not name.
#[test]
fn a_robot_stopped_for_it_is_handed_over_paused() {
    use super::super::tests::{announcing, on_boot};
    let mut walk = Walk::idle(core_with_world());
    walk.ticks(10_000);
    assert!(walk.is_caught());
    walk.stands();
    walk.robot = announcing(on_boot(walk.robot.clone(), "next", None), "next");
    let decision = walk.tick();
    assert!(decision.inits[0].paused);
}

/// Why a robot moves, or seems to, and what of it makes it so.
type Reason = (&'static str, fn(&mut Walk, Uuid));

/// Robots that move, or seem to, for a reason: none is told to stand.
#[test]
fn a_robot_that_moves_for_a_reason_is_left_alone() {
    let own_move = |task| ParkMove {
        task,
        node: "B".to_owned(),
        accepted: true,
        keeps_off_ends: false,
        aside: false,
    };
    let reasons: [Reason; 9] = [
        ("not on automatic", |w, _| w.robot.automatic = false),
        ("the last word of one not heard", |w, _| {
            w.robot.silent = true;
        }),
        ("not heard steadily yet", |w, _| w.robot.settling = true),
        ("its wheels spin", |w, _| {
            w.robot.placing.motion = PlaceMotion::Stands;
        }),
        ("the solution is to hand over", |w, _| {
            w.core.awaiting_handover = true;
        }),
        ("an order's task", |w, task| {
            w.core.task_robot.insert(task, w.robot.robot_id);
        }),
        ("a dispatch not answered", |w, task| {
            w.core.unanswered.insert(task, w.robot.robot_id);
        }),
        ("an answer on its way", |w, task| {
            let to = w.robot.robot_id;
            w.core.set_awaited_answers(HashMap::from([(task, to)]));
        }),
        ("work of before a restart", |w, task| {
            w.core.unclaimed = Some(UnclaimedWork {
                since_ms: None,
                missions: HashMap::from([(MissionId::from_uuid(task), Some(w.robot.robot_id))]),
            });
        }),
    ];
    for (why, reason) in reasons {
        let mut walk = Walk::idle(core_with_world());
        let task = Uuid::new_v4();
        for _ in 0..300 {
            reason(&mut walk, task);
            let decision = walk.tick();
            let robot = walk.robot.robot_id;
            assert!(!sent_to(&decision, robot, &Interrupt::Pause), "{why}");
        }
        assert!(!walk.is_caught(), "{why}");
    }
    for which in 0..3 {
        let mut walk = Walk::idle(core_with_world());
        let (robot, task) = (walk.robot.robot_id, Uuid::new_v4());
        walk.robot.reported_executing = Some(task);
        walk.robot.reported_task = Some(task);
        let core = &mut walk.core;
        let moves = [
            &mut core.wait_moves,
            &mut core.park_moves,
            &mut core.rejoin_moves,
        ];
        moves
            .into_iter()
            .nth(which)
            .expect("one of three")
            .insert(robot, own_move(task));
        assert!(
            walk.ticks(60_000).is_empty(),
            "the fleet's own move {which}"
        );
    }
}

/// One whose order just ended slows down, turns and stands; so does one told to stop, which
/// may drive on to its next node first.
#[test]
fn a_robot_has_time_to_stand_after_its_last_order() {
    for (names_it, grace) in [(false, 10_000), (true, 30_000)] {
        let mut walk = Walk::idle(core_with_world());
        let task = Uuid::new_v4();
        let robot = walk.robot.robot_id;
        walk.core.unanswered.insert(task, robot);
        walk.ticks(20_000);
        walk.core.unanswered.remove(&task);
        walk.core.note_ended_tasks([task]);
        walk.robot.reported_executing = names_it.then_some(task);
        assert!(walk.ticks(grace).is_empty(), "names it: {names_it}");
        walk.stands();
        assert!(walk.ticks(10_000).is_empty());
        assert!(!walk.is_caught());
    }
}

/// A task called off is no order once the cancel is out, though it is live and the robot's.
#[test]
fn a_robot_that_drives_on_after_a_cancel_is_told_to_stand() {
    let mut core = core_with_world();
    let (mission, task) = nav_mission_to("B");
    core.submit_mission(mission).expect("a mission");
    let mut walk = Walk::idle(core);
    let robot = walk.robot.robot_id;
    assert!(walk.core.reconcile_binding(task, robot));
    walk.robot.reported_executing = Some(task);
    walk.robot.reported_task = Some(task);
    walk.robot.available = false;
    assert!(walk.ticks(60_000).is_empty(), "it does its order");
    walk.core.reroute_cancels.insert(task, BTreeSet::new());
    let told = walk.ticks(STOPPING_GRACE_MS + 10_000);
    assert!(told[0] > STOPPING_GRACE_MS, "{told:?}");
    assert_eq!(walk.mismatch().as_deref(), Some("ended_kept"));
}

/// One that says no speed, or that it stands, is watched for longer. One that creeps is
/// seen by how far it has come, and one whose place only drifts is not.
#[test]
fn a_robot_is_seen_to_move_by_its_place() {
    for (mps, motion, earliest, latest) in [
        (1.5, PlaceMotion::Moves, 3_000, 4_000),
        (1.0, PlaceMotion::MovesUnsaid, 10_000, 12_000),
        (0.05, PlaceMotion::MovesUnsaid, 10_000, 25_000),
    ] {
        let mut walk = Walk::idle(core_with_world());
        walk.goes(mps, motion);
        let told = walk.ticks(60_000);
        assert!(
            (earliest..=latest).contains(&told[0]),
            "{mps} m/s: {told:?}"
        );
    }
    let mut walk = Walk::idle(core_with_world());
    for _ in 0..30 {
        // A step in a quarter of an hour.
        walk.goes(0.5, PlaceMotion::MovesUnsaid);
        assert!(walk.ticks(400).is_empty());
        walk.stands();
        assert!(walk.ticks(900_000 / 10).is_empty());
    }
}

/// The place of a robot that stands is set right, at once or in a few goes, and wanders a
/// little for as long as anyone looks. It went nowhere.
#[test]
fn a_robot_whose_place_is_set_right_is_left_alone() {
    for goes in [&[1.2][..], &[3.0], &[0.5, 0.5, 0.4], &[0.6, 0.6, 0.6, 0.6]] {
        let mut walk = Walk::idle(core_with_world());
        let step = |walk: &mut Walk, by: f64, stands_ms: u64| {
            walk.gone += by;
            walk.goes(0.0, PlaceMotion::MovesUnsaid);
            assert!(walk.ticks(2_000).is_empty(), "{goes:?}");
            walk.stands();
            assert!(walk.ticks(stands_ms).is_empty(), "{goes:?}");
        };
        for by in goes {
            step(&mut walk, *by, 3_000);
        }
        for _ in 0..10 {
            step(&mut walk, 0.12, 8_000);
            step(&mut walk, -0.12, 8_000);
        }
        assert!(!walk.is_caught(), "{goes:?}");
    }
}

/// One that creeps makes a step now and then, and one that goes by fits and starts stands
/// between them: both go away for all that.
#[test]
fn a_robot_that_moves_on_and_off_is_found_out() {
    let mut walk = Walk::idle(core_with_world());
    let from = walk.core.sim_time_ms();
    while !walk.is_caught() && walk.core.sim_time_ms() - from < 90_000 {
        walk.gone += 0.12;
        walk.goes(0.0, PlaceMotion::MovesUnsaid);
        walk.ticks(2_000);
        walk.stands();
        walk.ticks(4_000);
    }
    assert!(walk.is_caught(), "it creeps");
    for (says, mps, goes_ms, stands_ms, within_ms) in [
        (PlaceMotion::MovesUnsaid, 1.0, 2_400, 3_000, 40_000),
        (PlaceMotion::Moves, 1.0, 2_000, 5_000, 25_000),
    ] {
        let mut walk = Walk::idle(core_with_world());
        let mut told = Vec::new();
        let from = walk.core.sim_time_ms();
        while told.is_empty() && walk.core.sim_time_ms() - from < within_ms {
            walk.goes(mps, says);
            told = walk.ticks(goes_ms);
            walk.stands();
            walk.ticks(stands_ms);
        }
        assert!(walk.is_caught(), "{mps} m/s for {goes_ms} ms at a time");
    }
}

/// A robot halfway from `A` to `M` on a drive to `B`, told to stop just now: 5 m of its
/// link are left, and the line goes on.
fn told_to_stop(ended: bool, route_next: usize) -> Walk {
    let mut core = core_with_world();
    let (mission, task) = nav_mission_to("B");
    let id = mission.id().as_uuid();
    core.submit_mission(mission).expect("a mission");
    let mut walk = Walk::idle(core);
    walk.turns_at = 1_000.0;
    let robot = walk.robot.robot_id;
    assert!(walk.core.reconcile_binding(task, robot));
    walk.robot.reported_executing = Some(task);
    walk.robot.reported_task = Some(task);
    walk.robot.route_next = Some(route_next);
    walk.robot.available = false;
    let way = ["A", "M", "B"][1 - route_next..].iter();
    let way = way.map(|node| (*node).to_owned()).collect();
    walk.core.take_route(robot, task, way, (0.0, 0.0));
    walk.stands();
    walk.ticks(1_000);
    if ended {
        walk.core.cancel_mission(id).expect("it is under way");
    } else {
        walk.core.reroute_cancels.insert(task, BTreeSet::new());
    }
    walk
}

/// A robot told to stop goes on to the next node first, however long that takes it and
/// whatever it says of its speed, and is not stopped short of it.
#[test]
fn a_robot_told_to_stop_may_drive_out_the_link_it_is_on() {
    type Drive = &'static [(f64, u64)];
    let drives: [(&str, Drive); 4] = [
        ("at one pace", &[(0.1, 48_000)]),
        ("it stood as it was told", &[(0.0, 45_000), (0.1, 48_000)]),
        (
            "something holds it up",
            &[(0.5, 4_000), (0.0, 60_000), (0.5, 5_800)],
        ),
        ("slower and slower", &[(0.5, 4_000), (0.05, 58_000)]),
    ];
    for (why, drive) in drives {
        for motion in [PlaceMotion::Moves, PlaceMotion::MovesUnsaid] {
            for (ended, route_next) in [(false, 1), (true, 1), (false, 0)] {
                let case = format!("{why}, {motion:?}, ended: {ended}, to node {route_next}");
                let mut walk = told_to_stop(ended, route_next);
                for (mps, ms) in drive {
                    if *mps > 0.0 {
                        walk.goes(*mps, motion);
                    } else {
                        walk.stands();
                    }
                    assert_eq!(walk.ticks(*ms), [0_u64; 0], "{case}");
                }
                walk.stands();
                assert_eq!(walk.ticks(60_000), [0_u64; 0], "{case}");
                assert!(!walk.is_caught(), "{case}");
            }
        }
    }
}

/// The link switched off under it is the link it drives out all the same.
#[test]
fn a_robot_told_to_stop_may_drive_out_a_link_switched_off_under_it() {
    for route_next in [0, 1] {
        let mut walk = told_to_stop(true, route_next);
        let off = ["AM", "AM~r"].map(|link| ("link", link, false));
        walk.core.set_overrides(Overrides::from_wire(off));
        walk.goes(0.1, PlaceMotion::Moves);
        assert_eq!(walk.ticks(48_000), [0_u64; 0], "to node {route_next}");
        assert!(!walk.is_caught(), "to node {route_next}");
    }
}

/// Past the end of that link, back along it, or once it no longer names the work, a robot
/// told to stop has only the time that any has to stand in.
#[test]
fn a_robot_told_to_stop_that_goes_on_elsewhere_is_stopped() {
    for (why, mps, on_its_way_ms) in [
        ("past its end", 1.0, 5_500),
        ("back along it", -1.0, 1_000),
        ("off its work", 1.0, 0),
    ] {
        for (motion, moves_ms) in [
            (PlaceMotion::Moves, 3_000),
            (PlaceMotion::MovesUnsaid, 10_000),
        ] {
            let mut walk = told_to_stop(false, 1);
            assert!(walk.ticks(60_000).is_empty());
            if on_its_way_ms == 0 {
                walk.robot.reported_executing = None;
                walk.robot.reported_task = None;
            }
            walk.goes(mps, motion);
            let told = walk.ticks(60_000);
            let first = told.first().copied().expect("it does not stop");
            let soonest = on_its_way_ms + GRACE_MS + moves_ms;
            assert!(
                (soonest - 500..=soonest + 1_500).contains(&first),
                "{why}, {motion:?}: {first}"
            );
        }
    }
}

/// A link the robot was not let onto is another robot's to drive: one told to stop that goes
/// onto it all the same has no more time than any.
#[test]
fn a_robot_told_to_stop_may_not_drive_out_a_link_it_was_not_let_onto() {
    for ended in [false, true] {
        let mut walk = told_to_stop(ended, 1);
        let robot = walk.robot.robot_id;
        let release = |task| RouteRelease {
            task,
            attempt: 0,
            until: 0,
            revision: 0,
            floor: 0,
            doors: Vec::new(),
            short_since: None,
            route_hash: String::new(),
        };
        if let Some(way) = walk.core.unheard_ways.get_mut(&robot) {
            way.until = 0;
        } else {
            let task = walk.robot.reported_executing.expect("it names one");
            walk.core.releases.insert(robot, release(task));
        }
        walk.goes(0.1, PlaceMotion::Moves);
        let told = walk.ticks(48_000);
        let first = told.first().copied().expect("it does not stop");
        let soonest = STOPPING_GRACE_MS + 10_000;
        assert!((soonest..=soonest + 1_000).contains(&first), "{first}");
    }
}

/// A robot told to stop whose place no longer tells has the time its link takes at the
/// speed it said, and one whose place never did has the time any has.
#[test]
fn a_robot_told_to_stop_is_timed_while_its_place_does_not_tell() {
    // It has come a metre by its speed 10 s later.
    for (told_at_first, from) in [(true, 70_000), (false, 40_000)] {
        let mut walk = told_to_stop(false, 1);
        walk.goes(0.1, PlaceMotion::Moves);
        if told_at_first {
            assert!(walk.ticks(200).is_empty());
        }
        walk.robot.last_place = Some(walk.robot.position);
        walk.robot.localized = false;
        walk.robot.placing.motion = PlaceMotion::Stands;
        let told = walk.ticks(90_000);
        let first = told.first().copied().expect("it does not stop");
        assert!((from - 1_000..=from + 1_000).contains(&first), "{first}");
    }
}

/// The place of a robot does not tell, and it says that it drives. Its own word is enough,
/// but for the moment a report or two may be off by.
#[test]
fn a_robot_whose_place_does_not_tell_is_found_out_by_its_speed() {
    for (mps, motion, after_ms) in [
        (1.0, PlaceMotion::Stands, Some(3_000)),
        // The most it can drive: it says that it does, and not how fast.
        (1.0, PlaceMotion::MovesUnsaid, Some(10_000)),
        (0.0, PlaceMotion::Stands, None),
    ] {
        let mut walk = Walk::idle(core_with_world());
        walk.robot.last_place = Some(walk.robot.position);
        walk.robot.localized = false;
        walk.robot.placing.motion = motion;
        walk.robot.drive.speed = mps;
        let told = walk.ticks(60_000);
        assert_eq!(
            walk.is_caught(),
            after_ms.is_some(),
            "{mps} m/s, {motion:?}"
        );
        if let Some(after) = after_ms {
            assert!((after..=after + 1_000).contains(&told[0]), "{told:?}");
            walk.stands();
            assert!(walk.ticks(5_000).is_empty(), "it says it stands");
        }
    }
    let mut walk = Walk::idle(core_with_world());
    walk.robot.localized = false;
    for _ in 0..20 {
        walk.robot.drive.speed = 1.0;
        assert!(walk.ticks(2_000).is_empty());
        walk.robot.drive.speed = 0.0;
        assert!(walk.ticks(2_000).is_empty());
    }
}

/// A robot no longer says its mode, as one whose mode switch has fallen silent. That is no
/// word that a person has it: found out before, it stands on. It is not found out anew by
/// then, as it is not on automatic either.
#[test]
fn a_robot_that_no_longer_says_its_mode_is_neither_let_go_nor_found_out() {
    let unsaid = |walk: &mut Walk| {
        (walk.robot.automatic, walk.robot.mode_unsaid) = (false, true);
        walk.robot.available = false;
    };
    let mut walk = Walk::idle(core_with_world());
    unsaid(&mut walk);
    assert!(walk.ticks(60_000).is_empty());
    assert!(!walk.is_caught());

    let mut walk = Walk::idle(core_with_world());
    walk.ticks(10_000);
    assert!(walk.is_caught());
    unsaid(&mut walk);
    assert!(
        !walk.ticks(5_000).is_empty(),
        "it moves on, and is told again"
    );
    walk.stands();
    walk.robot.paused = true;
    let robot = walk.robot.robot_id;
    for _ in 0..50 {
        assert!(!sent_to(&walk.tick(), robot, &Interrupt::Resume));
    }
    assert_eq!(walk.mismatch().as_deref(), Some("no_task"));
    // The switch is heard again, on manual.
    walk.robot.mode_unsaid = false;
    let resumed = (0..10).any(|_| sent_to(&walk.tick(), robot, &Interrupt::Resume));
    assert!(resumed);
    assert_eq!(walk.mismatch(), None);
}

/// Driving out its link, a robot told to stop still names the ended work, and no person is
/// called for that: the word is right, and it lets the work go at the node.
#[test]
fn a_robot_driving_out_its_link_is_not_named_for_keeping_ended_work() {
    let never_named = |walk: &mut Walk, ms: u64, why: &str| {
        for _ in 0..ms / DEFAULT_TICK_DT_MS {
            walk.tick();
            assert_eq!(walk.mismatch(), None, "{why}");
        }
    };
    for mps in [0.5, 0.1] {
        let mut walk = told_to_stop(true, 1);
        walk.goes(mps, PlaceMotion::Moves);
        never_named(&mut walk, 8_000, "at first");
        walk.stands();
        never_named(&mut walk, 20_000, "something holds it up");
    }
    let mut walk = told_to_stop(true, 1);
    walk.goes(0.5, PlaceMotion::Moves);
    never_named(&mut walk, 9_800, "on its way");
    walk.stands();
    never_named(&mut walk, ENDED_TASK_GRACE_MS - 1_000, "at the node");
}

/// Past the end of its link, stood there with the work, held up on the way for long, or never
/// under way, a robot that keeps ended work is for a person.
#[test]
fn a_robot_that_keeps_ended_work_is_named_once_it_does_not_drive_out_its_link() {
    let node_ms = 10_000;
    for (why, drives_ms, from, to) in [
        ("past the end", 60_000, node_ms, node_ms + 7_000),
        ("at the end", node_ms, node_ms + 4_000, node_ms + 7_000),
        ("on the way", 4_000, 33_000, 36_000),
        ("never under way", 0, 3_000, 6_000),
    ] {
        let mut walk = told_to_stop(true, 1);
        walk.goes(0.5, PlaceMotion::Moves);
        let mut named_at = None;
        for n in 1..=60_000 / DEFAULT_TICK_DT_MS {
            if (n - 1) * DEFAULT_TICK_DT_MS >= drives_ms {
                walk.stands();
            }
            walk.tick();
            if walk.mismatch().is_some() {
                named_at = Some(n * DEFAULT_TICK_DT_MS);
                break;
            }
        }
        let named_at = named_at.unwrap_or_else(|| panic!("{why}: no person is called"));
        assert!((from..=to).contains(&named_at), "{why}: {named_at}");
        assert_eq!(walk.mismatch().as_deref(), Some("ended_kept"), "{why}");
    }
}

/// The place of a robot that stood wavered a little. The time it stood since is no part of
/// the move a person starts with it: the key may be told of a moment later.
#[test]
fn a_robot_that_stood_moves_only_since_it_set_off() {
    let mut walk = Walk::idle(core_with_world());
    walk.gone += 0.12;
    walk.goes(0.0, PlaceMotion::MovesUnsaid);
    assert!(walk.ticks(2_000).is_empty());
    walk.stands();
    assert!(walk.ticks(50_000).is_empty());
    walk.goes(0.8, PlaceMotion::Moves);
    let told = walk.ticks(10_000);
    assert!((3_000..=4_500).contains(&told[0]), "{told:?}");
}

/// A drive to a charger that was called off is no order any more, as no work is whose cancel
/// is out: one that drives on is told to stand. One the fleet lets off its charger drives by
/// the fleet's word.
#[test]
fn a_robot_that_drives_on_after_its_charge_drive_is_called_off_is_told_to_stand() {
    for (stage, called_off, caught) in [
        (ChargeStage::EnRoute, true, true),
        (ChargeStage::EnRoute, false, false),
        (ChargeStage::Releasing, true, false),
    ] {
        let mut walk = Walk::idle(charge_core());
        let robot = walk.robot.robot_id;
        walk.robot.battery = 0.2;
        walk.tick();
        let cycle = walk.core.charge_assignments.get_mut(&robot);
        let cycle = cycle.expect("it is sent to charge");
        cycle.stage = stage;
        let nav = cycle.nav_task;
        let on = if stage == ChargeStage::Releasing {
            cycle.charge_task
        } else {
            nav
        };
        walk.robot.reported_executing = Some(on);
        walk.robot.reported_task = Some(on);
        walk.robot.available = false;
        if called_off {
            walk.core.reroute_cancels.insert(nav, BTreeSet::new());
        }
        let told = walk.ticks(STOPPING_GRACE_MS + 10_000);
        assert_eq!(
            !told.is_empty(),
            caught,
            "{stage:?}, called off: {called_off}"
        );
        assert_eq!(
            walk.is_caught(),
            caught,
            "{stage:?}, called off: {called_off}"
        );
    }
}
