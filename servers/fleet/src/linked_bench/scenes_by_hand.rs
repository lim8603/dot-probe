//! The scenes of a robot with work that a person takes over, drives elsewhere by hand and
//! gives back to automatic. The work stays its own:
//!
//! - It ends in no failure and no hold, and no other robot gets it, which the bench holds
//!   every run to.
//! - Given back, the robot goes on from where it stands then by the ways of the floor: it
//!   does not cut across to the way it had, nor drive back to it. One that kept its order
//!   goes on with that, by a way of its own.
//! - A payload aboard is not fetched again.
//! - Off every way it stands, and an alarm says so, until it is brought back onto one.
//!
//! How long the robot stands before it sets off again is its own to judge, and no scene
//! looks at that.
//!
//! One taken off its charger has no work to keep: its charge is over, and it does the next
//! order that comes.

use std::sync::Arc;
use std::time::Duration;

use probe_fleet_interface::DeviationLimits;
use probe_host_interface::{HostOrder, HostOrderState, HostOrderStep, HostStepKind};
use probe_vda_robot::message::OperatingMode;
use probe_world::RouteGraph;
use uuid::Uuid;

use super::robot::{Dials, OurRobot, OurSpec};
use super::vda::{VdaRobot, VdaSpec};
use super::wire::BenchRobot;
use super::{Bench, HOLDS_WHEN_WITHDRAWN, Log, Site};
use crate::clock;
use crate::fleet_core::tests::{node, two_way};
use crate::overrides::Overrides;
use crate::site_policy::AppliedPolicy;

/// How long a scene's work may take; far past what any of them needs.
const PATIENCE: Duration = Duration::from_mins(6);
/// How long the fleet is gone at a restart.
const GONE: Duration = Duration::from_secs(2);
/// How far off every way a robot on one may be, m.
const ON_A_WAY: f64 = 0.5;
/// How much farther than the shortest way it may drive, m.
const DETOUR: f64 = 2.0;

/// On the other aisle, half way along.
const OTHER_AISLE: (f64, f64) = (35.0, -30.0);
/// Between the aisles, 15 m from either.
const NOWHERE: (f64, f64) = (35.0, -15.0);

/// Where the other robot stands, farther from the payload than the first at the start.
const ASIDE: (f64, f64) = (40.0, 45.0);

/// `N0` to `N8` in a line, 10 m apart, a payload taken up at `N4` and put down at `N8`, and
/// an aisle beside it from `N1` over `Z1`, `Z2` and `Z3` to `N7`. `P` lies off `N4`. All of
/// it is driven both ways.
fn two_aisles() -> Site {
    let name = |i: u32| format!("N{i}");
    let line = (0..9).map(|i| node(&name(i), 10.0 * f64::from(i), 0.0));
    let aside = [
        ("Z1", 10.0, -30.0),
        ("Z2", OTHER_AISLE.0, OTHER_AISLE.1),
        ("Z3", 70.0, -30.0),
        ("P", ASIDE.0, ASIDE.1),
    ];
    let between = [("N1", "Z1"), ("Z1", "Z2"), ("Z2", "Z3"), ("Z3", "N7")];
    let links = (0..8).flat_map(|i| two_way(&format!("L{i}"), &name(i), &name(i + 1)));
    let joined = between.into_iter().chain([("N4", "P")]);
    Site {
        nodes: line.chain(aside.map(|(id, x, y)| node(id, x, y))).collect(),
        links: links
            .chain(joined.flat_map(|(a, b)| two_way(&format!("{a}{b}"), a, b)))
            .collect(),
        policy: "",
    }
}

/// What the robot is, and what it does as a person takes it over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// One of ours, whose model says nothing of how far it may stray from its way.
    Ours,
    /// One of ours whose model does.
    OursWithLimits,
    /// A VDA 5050 robot that keeps its order for as long as it stands on the way of that.
    KeepsItsOrder,
    /// A VDA 5050 robot that clears its order.
    ClearsItsOrder,
}

