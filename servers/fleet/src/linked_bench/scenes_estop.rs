//! The scenes of the fleet's emergency stops: set on all robots or on one, released with
//! nobody moving, and resumed, each robot going on when it finds it safe.

use std::sync::Arc;
use std::time::Duration;

use probe_host_interface::HostOrder;
use probe_robot::StopCause;
use uuid::Uuid;

use super::robot::OurRobot;
use super::scenes_places::{FAR, before_the_crossing, crossing, ours_at};
use super::vda::VdaRobot;
use super::wire::BenchRobot;
use super::{Bench, Log, Site};
use crate::estop_latch::{EstopLatch, LatchCause, Person, StopScope, StoppedBy};
use crate::estop_live::{EstopLive, EstopPhase, StandReason};
use crate::fleet_core::tests::{node, two_way};

/// How long a scene's work may take; far past what any of them needs.
const PATIENCE: Duration = Duration::from_mins(4);
/// Longer than any answer or resend of the fleet's takes.
const A_WHILE: Duration = Duration::from_secs(25);
/// The end of the way that leads onto the crossing: node `A`.
const ASIDE: (f64, f64) = (FAR.0 - 40.0, FAR.1);

const OURS: &str = "OUR-01";
const VDA: &str = "VDA-02";

/// Our robot at `A` and a VDA 5050 robot at `B`, each on its way to the other side.
struct Scene {
    bench: Bench,
    ours: OurRobot,
    vda: VdaRobot,
    orders: u32,
}

impl Scene {
    async fn new() -> Self {
        let log = Log::new();
        let ours = ours_at(ASIDE, &log);
        let vda = before_the_crossing(FAR, &log);
        let robots: Vec<Arc<dyn BenchRobot>> = vec![Arc::new(ours.clone()), Arc::new(vda.clone())];
        let mut bench = Bench::new(crossing(FAR), robots, log);
        // A stop ends the work under way.
        bench.may_give_up = true;
        bench.knows(&ours);
        bench.knows(&vda);
        bench.start_fleet().await;
        let mut scene = Self {
            bench,
            ours,
            vda,
            orders: 0,
        };
        scene.pass(Duration::from_secs(5)).await;
        scene
    }

    async fn pass(&mut self, time: Duration) {
        self.bench.pass(time).await;
    }

    fn latch(&mut self) -> Arc<EstopLatch> {
        self.bench.fleet().estop_latch()
    }

    fn stop(&mut self, scope: StopScope) -> Uuid {
        let by = StoppedBy::from(person("operator"));
        let latch = self.latch();
        latch.stop(scope, LatchCause::RobotStoppedByPerson, by).0
    }

    fn release(&mut self, stop: Option<Uuid>) {
        let released = self.latch().release(stop, person("admin"));
        released.expect("a stop in force");
    }

    fn resume(&mut self) {
        let resumed = self.latch().resume(person("admin"));
        resumed.expect("every stop released");
    }

    fn live(&mut self) -> EstopLive {
        let live = self.bench.fleet().estop_live();
        live.expect("the stops are read").clone()
    }

    /// Why `robot` still stands.
    fn why(&mut self, robot: Uuid) -> Option<StandReason> {
        let live = self.live();
        let mut standing = live.standing.iter();
        let found = standing.find(|standing| standing.robot_id == robot);
        found.map(|standing| standing.reason)
    }

    /// Whether our robot says that it is in the emergency stop software asks for.
    fn ours_is_stopped(&self) -> bool {
        let heard = self.ours.heard().expect("it was heard");
        let mut alarms = heard.alarms.iter();
        alarms.any(|alarm| alarm.code == "ESTOP_REQUESTED")
    }

    /// Orders the robot `serial` to `place`, and returns the order.
    fn order(&mut self, serial: &str, place: &str) -> String {
        self.orders += 1;
        let order = format!("O-{}", self.orders);
        let wanted = HostOrder::moving(order.as_str(), place);
        self.bench.submit(wanted.pinned_to(Some(serial.to_owned())));
        order
    }

    async fn done(&mut self, order: &str) {
        let done = |b: &Bench| b.is_completed(order);
        self.bench.until(PATIENCE, order, done).await;
    }

