//! The scenes of a robot with work that a person takes over, drives elsewhere by hand and
//! gives back to automatic. The work stays its own:
//!
//! - It ends in no failure and no hold, and no other robot gets it, which the bench holds
//!   every run to.
//! - Given back, the robot goes on from where it stands then by the ways of the floor: it
//!   does not cut across to the way it had, nor drive back to it.
//! - A payload aboard is not fetched again.
//! - Off every way it stands, and an alarm says so, until it is brought back onto one.
//!
//! How long the robot stands before it sets off again is its own to judge, and no scene
//! looks at that.

use std::sync::Arc;
use std::time::Duration;

use probe_fleet_interface::DeviationLimits;
use probe_host_interface::{HostOrder, HostOrderStep, HostStepKind};
use probe_world::RouteGraph;
use uuid::Uuid;

use super::robot::{Dials, OurRobot, OurSpec};
use super::vda::{TakenOver, VdaRobot, VdaSpec};
use super::wire::BenchRobot;
use super::{Bench, Log, Site};
use crate::clock;
use crate::fleet_core::tests::{node, two_way};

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
    /// One of ours that stops itself once it strayed too far.
    OursWithLimits,
    /// A VDA 5050 robot that keeps its order.
    KeepsItsOrder,
    /// A VDA 5050 robot that clears its order.
    ClearsItsOrder,
}

enum Robot {
    Ours(OurRobot),
    Vda(VdaRobot, TakenOver),
}

impl Robot {
    fn new(kind: Kind, serial: &'static str, at: (f64, f64), log: &Arc<Log>) -> Self {
        let vda = |how| Self::Vda(VdaRobot::new(&VdaSpec::new(serial, at), log), how);
        let ours = || {
            let spec = OurSpec {
                id: Uuid::new_v4(),
                serial,
                at,
                lag: Duration::from_millis(100),
                dials: Dials::BeforeThePort,
            };
            OurRobot::new(&spec, log)
        };
        match kind {
            Kind::Ours => Self::Ours(ours()),
            Kind::OursWithLimits => {
                let robot = ours();
                robot.may_stray_no_farther_than(DeviationLimits {
                    path_mm: 500,
                    heading_mrad: 500,
                });
                Self::Ours(robot)
            }
            Kind::KeepsItsOrder => vda(TakenOver::Intervened),
            Kind::ClearsItsOrder => vda(TakenOver::Manual),
        }
    }

    fn on_the_bench(&self) -> Arc<dyn BenchRobot> {
        match self {
            Self::Ours(robot) => Arc::new(robot.clone()),
            Self::Vda(robot, _) => Arc::new(robot.clone()),
        }
    }

    /// A person takes it over, or gives it back to automatic.
    fn is_by_hand(&self, by_hand: bool) {
        match self {
            Self::Ours(robot) => robot.is_driven_by_hand(by_hand),
            Self::Vda(robot, how) => robot.is_taken_over(by_hand.then_some(*how)),
        }
    }

    fn is_driven_to(&self, place: (f64, f64)) {
        match self {
            Self::Ours(robot) => robot.is_driven_to(place),
            Self::Vda(robot, _) => robot.is_driven_to(place),
        }
    }
}