fn robot(kind: Kind, serial: &'static str, at: (f64, f64), log: &Arc<Log>) -> Arc<dyn BenchRobot> {
    let vda = |taken_over| {
        let spec = VdaSpec {
            taken_over,
            ..VdaSpec::new(serial, at)
        };
        Arc::new(VdaRobot::new(&spec, log))
    };
    match kind {
        Kind::Ours | Kind::OursWithLimits => {
            let spec = OurSpec {
                id: Uuid::new_v4(),
                serial,
                at,
                lag: Duration::from_millis(100),
                dials: Dials::BeforeThePort,
            };
            let robot = OurRobot::new(&spec, log);
            if kind == Kind::OursWithLimits {
                robot.may_stray_no_farther_than(DeviationLimits {
                    path_mm: 500,
                    heading_mrad: 500,
                });
            }
            Arc::new(robot)
        }
        Kind::KeepsItsOrder => vda(OperatingMode::Intervened),
        Kind::ClearsItsOrder => vda(OperatingMode::Manual),
    }
}

fn apart(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// A robot on its way with the transport `T-1`, a person at it, and another robot that
/// could do that work and stands nearer to it once the first is away.
struct Scene {
    bench: Bench,
    first: Arc<dyn BenchRobot>,
    other: Arc<dyn BenchRobot>,
    floor: RouteGraph,
    laden: bool,
    /// How many times a robot was sent to where the payload was by then.
    fetches: usize,
}

impl Scene {
    /// The robot is taken over 2 m along a link, on the way to the payload or, `laden`, with it.
    async fn taken_over(kind: Kind, laden: bool) -> Self {
        let mut scene = Self::under_way(kind, laden).await;
        scene.first.is_driven_by_hand(true);
        scene.bench.pass(Duration::from_secs(3)).await;
        scene.fetches = scene.bench.witness.fetches("T-1");
        scene
    }

    /// The robot is there, and nobody has it.
    async fn under_way(kind: Kind, laden: bool) -> Self {
        let log = Log::new();
        let first = robot(kind, "R-01", (0.0, 0.0), &log);
        let other = robot(kind, "R-02", ASIDE, &log);
        let site = two_aisles();
        let floor = RouteGraph::from_nodes_and_links(site.nodes.clone(), &site.links);
        let mut bench = Bench::new(site, vec![Arc::clone(&first), Arc::clone(&other)], log);
        for robot in bench.robots.clone() {
            bench.knows(&*robot);
        }
        bench.start_fleet().await;
        bench.pass(Duration::from_secs(5)).await;
        let steps = match kind {
            // People load and unload ours.
            Kind::Ours | Kind::OursWithLimits => Vec::new(),
            Kind::KeepsItsOrder | Kind::ClearsItsOrder => vec![
                HostOrderStep::new(HostStepKind::Pick, "N4"),
                HostOrderStep::new(HostStepKind::Drop, "N8"),
            ],
        };
        bench.submit(HostOrder::new("T-1", "N4", "N8", "pallet").with_steps(steps));
        let there = if laden { 52.0 } else { 12.0 };
        bench
            .until(PATIENCE, "it is under way", |_| first.standing().0 > there)
            .await;
        let fetches = bench.witness.fetches("T-1");
        Self {
            bench,
            first,
            other,
            floor,
            laden,
            fetches,
        }
    }

    async fn is_driven_to(&mut self, place: (f64, f64)) {
        self.first.is_driven_to(place);
        self.is_brought_to(place).await;
    }

    /// Ticks until the person who drives it there has it at `place`.
    async fn is_brought_to(&mut self, place: (f64, f64)) {
        let first = Arc::clone(&self.first);
        self.bench
            .until(PATIENCE, "it is where the person wants it", |_| {
                apart(first.standing(), place) < 0.01
            })
            .await;
        self.bench.pass(Duration::from_secs(3)).await;
    }

    /// Whether the alarm `code` stands about `source`.
    fn is_told(&mut self, source: &str, code: &str) -> bool {
        let mut alarms = self.bench.fleet().active_alarms();
        alarms.any(|a| a.source == source && a.code.as_str() == code)
    }

    /// Given back to automatic, the robot does the rest of its work, which takes it `way`
    /// metres from where it stands; `None` where the way back to it is the robot's own.
    async fn goes_on(self, way: Option<f64>) {
        self.first.is_driven_by_hand(false);
        Box::pin(self.finishes(way)).await;
    }

    /// On automatic, it does the rest of its work, which takes it `way` metres from here.
    async fn finishes(mut self, way: Option<f64>) {
        let from = clock::now();
        let mut was = self.first.standing();
        let mut driven = 0.0;
        while !self.bench.is_completed("T-1") {
            if clock::since(from) >= PATIENCE {
                self.bench.fail("its work does not come to an end");
            }
            self.bench.tick().await;
            let at = self.first.standing();
            driven += apart(was, at);
            was = at;
            let off = self.floor.distance_to_network(at.0, at.1);
            let off = off.expect("a floor with ways");
            if off > ON_A_WAY {
                let why = format!("it leaves the ways of the floor: {off:.1} m off at {at:?}");
                self.bench.fail(&why);
            }
            if let Some(way) = way.filter(|way| driven > way + DETOUR) {
                let why = format!("it drove {driven:.1} m, and its work is {way} m from there");
                self.bench.fail(&why);
            }
        }
        if self.laden {
            let fetches = self.bench.witness.fetches("T-1");
            assert_eq!(fetches, self.fetches, "its payload is aboard already");
        }
        let still = apart(self.other.standing(), ASIDE) < 0.01;
        if apart(self.first.standing(), (80.0, 0.0)) > 0.3 || !still {
            self.bench.fail("another robot did its work");
        }
    }
}

/// Where the person takes the robot before giving it back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Moved {
    Not,
    /// Along its way, to before the node it came by last.
    Back,
    /// Along its way, past the node it was driving to.
    Ahead,
    ToTheOtherAisle,
    /// Off every way, given back there, and brought onto the other aisle afterwards.
    OffTheWays,
    /// Beside the end of the line, off its node but near enough for the fleet to bring it
    /// back onto that.
    BesideTheEnd,
    /// To the other aisle, the fleet started anew meanwhile.
    AcrossARestart,
}