    /// Sends our robot over the crossing and lets it get under way.
    async fn ours_drives(&mut self) -> String {
        let order = self.order(OURS, "C");
        let robot = self.ours.clone();
        let from = robot.standing().0;
        let drives = move |_: &Bench| robot.standing().0 > from + 3.0;
        self.bench.until(PATIENCE, "our robot drives", drives).await;
        order
    }

    /// Lets `time` pass, in which neither robot may move.
    async fn nobody_moves(&mut self, time: Duration) {
        let places = |scene: &Self| (scene.ours.standing(), scene.vda.standing());
        let from = places(self);
        let until = crate::clock::now() + time;
        while crate::clock::now() < until {
            self.bench.tick().await;
            if places(self) != from {
                self.bench.fail("a robot moves");
            }
        }
    }

    async fn phase_is(&mut self, phase: EstopPhase) {
        for _ in 0..200 {
            if self.live().phase == phase {
                return;
            }
            self.bench.tick().await;
        }
        let live = self.live();
        self.bench.fail(&format!("not {phase:?}: {live:?}"));
    }

    /// Both robots do work ordered now.
    async fn both_work(&mut self) {
        let ours = self.order(OURS, "C");
        self.done(&ours).await;
        let ours = self.order(OURS, "A");
        self.done(&ours).await;
        let vda = self.order(VDA, "C");
        self.done(&vda).await;
    }

    /// The fleet is cut off and started again on what its database holds.
    async fn restart(&mut self) {
        self.bench.cut_fleet();
        self.pass(Duration::from_secs(2)).await;
        self.bench.start_fleet().await;
        self.pass(Duration::from_secs(2)).await;
    }
}

fn person(sub: &str) -> Person {
    Person {
        sub: sub.to_owned(),
        role: "Administrator".to_owned(),
    }
}

/// Set, released and resumed, with a robot on its way when the stop comes. Nobody moves and
/// no work goes out before the resume, though traffic would let them; both work after it.
#[tokio::test(start_paused = true)]
async fn a_release_moves_nobody_and_the_resume_everyone() {
    let mut scene = Scene::new().await;
    assert_eq!(scene.live(), EstopLive::default());
    scene.ours_drives().await;
    scene.stop(StopScope::Fleet);
    scene.pass(Duration::from_secs(2)).await;
    let live = scene.live();
    assert_eq!(live.phase, EstopPhase::Engaged);
    assert_eq!(live.stops[0].by.sub.as_deref(), Some("operator"));
    scene.nobody_moves(A_WHILE).await;

    scene.release(None);
    let waits = scene.order(OURS, "C");
    scene.nobody_moves(A_WHILE).await;
    let live = scene.live();
    assert_eq!(live.phase, EstopPhase::Released);
    assert_eq!(live.standing, [], "each stands for the resume alone");
    assert_eq!(live.stops, []);
    assert!(scene.ours.says().paused, "let go of, and held");
    assert!(scene.vda.heard()["paused"] == true);

    scene.resume();
    scene.phase_is(EstopPhase::Resuming).await;
    scene.phase_is(EstopPhase::None).await;
    scene.done(&waits).await;
    scene.both_work().await;
}