fn apart(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// A robot on its way with the transport `T-1`, a person at it, and another robot that
/// could do that work and stands nearer to it once the first is away.
struct Scene {
    bench: Bench,
    robot: Robot,
    first: Arc<dyn BenchRobot>,
    other: Arc<dyn BenchRobot>,
    floor: RouteGraph,
    laden: bool,
    fetches: usize,
}

impl Scene {
    /// The robot is taken over 2 m along a link, on the way to the payload or, `laden`, with it.
    async fn taken_over(kind: Kind, laden: bool) -> Self {
        let log = Log::new();
        let robot = Robot::new(kind, "R-01", (0.0, 0.0), &log);
        let other = Robot::new(kind, "R-02", ASIDE, &log).on_the_bench();
        let first = robot.on_the_bench();
        let site = two_aisles();
        let floor = RouteGraph::from_nodes_and_links(site.nodes.clone(), &site.links);
        let mut bench = Bench::new(site, vec![Arc::clone(&first), Arc::clone(&other)], log);
        for robot in bench.robots.clone() {
            bench.knows(&*robot);
        }
        bench.start_fleet().await;
        bench.pass(Duration::from_secs(5)).await;
        let steps = match robot {
            // People load and unload ours.
            Robot::Ours(_) => Vec::new(),
            Robot::Vda(..) => vec![
                HostOrderStep::new(HostStepKind::Pick, "N4"),
                HostOrderStep::new(HostStepKind::Drop, "N8"),
            ],
        };
        bench.submit(HostOrder::new("T-1", "N4", "N8", "pallet").with_steps(steps));
        let there = if laden { 52.0 } else { 12.0 };
        bench
            .until(PATIENCE, "it is under way", |_| first.standing().0 > there)
            .await;
        robot.is_by_hand(true);
        bench.pass(Duration::from_secs(3)).await;
        let fetches = bench.witness.fetches("T-1");
        Self {
            bench,
            robot,
            first,
            other,
            floor,
            laden,
            fetches,
        }
    }

    async fn is_driven_to(&mut self, place: (f64, f64)) {
        self.robot.is_driven_to(place);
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

    /// Whether an alarm says of the robot that it stands off every way.
    fn is_told_off_every_way(&mut self) -> bool {
        let robot = self.first.id().to_string();
        let mut alarms = self.bench.fleet().active_alarms();
        alarms.any(|a| a.source == robot && a.code.as_str() == "off_graph")
    }

    /// Given back to automatic, the robot does the rest of its work, which takes it `way`
    /// metres from where it stands.
    async fn goes_on(mut self, way: f64) {
        self.robot.is_by_hand(false);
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
            if driven > way + DETOUR {
                let why = format!("it drove {driven:.1} m, and its work is {way} m from there");
                self.bench.fail(&why);
            }
        }
        if self.laden {
            let fetches = self.bench.witness.fetches("T-1");
            assert_eq!(fetches, self.fetches, "its payload is aboard already");
        }
        assert!(apart(self.first.standing(), (80.0, 0.0)) < 0.3);
        assert!(apart(self.other.standing(), ASIDE) < 0.01);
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
    /// To the other aisle, the fleet started anew meanwhile.
    AcrossARestart,
}

/// Has a robot of `kind` taken over on the way to the payload or, `laden`, with it, `moved`
/// and given back, and holds it to the rules of the module.
async fn play(kind: Kind, laden: bool, moved: Moved) {
    let mut scene = Scene::taken_over(kind, laden).await;
    // The node it came by last, and how far its work is from the other aisle.
    let x = if laden { 50.0 } else { 10.0 };
    let from_the_aisle = if laden { 75.0 } else { 125.0 };
    match moved {
        Moved::Not => {
            scene.bench.pass(Duration::from_secs(20)).await;
            let way = 80.0 - scene.first.standing().0;
            scene.goes_on(way).await;
        }
        Moved::Back => {
            scene.is_driven_to((x - 6.0, 0.0)).await;
            scene.goes_on(86.0 - x).await;
        }
        Moved::Ahead => {
            scene.is_driven_to((x + 15.0, 0.0)).await;
            scene.goes_on(65.0 - x).await;
        }
        Moved::ToTheOtherAisle => {
            scene.is_driven_to(OTHER_AISLE).await;
            scene.goes_on(from_the_aisle).await;
        }
        Moved::OffTheWays => {
            scene.is_driven_to(NOWHERE).await;
            scene.robot.is_by_hand(false);
            for _ in 0..40 {
                scene.bench.pass(Duration::from_secs(1)).await;
                let off = apart(scene.first.standing(), NOWHERE);
                if off > 0.1 {
                    let why = format!("off every way, it set off all the same: {off:.1} m");
                    scene.bench.fail(&why);
                }
            }
            if !scene.is_told_off_every_way() {
                scene
                    .bench
                    .fail("nobody is told that it stands off every way");
            }
            scene.robot.is_by_hand(true);
            scene.is_driven_to(OTHER_AISLE).await;
            scene.goes_on(from_the_aisle).await;
        }
        Moved::AcrossARestart => {
            scene.robot.is_driven_to(OTHER_AISLE);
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
            scene.goes_on(from_the_aisle).await;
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

// One of ours without limits.
scenes! {
    ours_given_back_where_it_stood_goes_on: Ours, Not;
    ours_driven_back_along_its_way_goes_on: Ours, Back;
    ours_driven_ahead_along_its_way_goes_on: Ours, Ahead;
    #[ignore = "fails today: it goes straight on to its next waypoint, across the floor"]
    ours_driven_to_the_other_aisle_goes_on_from_there: Ours, ToTheOtherAisle;
    #[ignore = "fails today: it goes straight on to its next waypoint, across the floor"]
    ours_driven_off_every_way_waits_to_be_brought_back: Ours, OffTheWays;
    #[ignore = "fails today: it goes straight on to its next waypoint, across the floor"]
    ours_driven_elsewhere_across_a_restart_goes_on_from_there: Ours, AcrossARestart;
}

scenes! {
    ours_with_limits_given_back_where_it_stood_goes_on: OursWithLimits, Not;
    #[ignore = "fails today: driven off its path it fails that, and the fleet gives the work up"]
    ours_with_limits_driven_back_along_its_way_goes_on: OursWithLimits, Back;
    ours_with_limits_driven_ahead_along_its_way_goes_on: OursWithLimits, Ahead;
    #[ignore = "fails today: driven off its path it fails that, and the fleet gives the work up"]
    ours_with_limits_driven_to_the_other_aisle_goes_on_from_there: OursWithLimits, ToTheOtherAisle;
    #[ignore = "fails today: driven off its path it fails that, and the fleet gives the work up"]
    ours_with_limits_driven_off_every_way_waits_to_be_brought_back: OursWithLimits, OffTheWays;
    #[ignore = "fails today: driven off its path it fails that, and the fleet gives the work up"]
    ours_with_limits_driven_elsewhere_across_a_restart_goes_on: OursWithLimits, AcrossARestart;
}

scenes! {
    one_that_keeps_its_order_goes_on_where_it_stood: KeepsItsOrder, Not;
    one_that_keeps_its_order_driven_back_along_its_way_goes_on: KeepsItsOrder, Back;
    #[ignore = "fails today: it goes on with the order it kept, from where it left that"]
    one_that_keeps_its_order_driven_ahead_along_its_way_goes_on: KeepsItsOrder, Ahead;
    #[ignore = "fails today: it goes on with the order it kept, from where it left that"]
    one_that_keeps_its_order_goes_on_from_the_other_aisle: KeepsItsOrder, ToTheOtherAisle;
    #[ignore = "fails today: it goes on with the order it kept, from where it left that"]
    one_that_keeps_its_order_waits_off_every_way: KeepsItsOrder, OffTheWays;
    #[ignore = "fails today: it goes on with the order it kept, from where it left that"]
    one_that_keeps_its_order_goes_on_across_a_restart: KeepsItsOrder, AcrossARestart;
}

scenes! {
    #[ignore = "fails today: the fleet gives up the work whose order the robot cleared"]
    one_that_clears_its_order_goes_on_where_it_stood: ClearsItsOrder, Not;
    #[ignore = "fails today: the fleet gives up the work whose order the robot cleared"]
    one_that_clears_its_order_driven_back_along_its_way_goes_on: ClearsItsOrder, Back;
    #[ignore = "fails today: the fleet gives up the work whose order the robot cleared"]
    one_that_clears_its_order_driven_ahead_along_its_way_goes_on: ClearsItsOrder, Ahead;
    #[ignore = "fails today: the fleet gives up the work whose order the robot cleared"]
    one_that_clears_its_order_goes_on_from_the_other_aisle: ClearsItsOrder, ToTheOtherAisle;
    #[ignore = "fails today: the fleet gives up the work whose order the robot cleared"]
    one_that_clears_its_order_waits_off_every_way: ClearsItsOrder, OffTheWays;
    #[ignore = "fails today: the fleet gives up the work whose order the robot cleared"]
    one_that_clears_its_order_goes_on_across_a_restart: ClearsItsOrder, AcrossARestart;
}