/// Has a robot of `kind` taken over on the way to the payload or, `laden`, with it, `moved`
/// and given back, and holds it to the rules of the module.
async fn play(kind: Kind, laden: bool, moved: Moved) {
    let mut scene = Scene::taken_over(kind, laden).await;
    // The node it came by last, and how far its work is from the other aisle.
    let x = if laden { 50.0 } else { 10.0 };
    let from_the_aisle = from_the_aisle(laden);
    match moved {
        Moved::Not => {
            scene.bench.pass(Duration::from_secs(20)).await;
            let way = 80.0 - scene.first.standing().0;
            scene.goes_on(Some(way)).await;
        }
        Moved::Back => {
            scene.is_driven_to((x - 6.0, 0.0)).await;
            scene.goes_on(Some(86.0 - x)).await;
        }
        Moved::Ahead => {
            scene.is_driven_to((x + 15.0, 0.0)).await;
            // One that keeps its order goes on with that, by whatever way it takes to it.
            let way = (kind != Kind::KeepsItsOrder).then_some(65.0 - x);
            scene.goes_on(way).await;
        }
        Moved::ToTheOtherAisle => {
            scene.is_driven_to(OTHER_AISLE).await;
            scene.goes_on(Some(from_the_aisle)).await;
        }
        Moved::OffTheWays => {
            scene.is_driven_to(NOWHERE).await;
            scene.first.is_driven_by_hand(false);
            for _ in 0..40 {
                scene.bench.pass(Duration::from_secs(1)).await;
                let off = apart(scene.first.standing(), NOWHERE);
                if off > 0.1 {
                    let why = format!("off every way, it set off all the same: {off:.1} m");
                    scene.bench.fail(&why);
                }
            }
            let robot = scene.first.id().to_string();
            if !scene.is_told(&robot, "off_graph") {
                scene
                    .bench
                    .fail("nobody is told that it stands off every way");
            }
            scene.first.is_driven_by_hand(true);
            scene.is_driven_to(OTHER_AISLE).await;
            scene.goes_on(Some(from_the_aisle)).await;
        }
        Moved::BesideTheEnd => {
            scene.is_driven_to((-0.8, 0.0)).await;
            // It is off the ways by more than one on them may be, until it is back.
            scene.first.is_driven_by_hand(false);
            let first = Arc::clone(&scene.first);
            let back = |_: &Bench| first.standing().0 > -0.1;
            scene
                .bench
                .until(PATIENCE, "it is back at the node", back)
                .await;
            scene.finishes(Some(80.0)).await;
        }
        Moved::AcrossARestart => {
            scene.first.is_driven_to(OTHER_AISLE);
            let first = Arc::clone(&scene.first);
            scene
                .bench
                .until(PATIENCE, "it is on its way there", |_| {
                    first.standing().1 < -10.0
                })
                .await;
            // Elsewhere than the ledger knows it, it may be doubted at first.
            scene.bench.may_accuse = true;
            scene.bench.cut_fleet();
            scene.bench.pass(GONE).await;
            scene.bench.start_fleet().await;
            scene.is_brought_to(OTHER_AISLE).await;
            scene.goes_on(Some(from_the_aisle)).await;
        }
    }
}