/// The fleet ends at each stage and another run goes on there. Our robot goes on by the
/// resume. The other stands in a pause a person may have set while no fleet ran: it says so
/// and stands until a person ends it at the robot.
#[tokio::test(start_paused = true)]
async fn a_restarted_fleet_goes_on_at_the_stage_it_ended_at() {
    for stage in 0..3 {
        let mut scene = Scene::new().await;
        let (ours, vda) = (scene.ours.id(), scene.vda.id());
        scene.stop(StopScope::Fleet);
        scene.pass(Duration::from_secs(3)).await;
        if stage == 0 {
            scene.restart().await;
            assert_eq!(scene.live().phase, EstopPhase::Engaged);
            assert_eq!(scene.live().stops[0].by.sub.as_deref(), Some("operator"));
        }
        scene.nobody_moves(A_WHILE).await;
        scene.release(None);
        scene.pass(Duration::from_secs(3)).await;
        if stage == 1 {
            scene.restart().await;
            assert_eq!(scene.live().phase, EstopPhase::Released);
            assert_eq!(scene.live().released_by.as_deref(), Some("admin"));
        }
        let waits = scene.order(OURS, "C");
        scene.nobody_moves(A_WHILE).await;
        assert!(scene.ours.says().paused);
        if stage == 2 {
            // Resumed, and cut off before anyone was told.
            scene.resume();
            scene.restart().await;
            assert_eq!(scene.live().resumed_by.as_deref(), Some("admin"));
        } else {
            scene.resume();
        }
        scene.done(&waits).await;
        scene.phase_is(EstopPhase::None).await;
        assert_eq!(scene.why(ours), None);
        let from = scene.vda.standing();
        assert_eq!(scene.vda.heard()["paused"], true, "{stage}");
        scene.pass(A_WHILE).await;
        assert_eq!(scene.vda.standing(), from);
        let codes = scene.bench.fleet().robot_snapshots();
        let codes = codes.iter().find(|robot| robot.robot_id == vda).unwrap();
        let mut codes = codes.reported_alarms.iter().map(|alarm| &alarm.code);
        assert!(codes.any(|code| code == "VDA5050_PAUSED_AT_ROBOT"));

        scene.vda.pause_by_hand(false);
        scene.both_work().await;
    }
}

/// A robot a person has stays with them through the resume, and says so. It goes on once its
/// key is back on automatic.
#[tokio::test(start_paused = true)]
async fn a_robot_off_automatic_is_left_to_its_person() {
    let mut scene = Scene::new().await;
    let (ours, vda) = (scene.ours.id(), scene.vda.id());
    scene.stop(StopScope::Fleet);
    scene.pass(Duration::from_secs(3)).await;
    scene.ours.is_driven_by_hand(true);
    scene.vda.is_driven_by_hand(true);
    scene.release(None);
    scene.pass(Duration::from_secs(3)).await;
    assert_eq!(scene.why(ours), Some(StandReason::NotAutomatic));
    assert_eq!(scene.why(vda), Some(StandReason::NotAutomatic));
    scene.resume();
    scene.nobody_moves(A_WHILE).await;
    assert_eq!(scene.live().phase, EstopPhase::None, "nobody goes on");
    assert!(scene.ours.says().paused);
    assert_eq!(scene.vda.heard()["paused"], true);

    scene.ours.is_driven_by_hand(false);
    scene.vda.is_driven_by_hand(false);
    scene.both_work().await;
}

/// Someone in a robot's protective field keeps it standing after the resume, and the fleet
/// says so for as long as it lasts. Each is told to go on all the same: that it stands
/// meanwhile, and goes on once they are out of it, is its own doing.
#[tokio::test(start_paused = true)]
async fn a_robot_with_someone_in_its_field_goes_on_once_it_is_clear() {
    let mut scene = Scene::new().await;
    let (ours, vda) = (scene.ours.id(), scene.vda.id());
    scene.stop(StopScope::Fleet);
    scene.pass(Duration::from_secs(3)).await;
    scene.ours.has_someone_in_its_field(true);
    scene.vda.has_someone_in_its_field(true);
    scene.release(None);
    scene.pass(Duration::from_secs(3)).await;
    scene.resume();
    scene.nobody_moves(A_WHILE).await;
    assert_eq!(scene.live().phase, EstopPhase::Resuming);
    assert_eq!(scene.why(ours), Some(StandReason::FieldOccupied));
    assert_eq!(scene.why(vda), Some(StandReason::FieldOccupied));
    assert_eq!(scene.vda.heard()["paused"], false, "told to go on");

    scene.ours.has_someone_in_its_field(false);
    scene.vda.has_someone_in_its_field(false);
    scene.phase_is(EstopPhase::None).await;
    scene.both_work().await;
}

