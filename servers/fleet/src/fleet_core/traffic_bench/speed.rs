//! The bench's speed mode: robots that build up and shed speed along their
//! ways and hold to the fleet's flow cap, so a run shows how often they stand
//! and set off again, and when they get there.
//!
//! A first-order robot: it speeds up and slows at [`ACCEL`], brakes so as to
//! stand at the end of its release, drives no faster than its own top and the
//! cap it holds, and hears the fleet within the tick. Paused or cancelled, it
//! brakes at the same rate. Jerk, link speed limits and the radio's delay are
//! left out.

use probe_fleet_interface::SpeedCapHeld;

use super::*;
use crate::drive_shadow::DriveNow;
use crate::fleet_core::speed_cap::CAP_LIFT_AFTER_MS;

/// The acceleration and the deceleration (m/s²) of a rolling robot.
const ACCEL: f64 = 0.5;
/// The distance (m) short of where it is to stand at which a robot is taken to
/// be there.
const ARRIVED_M: f64 = 0.01;
/// The speed (m/s) at or below which a robot stands, as the fleet takes one to.
const STANDS_MPS: f64 = crate::fleet_core::congestion::STANDING_MPS;

/// How a rolling robot drives: its speed, how far past the route node it last
/// reached it is, and the cap it holds for the work under way.
#[derive(Debug)]
pub(super) struct Rolling {
    /// Its own top speed, m/s.
    top: f64,
    speed: f64,
    /// How far (m) it is past `route[at]` of the work under way.
    along: f64,
    cap: Option<SpeedCapHeld>,
    /// The route node it is to stand at, once its work is cancelled.
    stop: Option<usize>,
    /// Whether it has moved on the work under way.
    set_off: bool,
    /// The times it stood on a way under way and set off again.
    pub(super) restarts: u32,
}

impl Rolling {
    pub(super) const fn new(top: f64) -> Self {
        Self {
            top,
            speed: 0.0,
            along: 0.0,
            cap: None,
            stop: None,
            set_off: false,
            restarts: 0,
        }
    }

    /// Forgets the work under way: it stands, holding no cap.
    pub(super) const fn end_leg(&mut self) {
        self.speed = 0.0;
        self.along = 0.0;
        self.cap = None;
        self.stop = None;
        self.set_off = false;
    }

    /// The speed (m/s) its cap holds it to, if it holds one.
    fn cap_mps(&self) -> Option<f64> {
        self.cap
            .and_then(|held| held.speed_mmps)
            .map(|mmps| f64::from(mmps) / 1_000.0)
    }

    /// Takes up a cap numbered past the one it holds.
    pub(super) fn take_cap(&mut self, revision: u32, speed_mmps: Option<u32>) {
        if self.cap.is_none_or(|held| revision > held.revision) {
            self.cap = Some(SpeedCapHeld {
                revision,
                speed_mmps,
            });
        }
    }

    /// How far along a link `length` (m) long it is, as a share of it.
    pub(super) fn share_of(&self, length: f64) -> f64 {
        self.along / length
    }

    /// Adds to `robot`'s report its body, how it drives now and the cap it
    /// holds. A cap below its own top is the top it reports, as one that lifts
    /// of itself.
    pub(super) fn report(&self, robot: &mut RobotInput) {
        let binds = self.cap_mps().filter(|cap| *cap < self.top);
        robot.footprint = Some(BODY);
        robot.drive = DriveNow {
            speed: self.speed,
            decel: Some(ACCEL),
            accel: Some(ACCEL),
            jerk: None,
            top: Some(binds.unwrap_or(self.top)),
            top_passing: binds.is_some(),
        };
        robot.speed_cap = self.cap;
    }

    /// Drives one tick of `drive`, and says whether it moved.
    fn roll(
        &mut self,
        drive: &mut Drive,
        paused: bool,
        places: &HashMap<String, (f64, f64)>,
    ) -> bool {
        #[allow(clippy::cast_precision_loss, reason = "a tick of a few hundred ms")]
        let tick_s = DEFAULT_TICK_DT_MS as f64 / 1_000.0;
        let length = |from: usize| distance(places, &drive.route[from], &drive.route[from + 1]);
        let end = drive.released.min(drive.route.len() - 1);
        // Cancelled, it stands at the first node it can still brake for, chosen once:
        // judged anew as it slows, that node is up to a tick's way too near, and with
        // more of its way let go it would pass one node after another.
        let last = if drive.cancelled {
            *self.stop.get_or_insert_with(|| {
                let braking = self.speed * self.speed / (2.0 * ACCEL);
                let mut node = drive.at;
                let mut way = -self.along;
                while node < end && way < braking - ARRIVED_M {
                    way += length(node);
                    node += 1;
                }
                node
            })
        } else {
            self.stop = None;
            end
        };
        let room = ((drive.at..last).map(length).sum::<f64>() - self.along).max(0.0);
        let cap = self.cap_mps().unwrap_or(f64::INFINITY);
        let target = if paused { 0.0 } else { self.top.min(cap) };
        let change = ACCEL * tick_s;
        let mut speed = target
            .clamp(self.speed - change, self.speed + change)
            .min((2.0 * ACCEL * room).sqrt());
        let mut step = (speed * tick_s).min(room);
        if self.speed <= STANDS_MPS && speed > STANDS_MPS {
            self.restarts += u32::from(self.set_off);
            self.set_off = true;
        }
        if room - step < ARRIVED_M {
            step = room;
            speed = 0.0;
        }
        self.speed = speed;
        self.along += step;
        while drive.at < last && self.along >= length(drive.at) - ARRIVED_M {
            self.along = (self.along - length(drive.at)).max(0.0);
            drive.at += 1;
        }
        drive.moving = self.along > 0.0;
        step > 0.0
    }
}