const KINDS: [Kind; 4] = [
    Kind::Ours,
    Kind::OursWithLimits,
    Kind::KeepsItsOrder,
    Kind::ClearsItsOrder,
];

/// Every kind of robot, on its way to the payload and with it aboard.
fn cases() -> impl Iterator<Item = (Kind, bool)> {
    let each = |kind| [(kind, false), (kind, true)];
    KINDS.into_iter().flat_map(each)
}

/// The rest of the way of the work from the other aisle, m.
fn from_the_aisle(laden: bool) -> f64 {
    if laden { 75.0 } else { 125.0 }
}

/// The fleet is cut off at each of the ticks in which it hears that the robot is taken over,
/// or that it is back on automatic elsewhere, calls its drive off and sends it out again,
/// with a ledger that writes at once and with one that writes late. Whatever got to the
/// robot and to the ledger by then, the next run has the same robot do the work.
async fn cut_off_after(ticks: &[usize], late: Duration) {
    for (kind, laden) in cases() {
        for cut_as_it_is_given_back in [false, true] {
            for &ticks in ticks {
                let mut scene = Scene::under_way(kind, laden).await;
                scene.bench.ledger.lag = late;
                scene.bench.may_accuse = true;
                scene.bench.log.note(&format!(
                    "{kind:?}, laden {laden}, a ledger {late:?} late, cut {ticks} ticks after it is given back {cut_as_it_is_given_back}"
                ));
                scene.first.is_driven_by_hand(true);
                if cut_as_it_is_given_back {
                    scene.is_driven_to(OTHER_AISLE).await;
                    scene.first.is_driven_by_hand(false);
                }
                for _ in 0..ticks {
                    scene.bench.tick().await;
                }
                scene.bench.cut_fleet();
                scene.bench.pass(GONE).await;
                scene.bench.start_fleet().await;
                if cut_as_it_is_given_back {
                    scene.finishes(Some(from_the_aisle(laden))).await;
                } else {
                    scene.is_driven_to(OTHER_AISLE).await;
                    scene.goes_on(Some(from_the_aisle(laden))).await;
                }
            }
        }
    }
}

#[tokio::test(start_paused = true)]
async fn it_keeps_its_work_with_the_fleet_cut_off() {
    Box::pin(cut_off_after(&[2], Duration::ZERO)).await;
}

#[tokio::test(start_paused = true)]
async fn it_keeps_its_work_with_the_fleet_cut_off_and_a_ledger_that_writes_late() {
    Box::pin(cut_off_after(&[4], Duration::from_millis(700))).await;
}

#[tokio::test(start_paused = true)]
#[ignore = "takes minutes: every tick of the first two seconds"]
async fn it_keeps_its_work_whenever_the_fleet_is_cut_off() {
    let ticks: Vec<usize> = (0..10).collect();
    for late in [Duration::ZERO, Duration::from_millis(700)] {
        Box::pin(cut_off_after(&ticks, late)).await;
    }
}

/// The robot is taken over, moved and given back all while no fleet runs. The next one finds
/// it elsewhere, on automatic.
#[tokio::test(start_paused = true)]
async fn it_keeps_its_work_moved_while_no_fleet_ran() {
    for (kind, laden) in cases() {
        let mut scene = Scene::under_way(kind, laden).await;
        scene.bench.may_accuse = true;
        scene.bench.cut_fleet();
        scene.first.is_driven_by_hand(true);
        scene.is_driven_to(OTHER_AISLE).await;
        scene.first.is_driven_by_hand(false);
        scene.bench.pass(GONE).await;
        scene.bench.start_fleet().await;
        scene.finishes(Some(from_the_aisle(laden))).await;
    }
}