/// One robot's stop holds that robot; the other goes on with its work and takes more. After a
/// stop of both, the resume lets the other go on while the first stands in its own.
#[tokio::test(start_paused = true)]
async fn a_stop_of_one_robot_is_not_the_others() {
    let mut scene = Scene::new().await;
    let ours = scene.ours.id();
    let one = scene.stop(StopScope::Robot(ours));
    scene.pass(Duration::from_secs(3)).await;
    let stood = scene.ours.standing();
    for place in ["X", "B"] {
        let order = scene.order(VDA, place);
        scene.done(&order).await;
    }
    assert_eq!(scene.ours.standing(), stood);
    let live = scene.live();
    assert_eq!(live.stops[0].robot_id, Some(ours));
    assert_eq!(live.stops[0].scope, "robot");

    // Released and not resumed, it still holds nobody else.
    scene.release(Some(one));
    let waits = scene.order(OURS, "C");
    let order = scene.order(VDA, "X");
    scene.done(&order).await;
    let order = scene.order(VDA, "B");
    scene.done(&order).await;
    assert_eq!(scene.ours.standing(), stood);
    assert_eq!(scene.live().phase, EstopPhase::Released);

    let one = scene.stop(StopScope::Robot(ours));
    let all = scene.stop(StopScope::Fleet);
    scene.pass(Duration::from_secs(3)).await;
    scene.release(Some(all));
    scene.nobody_moves(A_WHILE).await;
    assert!(scene.ours_is_stopped(), "its own stop stands");
    assert_eq!(scene.live().phase, EstopPhase::Released);
    let stood = scene.ours.standing();
    scene.resume();
    for place in ["X", "B"] {
        let order = scene.order(VDA, place);
        scene.done(&order).await;
    }
    assert_eq!(scene.ours.standing(), stood, "its own stop stands");
    scene.phase_is(EstopPhase::Engaged).await;
    assert!(scene.latch().resume(person("admin")).is_err());
    scene.release(Some(one));
    scene.pass(A_WHILE).await;
    assert_eq!(scene.ours.standing(), stood);
    scene.resume();
    scene.done(&waits).await;
}

/// A robot out of reach as the stop is released, or until after the resume, does the rest
/// once it is back: before the resume it stands, after it it goes on.
#[tokio::test(start_paused = true)]
async fn a_robot_away_meanwhile_does_the_rest_once_it_is_back() {
    for resumed_first in [false, true] {
        for stopped_first in [true, false] {
            let mut scene = Scene::new().await;
            let ours = scene.ours.id();
            if !stopped_first {
                scene.ours.lose_reach();
                scene.pass(Duration::from_secs(5)).await;
            }
            scene.stop(StopScope::Fleet);
            scene.pass(Duration::from_secs(3)).await;
            if stopped_first {
                scene.ours.lose_reach();
            }
            scene.pass(A_WHILE).await;
            scene.release(None);
            scene.pass(Duration::from_secs(3)).await;
            assert_eq!(scene.why(ours), Some(StandReason::Offline));
            if resumed_first {
                scene.resume();
                scene.pass(A_WHILE).await;
                let done = scene.live();
                assert_eq!(done.phase, EstopPhase::None, "the other went on");
                scene.ours.regain_reach();
            } else {
                scene.ours.regain_reach();
                scene.nobody_moves(A_WHILE).await;
                assert!(scene.ours.says().paused, "stopped first {stopped_first}");
                scene.resume();
            }
            scene.both_work().await;
        }
    }
}

/// What else stops a robot keeps it stopped, and the fleet says what. Reset at the robot, it
/// stands for the resume, or goes on if that is over. So does one whose software cannot let
/// go of the stop.
#[tokio::test(start_paused = true)]
async fn a_robot_something_else_stops_waits_for_a_person() {
    let cases = [
        (Some(StopCause::EstopInput), StandReason::EstopInput),
        (Some(StopCause::HwProtective), StandReason::HwProtective),
        (Some(StopCause::Fault), StandReason::Fault),
        (None, StandReason::ReleaseRefused),
    ];
    for (cause, reason) in cases {
        for reset_first in [true, false] {
            let mut scene = Scene::new().await;
            let ours = scene.ours.id();
            scene.stop(StopScope::Fleet);
            scene.pass(Duration::from_secs(3)).await;
            match cause {
                Some(cause) => scene.ours.is_stopped_by(cause),
                None => scene.ours.knows_no_release(),
            }
            scene.release(None);
            scene.nobody_moves(A_WHILE).await;
            assert_eq!(scene.why(ours), Some(reason));
            if reset_first {
                scene.ours.is_reset();
                scene.nobody_moves(A_WHILE).await;
                assert!(scene.ours.says().paused, "held until the resume");
                assert_eq!(scene.why(ours), None);
                scene.resume();
            } else {
                scene.resume();
                scene.phase_is(EstopPhase::Resuming).await;
                let from = scene.ours.standing();
                scene.pass(A_WHILE).await;
                assert_eq!(scene.live().phase, EstopPhase::None);
                assert_eq!(scene.ours.standing(), from);
                scene.ours.is_reset();
            }
            scene.both_work().await;
        }
    }
}