/// How far (m) apart two scene nodes are.
pub(super) fn distance(places: &HashMap<String, (f64, f64)>, from: &str, to: &str) -> f64 {
    let (a, b) = (places[from], places[to]);
    (b.0 - a.0).hypot(b.1 - a.1)
}

impl Bot {
    /// [`Bot::drive_on`] of a rolling robot: drives one tick, and ends its work
    /// once it stands at the end of its route, or, cancelled, at any node.
    pub(super) fn roll_on(&mut self, places: &HashMap<String, (f64, f64)>) -> bool {
        let paused = self.paused;
        let (Some(rolling), Some(drive)) = (self.rolling.as_mut(), self.drive.as_mut()) else {
            return false;
        };
        let moved = rolling.roll(drive, paused, places);
        self.at.clone_from(&drive.route[drive.at]);
        if rolling.speed > 0.0 || rolling.along > 0.0 {
            return moved;
        }
        if drive.cancelled {
            self.end(false);
        } else if drive.at + 1 == drive.route.len() {
            self.end(true);
        }
        moved
    }
}

/// Two rolling robots nearer each other than a body is long: they touch
/// between nodes too.
pub(super) fn touching(bots: &[&Bot], places: &HashMap<String, (f64, f64)>) -> Option<String> {
    for (i, a) in bots.iter().enumerate() {
        for b in &bots[i + 1..] {
            if a.rolling.is_none() || b.rolling.is_none() {
                continue;
            }
            let (p, q) = (a.position(places), b.position(places));
            let apart = (q.0 - p.0).hypot(q.1 - p.1);
            if apart < BODY.length_m {
                return Some(format!("{} and {} {apart:.2} m apart", a.name, b.name));
            }
        }
    }
    None
}

/// Runs `scene` with the site's speed cap off and then on, the robots taken in
/// one order, and asserts every robot drives every leg both times.
fn off_and_on(scene: impl Fn() -> Scene, reversed: bool) -> (Outcome, Outcome) {
    let run = |mode| {
        let mut scene = scene();
        scene.speed_cap = mode;
        let outcome = scene.run(reversed);
        assert!(
            outcome.clash.is_none() && outcome.stuck.is_empty(),
            "cap {mode:?}, judged {}: {outcome:#?}",
            if reversed {
                "last to first"
            } else {
                "first to last"
            }
        );
        outcome
    };
    (run(SpeedCapMode::Off), run(SpeedCapMode::On))
}

/// A robot catching up with a slower one on a one-way line.
fn following_a_slower_robot() -> Scene {
    let (nodes, links) = one_way_line("N", 14, 0.0, false);
    Scene::new(nodes, &links, Vec::new())
        .rolling()
        .robot(
            "slow",
            &[
                "N2", "N3", "N4", "N5", "N6", "N7", "N8", "N9", "N10", "N11", "N12", "N13",
            ],
        )
        .top("slow", 0.4)
        .robot(
            "fast",
            &[
                "N0", "N1", "N2", "N3", "N4", "N5", "N6", "N7", "N8", "N9", "N10", "N11",
            ],
        )
}

/// Two one-way lines meeting at `X`: a robot on the western one comes to it
/// while a slower one from the south, which was let onto it first, crosses.
fn crossing_a_slower_robot() -> Scene {
    let nodes = vec![
        at("W0", 0.0, 0.0),
        at("W1", 1.0, 0.0),
        at("W2", 2.0, 0.0),
        at("W3", 3.0, 0.0),
        at("X", 4.0, 0.0),
        at("E1", 5.0, 0.0),
        at("S3", 4.0, -1.0),
        at("N1", 4.0, 1.0),
        at("N2", 4.0, 2.0),
    ];
    let links = [
        link("w1", "W0", "W1"),
        link("w2", "W1", "W2"),
        link("w3", "W2", "W3"),
        link("w4", "W3", "X"),
        link("e1", "X", "E1"),
        link("s", "S3", "X"),
        link("n1", "X", "N1"),
        link("n2", "N1", "N2"),
    ];
    Scene::new(nodes, &links, Vec::new())
        .rolling()
        .robot("crossing", &["S3", "X", "N1", "N2"])
        .top("crossing", 0.3)
        .robot("held", &["W0", "W1", "W2", "W3", "X", "E1"])
}