/// So it is for one out of reach meanwhile, the same fleet there all along.
#[tokio::test(start_paused = true)]
async fn it_keeps_its_work_moved_out_of_reach() {
    for (kind, laden) in cases() {
        let mut scene = Scene::under_way(kind, laden).await;
        scene.bench.may_accuse = true;
        scene.first.lose_reach();
        scene.first.is_driven_by_hand(true);
        scene.is_driven_to(OTHER_AISLE).await;
        scene.first.is_driven_by_hand(false);
        scene.bench.pass(GONE).await;
        scene.first.regain_reach();
        scene.finishes(Some(from_the_aisle(laden))).await;
    }
}

/// A person turns the key back and forth a few times, faster than the fleet hears of it.
#[tokio::test(start_paused = true)]
async fn it_keeps_its_work_with_its_key_turned_back_and_forth() {
    for (kind, laden) in cases() {
        for apart in [100, 300, 900].map(Duration::from_millis) {
            let mut scene = Scene::taken_over(kind, laden).await;
            scene.is_driven_to(OTHER_AISLE).await;
            for _ in 0..4 {
                scene.first.is_driven_by_hand(false);
                scene.bench.pass(apart).await;
                scene.first.is_driven_by_hand(true);
                scene.bench.pass(apart).await;
            }
            scene.goes_on(Some(from_the_aisle(laden))).await;
        }
    }
}

/// Sent out again from the other aisle, the robot is taken over once more on its way and
/// brought back to the line.
#[tokio::test(start_paused = true)]
async fn it_keeps_its_work_taken_over_again() {
    for (kind, laden) in cases() {
        for driven in [0.1, 5.0] {
            let mut scene = Scene::taken_over(kind, laden).await;
            scene.is_driven_to(OTHER_AISLE).await;
            scene.first.is_driven_by_hand(false);
            let first = Arc::clone(&scene.first);
            let off_again = |_: &Bench| apart(first.standing(), OTHER_AISLE) > driven;
            scene
                .bench
                .until(PATIENCE, "it is under way again", off_again)
                .await;
            scene.first.is_driven_by_hand(true);
            scene.bench.pass(Duration::from_secs(1)).await;
            let x = if laden { 50.0 } else { 10.0 };
            scene.is_driven_to((x, 0.0)).await;
            scene.goes_on(Some(80.0 - x)).await;
        }
    }
}

/// The robot is taken over as it comes to where its payload is, or where that goes, and
/// before, while or after it handles it there. Moved elsewhere and given back, it does the
/// work that is left, or the work is held for a person where nobody can tell how far it got.
#[tokio::test(start_paused = true)]
async fn it_is_taken_over_where_it_handles_its_payload() {
    let mut held = 0;
    for kind in [Kind::KeepsItsOrder, Kind::ClearsItsOrder] {
        for (laden, x) in [(false, 40.0), (true, 80.0)] {
            for ticks in 0..12 {
                let mut scene = Scene::under_way(kind, laden).await;
                scene.bench.may_give_up = true;
                let first = Arc::clone(&scene.first);
                let there = |_: &Bench| first.standing().0 > x - 0.01;
                scene.bench.until(PATIENCE, "it is there", there).await;
                scene
                    .bench
                    .log
                    .note(&format!("{kind:?}, {laden}, {ticks} ticks after it came"));
                for _ in 0..ticks * 3 {
                    scene.bench.tick().await;
                }
                if scene.bench.is_completed("T-1") {
                    continue;
                }
                scene.first.is_driven_by_hand(true);
                scene.bench.pass(Duration::from_secs(1)).await;
                scene.is_driven_to((70.0, -30.0)).await;
                scene.first.is_driven_by_hand(false);
                let ends = |b: &Bench| b.is_completed("T-1") || !b.held().is_empty();
                scene
                    .bench
                    .until(PATIENCE, "its work is done or held", ends)
                    .await;
                let done = scene.bench.is_completed("T-1");
                // One that takes orders with a person at it may have had the next by then, and
                // let it go where the payload is.
                if ticks == 0 && !done && kind == Kind::ClearsItsOrder {
                    scene.bench.fail("it had not begun to handle it");
                }
                held += usize::from(!done);
            }
        }
    }
    assert!(held > 0, "none was taken over in the middle of it");
}