/// A stop set at any moment after the resume wins over what is still on its way: everyone
/// stops, and stands through what the last release and resume sent.
#[tokio::test(start_paused = true)]
async fn a_stop_after_the_resume_wins() {
    for ticks in 0..8 {
        let mut scene = Scene::new().await;
        scene.stop(StopScope::Fleet);
        scene.pass(Duration::from_secs(3)).await;
        let _waits = scene.order(OURS, "C");
        scene.release(None);
        for _ in 0..ticks / 2 {
            scene.bench.tick().await;
        }
        scene.resume();
        for _ in 0..ticks {
            scene.bench.tick().await;
        }
        scene.stop(StopScope::Fleet);
        scene.pass(Duration::from_secs(2)).await;
        scene.nobody_moves(A_WHILE).await;
        assert_eq!(scene.live().phase, EstopPhase::Engaged);
        assert!(scene.ours_is_stopped());
        assert_eq!(scene.vda.heard()["paused"], true, "{ticks}");

        scene.release(None);
        scene.nobody_moves(A_WHILE).await;
        scene.resume();
        scene.both_work().await;
    }
}

/// Whether an alarm with the code `code` stands about `robot`.
fn stands_about(scene: &Scene, robot: Uuid, code: &str) -> bool {
    let run = scene.bench.run.as_ref().expect("a fleet runs");
    let mut alarms = run.fleet.active_alarms();
    alarms.any(|alarm| alarm.code.as_str() == code && alarm.source == robot.to_string())
}

const NOT_TAKEN: &str = "robot_estop_not_taken";

/// How far apart the nodes of [`a_long_way`] are, m, and how many they are.
const APART: f64 = 10.0;
const NODES: u32 = 10;

/// A way of [`NODES`] nodes east of `FAR`, `N0` first.
fn a_long_way() -> Site {
    let name = |i: u32| format!("N{i}");
    let nodes = (0..NODES).map(|i| node(&name(i), FAR.0 + APART * f64::from(i), FAR.1));
    let links = (1..NODES).flat_map(|i| two_way(&name(i), &name(i - 1), &name(i)));
    Site {
        nodes: nodes.collect(),
        links: links.collect(),
        policy: "{}",
    }
}

/// A robot that is heard and does not stop is let no further than it was as the stop was set,
/// whatever it does about it.
#[tokio::test(start_paused = true)]
async fn a_robot_that_does_not_stop_is_let_no_further() {
    let log = Log::new();
    let ours = ours_at(FAR, &log);
    let mut bench = Bench::new(a_long_way(), vec![Arc::new(ours.clone())], log);
    bench.may_give_up = true;
    bench.knows(&ours);
    bench.start_fleet().await;
    bench.pass(Duration::from_secs(5)).await;
    ours.heeds_no_stop(true);
    bench.submit(HostOrder::moving("O-1", "N9"));
    let robot = ours.clone();
    let drives = move |_: &Bench| robot.standing().0 > FAR.0 + 3.0;
    bench.until(PATIENCE, "it drives", drives).await;
    let latch = bench.fleet().estop_latch();
    let (cause, by) = (LatchCause::RobotStoppedByPerson, StoppedBy::unknown());
    latch.stop(StopScope::Fleet, cause, by);
    bench.pass(Duration::from_mins(2)).await;
    let east = ours.standing().0 - FAR.0;
    let end = APART * f64::from(NODES - 1);
    assert!(east < end - 1.0, "it went {east} m of {end}");
    assert!(!bench.is_completed("O-1"));
}