/// Asserts that `held`, which stands and sets off again with the cap off, never
/// does with it on, and that only it is sent caps; that it gets there no more
/// than a cap's lift later, as one still capped when the way is clear drives
/// slow that long; and that `other` drives as it did.
fn assert_capped_never_stands(scene: fn() -> Scene, held: &str, other: &str) {
    let lift_ticks = u32::try_from(CAP_LIFT_AFTER_MS / DEFAULT_TICK_DT_MS).expect("a few ticks");
    for reversed in [false, true] {
        let (off, on) = off_and_on(scene, reversed);
        let runs = format!("off {off:#?}\non {on:#?}");
        assert!(off.cap_words.is_empty(), "{runs}");
        assert_eq!(
            on.cap_words.keys().copied().collect::<Vec<_>>(),
            [held],
            "{runs}"
        );
        assert!(off.restarts[held] > 0, "{runs}");
        assert_eq!(on.restarts[held], 0, "{runs}");
        assert!(
            on.finished[held] <= off.finished[held] + lift_ticks,
            "{runs}"
        );
        assert_eq!(on.finished[other], off.finished[other], "{runs}");
    }
}

/// Behind a slower robot, one that is capped follows it where one that is not
/// drives up, stands and sets off again, over and over.
#[test]
fn a_capped_robot_follows_a_slower_one_without_standing() {
    assert_capped_never_stands(following_a_slower_robot, "fast", "slow");
}

/// Coming to a node a slower robot crosses, a capped robot rolls up to it as
/// it clears where one that is not stands and waits.
#[test]
fn a_capped_robot_rolls_through_a_crossing_it_would_stand_at() {
    assert_capped_never_stands(crossing_a_slower_robot, "held", "crossing");
}

/// A rolling robot of the top speed `top` on a line of nodes `apart` m from each other,
/// let go as far as node `released`.
fn on_a_line(
    top: f64,
    apart: f64,
    released: usize,
) -> (Rolling, Drive, HashMap<String, (f64, f64)>) {
    let route: Vec<String> = (0..40).map(|i| format!("N{i}")).collect();
    let xs = std::iter::successors(Some(0.0), |x| Some(x + apart));
    let places = route.iter().cloned().zip(xs.map(|x| (x, 0.0))).collect();
    let drive = Drive {
        task: Uuid::new_v4(),
        attempt: 1,
        route,
        at: 0,
        moving: false,
        released,
        cancelled: false,
    };
    (Rolling::new(top), drive, places)
}

/// Cancels the work of `robot` and rolls it until it stands, let go one node further
/// after each tick where `let_on`. Returns the node it stands at.
fn stands_at(
    mut robot: Rolling,
    mut drive: Drive,
    places: &HashMap<String, (f64, f64)>,
    let_on: bool,
) -> usize {
    drive.cancelled = true;
    for _ in 0..150 {
        robot.roll(&mut drive, false, places);
        if robot.speed <= 0.0 && robot.along <= 0.0 {
            return drive.at;
        }
        drive.released += usize::from(let_on);
    }
    panic!("it never stands: {robot:?}, last past node {}", drive.at);
}

/// Cancelled anywhere on its way, its release far ahead of it or growing, a robot
/// stands at the first node its brakes let it.
#[test]
fn a_cancelled_robot_stands_at_the_first_node_it_can_brake_for() {
    for (top, apart) in [0.5, 0.85, 1.0, 1.5]
        .into_iter()
        .flat_map(|top| [1.0, 3.5, 4.0, 11.0].map(|apart| (top, apart)))
    {
        for (ticks, let_on) in (30..60).flat_map(|ticks| [(ticks, false), (ticks, true)]) {
            let (mut robot, mut drive, places) = on_a_line(top, apart, 39);
            for _ in 0..ticks {
                robot.roll(&mut drive, false, &places);
            }
            let braking = robot.speed * robot.speed / (2.0 * ACCEL);
            let ways = std::iter::successors(Some(-robot.along), |way| Some(way + apart));
            let first = drive.at + ways.take_while(|way| *way < braking - ARRIVED_M).count();
            assert_eq!(
                stands_at(robot, drive, &places, let_on),
                first,
                "{top} m/s, nodes {apart} m apart, cancelled after {ticks} ticks, let on: {let_on}"
            );
        }
    }
}

/// Cancelled while it slows for the end of its release, a robot stands there, though it
/// is let go further in the ticks after.
#[test]
fn a_robot_cancelled_as_it_slows_for_the_end_of_its_release_stands_there() {
    for top in [0.5, 0.85, 1.0, 1.5] {
        let (mut robot, mut drive, places) = on_a_line(top, 4.0, 3);
        let mut slowing = 0;
        loop {
            let before = robot.speed;
            robot.roll(&mut drive, false, &places);
            if robot.speed <= 0.0 {
                break;
            }
            if robot.speed < before {
                slowing += 1;
                let (mut cancelled, mut its_drive, _) = on_a_line(top, 4.0, 3);
                (cancelled.speed, cancelled.along) = (robot.speed, robot.along);
                its_drive.at = drive.at;
                assert_eq!(
                    stands_at(cancelled, its_drive, &places, true),
                    3,
                    "{top} m/s, cancelled {slowing} ticks into slowing down"
                );
            }
        }
        assert!(slowing > 0, "{top} m/s: never cancelled as it slowed");
    }
}