/// A person takes the robot off its charger, brings it elsewhere and gives it back, with no
/// fleet to hear of it: none runs, or the robot is out of reach. The robot is not taken to
/// charge on where it stands now, which would keep every order from it without a word.
#[tokio::test(start_paused = true)]
async fn a_robot_taken_off_its_charger_unheard_works_on() {
    for taken_over in [OperatingMode::Manual, OperatingMode::Intervened] {
        for fleet_runs in [false, true] {
            let log = Log::new();
            let spec = VdaSpec {
                charge: 25.0,
                taken_over,
                ..VdaSpec::new("R-01", (0.0, 0.0))
            };
            let robot = VdaRobot::new(&spec, &log);
            let mut bench = Bench::new(two_aisles(), vec![Arc::new(robot.clone())], log);
            bench.chargers = vec![("dock".to_owned(), (20.0, 0.0))];
            bench.knows(&robot);
            bench.may_accuse = true;
            bench.start_fleet().await;
            bench
                .until(PATIENCE, "it has charged a while", |_| robot.charge() > 0.6)
                .await;
            if fleet_runs {
                robot.lose_reach();
            } else {
                bench.cut_fleet();
            }
            robot.is_driven_by_hand(true);
            robot.is_driven_to(OTHER_AISLE);
            bench
                .until(PATIENCE, "it is where the person wants it", |_| {
                    apart(robot.standing(), OTHER_AISLE) < 0.01
                })
                .await;
            robot.is_driven_by_hand(false);
            bench.pass(GONE).await;
            if fleet_runs {
                robot.regain_reach();
            } else {
                bench.start_fleet().await;
            }
            bench.submit(HostOrder::moving("O-1", "N8"));
            bench
                .until(PATIENCE, "it does the next order", |b| {
                    b.is_completed("O-1")
                })
                .await;
        }
    }
}

/// So it is for one that goes out of reach as it is told to charge and is taken off the
/// charger before it is heard to charge: the fleet, there all along, hears only that it
/// began.
#[tokio::test(start_paused = true)]
async fn a_robot_taken_off_its_charger_before_it_is_heard_to_charge_works_on() {
    let log = Log::new();
    let spec = VdaSpec {
        charge: 25.0,
        ..VdaSpec::new("R-01", (20.0, 0.0))
    };
    let robot = VdaRobot::new(&spec, &log);
    let mut bench = Bench::new(two_aisles(), vec![Arc::new(robot.clone())], log);
    bench.chargers = vec![("dock".to_owned(), (20.0, 0.0))];
    bench.knows(&robot);
    bench.may_accuse = true;
    bench.start_fleet().await;
    bench
        .until(PATIENCE, "it is told to charge", |_| {
            !robot.events().order_id.is_empty()
        })
        .await;
    robot.lose_reach();
    robot.is_driven_by_hand(true);
    robot.is_driven_to((10.0, 0.0));
    bench
        .until(PATIENCE, "it is where the person wants it", |_| {
            apart(robot.standing(), (10.0, 0.0)) < 0.01
        })
        .await;
    robot.is_driven_by_hand(false);
    robot.regain_reach();
    bench.submit(HostOrder::moving("O-1", "N8"));
    bench
        .until(PATIENCE, "it does the next order", |b| {
            b.is_completed("O-1")
        })
        .await;
}

/// The person has the robot for longer than anything the fleet waits for. Nothing ends its
/// work, and somebody is told that it waits.
#[tokio::test(start_paused = true)]
async fn it_keeps_its_work_however_long_a_person_has_it() {
    for (kind, laden) in cases() {
        let mut scene = Scene::taken_over(kind, laden).await;
        scene.is_driven_to(OTHER_AISLE).await;
        scene.bench.pass(Duration::from_mins(5)).await;
        scene.goes_on(Some(from_the_aisle(laden))).await;
    }
}