/// The fleet says of a robot that is heard and does not stop that it may be driving, until it
/// says that it stopped.
#[tokio::test(start_paused = true)]
async fn a_robot_that_does_not_stop_is_told_of() {
    let mut scene = Scene::new().await;
    let ours = scene.ours.id();
    scene.ours.heeds_no_stop(true);
    scene.stop(StopScope::Robot(ours));
    scene.pass(Duration::from_secs(3)).await;
    assert_eq!(scene.live().standing, [], "it may be about to say so");
    scene.pass(Duration::from_secs(5)).await;
    assert_eq!(scene.live().phase, EstopPhase::Engaged);
    assert_eq!(scene.why(ours), Some(StandReason::StopNotTaken));
    assert!(stands_about(&scene, ours, NOT_TAKEN));

    // Out of reach it is no surer that it stands.
    scene.ours.lose_reach();
    scene.pass(A_WHILE).await;
    assert_eq!(scene.why(ours), Some(StandReason::StopUnconfirmed));
    assert!(stands_about(&scene, ours, NOT_TAKEN));
    scene.ours.regain_reach();
    scene.ours.heeds_no_stop(false);
    scene.pass(Duration::from_secs(5)).await;
    assert!(scene.ours_is_stopped());
    assert_eq!(scene.live().standing, []);
    assert!(!stands_about(&scene, ours, NOT_TAKEN));

    scene.release(None);
    scene.pass(Duration::from_secs(3)).await;
    scene.resume();
    scene.both_work().await;
}

/// A robot out of reach as the stop is set may be driving: the frame names it until it is
/// heard stopped. One heard stopped and then lost stands.
#[tokio::test(start_paused = true)]
async fn a_robot_not_heard_since_the_stop_is_named() {
    let mut scene = Scene::new().await;
    let ours = scene.ours.id();
    scene.ours.lose_reach();
    scene.pass(A_WHILE).await;
    scene.stop(StopScope::Fleet);
    scene.pass(Duration::from_secs(2)).await;
    assert_eq!(scene.why(ours), Some(StandReason::StopUnconfirmed));
    assert_eq!(scene.live().standing.len(), 1);
    scene.ours.regain_reach();
    scene.pass(Duration::from_secs(5)).await;
    assert_eq!(scene.live().standing, []);
    assert!(!stands_about(&scene, ours, NOT_TAKEN));
    scene.ours.lose_reach();
    scene.pass(A_WHILE).await;
    assert_eq!(scene.live().standing, []);
}

/// The stops are released and resumed on a fleet just started, before the solution named it a
/// robot. Those that come and stand by them are let out all the same; a stop set meanwhile
/// wins.
#[tokio::test(start_paused = true)]
async fn robots_that_come_after_the_resume_are_let_go_on() {
    for (one, again) in [(false, false), (true, false), (false, true)] {
        let mut scene = Scene::new().await;
        let ours = scene.ours.id();
        let scope = if one {
            StopScope::Robot(ours)
        } else {
            StopScope::Fleet
        };
        scene.stop(scope);
        scene.pass(Duration::from_secs(3)).await;
        scene.bench.cut_fleet();
        scene.pass(Duration::from_secs(2)).await;
        let early = move |latch: &EstopLatch| {
            latch.release(None, person("admin")).unwrap();
            latch.resume(person("admin")).unwrap();
            if again {
                let by = StoppedBy::from(person("operator"));
                latch.stop(scope, LatchCause::RobotStoppedByPerson, by);
            }
        };
        scene.bench.start_fleet_and(Some(&early)).await;
        if again {
            scene.nobody_moves(A_WHILE).await;
            assert!(scene.ours_is_stopped());
            continue;
        }
        scene.pass(Duration::from_secs(10)).await;
        assert!(!scene.ours_is_stopped(), "one {one}");
        if !one {
            // A person may have paused it while no fleet ran.
            scene.vda.pause_by_hand(false);
        }
        scene.both_work().await;
    }
}