/// The upstream withdraws the order while a person has its robot. With no payload aboard it
/// ends cancelled, and the robot does other work once it is on automatic; with one it is
/// held, as any whose robot carries it.
#[tokio::test(start_paused = true)]
async fn its_order_is_withdrawn_while_a_person_has_it() {
    for (kind, laden) in cases() {
        let mut scene = Scene::taken_over(kind, laden).await;
        scene.is_driven_to(OTHER_AISLE).await;
        let policy = AppliedPolicy::read(HOLDS_WHEN_WITHDRAWN).expect("a policy");
        scene.bench.fleet().apply_policy(policy);
        scene.bench.withdraw("T-1");
        scene.bench.pass(Duration::from_secs(5)).await;
        let is_held = |b: &Bench| b.held().iter().any(|held| held.external_id == "T-1");
        assert_eq!(is_held(&scene.bench), laden, "{kind:?}");
        let ended = scene.bench.state_of("T-1") == Some(HostOrderState::Cancelled);
        assert_eq!(ended, !laden, "{kind:?}");
        scene.first.is_driven_by_hand(false);
        if laden {
            // It waits for a person to see to its payload.
            scene.bench.pass(Duration::from_mins(1)).await;
            let stands = apart(scene.first.standing(), OTHER_AISLE) < 0.1;
            assert!(stands, "{kind:?}");
            continue;
        }
        let order = HostOrder::moving("O-2", "N8").pinned_to(Some("R-01".to_owned()));
        scene.bench.submit(order);
        scene
            .bench
            .until(PATIENCE, "it does other work", |b| b.is_completed("O-2"))
            .await;
    }
}

/// The upstream asks to withdraw an order while a person has the robot that carries its
/// payload, and is refused. Given back, the robot takes the payload where it goes.
#[tokio::test(start_paused = true)]
async fn its_order_is_not_withdrawn_while_a_person_has_it_loaded() {
    for (kind, laden) in cases() {
        if !laden {
            continue;
        }
        let mut scene = Scene::taken_over(kind, laden).await;
        scene.is_driven_to(OTHER_AISLE).await;
        scene.bench.withdraw("T-1");
        scene.bench.pass(Duration::from_secs(5)).await;
        assert!(scene.bench.is_refused("T-1"), "{kind:?}");
        scene.goes_on(Some(from_the_aisle(laden))).await;
    }
}

/// Where the work goes is switched off while a person has the robot. The robot waits where
/// it stands, an alarm says why, and it goes on once the place is switched on again.
#[tokio::test(start_paused = true)]
async fn where_its_work_goes_is_switched_off_while_a_person_has_it() {
    for (kind, laden) in cases() {
        let mut scene = Scene::taken_over(kind, laden).await;
        scene.is_driven_to(OTHER_AISLE).await;
        let to = if laden { "N8" } else { "N4" };
        let switch = |on| Overrides::from_wire([("node", to, on)]);
        scene.bench.fleet().set_overrides(switch(false));
        scene.first.is_driven_by_hand(false);
        scene.bench.pass(Duration::from_mins(1)).await;
        assert!(
            apart(scene.first.standing(), OTHER_AISLE) < 0.1,
            "{kind:?}, {laden}"
        );
        if !scene.is_told("fleet", "fleet_route_unavailable") {
            scene.bench.fail("nobody is told why it waits");
        }
        scene.bench.fleet().set_overrides(switch(true));
        scene.finishes(Some(from_the_aisle(laden))).await;
    }
}

/// Two robots of either kind are taken over on their ways, and each is brought onto the way
/// of the other. Given back at once, both do their work, and neither drives into the other.
#[tokio::test(start_paused = true)]
async fn two_robots_brought_onto_each_others_way_do_their_work() {
    for one_kind in KINDS {
        for other_kind in KINDS {
            let log = Log::new();
            let both = [
                robot(one_kind, "R-01", (0.0, 0.0), &log),
                robot(other_kind, "R-02", (10.0, -30.0), &log),
            ];
            let mut bench = Bench::new(two_aisles(), both.to_vec(), log);
            for robot in &both {
                bench.knows(&**robot);
            }
            bench.start_fleet().await;
            bench.pass(Duration::from_secs(5)).await;
            for (order, serial, to) in [("O-1", "R-01", "N8"), ("O-2", "R-02", "Z3")] {
                let order = HostOrder::moving(order, to).pinned_to(Some(serial.to_owned()));
                bench.submit(order);
            }
            bench
                .until(PATIENCE, "both are under way", |_| {
                    both[0].standing().0 > 12.0 && both[1].standing().0 > 12.0
                })
                .await;
            for robot in &both {
                robot.is_driven_by_hand(true);
            }
            bench.pass(Duration::from_secs(1)).await;
            // Past each other, one after the other.
            for (i, place) in [
                (0, (5.0, -15.0)),
                (1, (60.0, -10.0)),
                (1, (40.0, 0.0)),
                (0, (50.0, -30.0)),
            ] {
                both[i].is_driven_to(place);
                bench
                    .until(PATIENCE, "it is there", |_| {
                        apart(both[i].standing(), place) < 0.01
                    })
                    .await;
            }
            // Time to turn it along the way it was brought onto.
            bench.pass(Duration::from_secs(3)).await;
            for robot in &both {
                robot.is_driven_by_hand(false);
            }
            bench
                .until(PATIENCE, "both orders are done", |b| {
                    b.is_completed("O-1") && b.is_completed("O-2")
                })
                .await;
        }
    }
}

/// Has each kind of robot taken over, moved and given back, on its way to the payload and
/// then with it aboard.
macro_rules! scenes {
    ($($(#[$note:meta])* $name:ident: $kind:ident, $moved:ident;)*) => {$(
        $(#[$note])*
        #[tokio::test(start_paused = true)]
        async fn $name() {
            for laden in [false, true] {
                play(Kind::$kind, laden, Moved::$moved).await;
            }
        }
    )*};
}

scenes! {
    ours_given_back_where_it_stood_goes_on: Ours, Not;
    ours_driven_back_along_its_way_goes_on: Ours, Back;
    ours_driven_ahead_along_its_way_goes_on: Ours, Ahead;
    ours_driven_to_the_other_aisle_goes_on_from_there: Ours, ToTheOtherAisle;
    ours_driven_off_every_way_waits_to_be_brought_back: Ours, OffTheWays;
    ours_driven_elsewhere_across_a_restart_goes_on_from_there: Ours, AcrossARestart;
    ours_driven_beside_a_node_is_brought_back_onto_it: Ours, BesideTheEnd;
}

scenes! {
    ours_with_limits_given_back_where_it_stood_goes_on: OursWithLimits, Not;
    ours_with_limits_driven_back_along_its_way_goes_on: OursWithLimits, Back;
    ours_with_limits_driven_ahead_along_its_way_goes_on: OursWithLimits, Ahead;
    ours_with_limits_driven_to_the_other_aisle_goes_on_from_there: OursWithLimits, ToTheOtherAisle;
    ours_with_limits_driven_off_every_way_waits_to_be_brought_back: OursWithLimits, OffTheWays;
    ours_with_limits_driven_elsewhere_across_a_restart_goes_on: OursWithLimits, AcrossARestart;
    ours_with_limits_driven_beside_a_node_is_brought_back_onto_it: OursWithLimits, BesideTheEnd;
}

scenes! {
    one_that_keeps_its_order_goes_on_where_it_stood: KeepsItsOrder, Not;
    one_that_keeps_its_order_driven_back_along_its_way_goes_on: KeepsItsOrder, Back;
    one_that_keeps_its_order_driven_ahead_along_its_way_goes_on: KeepsItsOrder, Ahead;
    one_that_keeps_its_order_goes_on_from_the_other_aisle: KeepsItsOrder, ToTheOtherAisle;
    one_that_keeps_its_order_waits_off_every_way: KeepsItsOrder, OffTheWays;
    one_that_keeps_its_order_goes_on_across_a_restart: KeepsItsOrder, AcrossARestart;
    one_that_keeps_its_order_is_brought_back_onto_a_node: KeepsItsOrder, BesideTheEnd;
}

scenes! {
    one_that_clears_its_order_goes_on_where_it_stood: ClearsItsOrder, Not;
    one_that_clears_its_order_driven_back_along_its_way_goes_on: ClearsItsOrder, Back;
    one_that_clears_its_order_driven_ahead_along_its_way_goes_on: ClearsItsOrder, Ahead;
    one_that_clears_its_order_goes_on_from_the_other_aisle: ClearsItsOrder, ToTheOtherAisle;
    one_that_clears_its_order_waits_off_every_way: ClearsItsOrder, OffTheWays;
    one_that_clears_its_order_goes_on_across_a_restart: ClearsItsOrder, AcrossARestart;
    one_that_clears_its_order_is_brought_back_onto_a_node: ClearsItsOrder, BesideTheEnd;
}
