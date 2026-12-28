//! What the bench knows of a robot whatever protocol it speaks, and the wire
//! between it and the fleet.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use probe_fleet_interface::FleetInterfacePort;
use uuid::Uuid;

use crate::bundle_shelf::BundleShelf;
use crate::clock;
use crate::runtime::RobotDeclaration;

/// How often the bench moves its robots.
pub(super) const STEP: Duration = Duration::from_millis(40);

/// The last any fleet got of a robot, whatever its run made of it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Word {
    pub(super) at: Instant,
    /// Where its last state said it was, m; `None` where that said no place.
    pub(super) place: Option<(f64, f64)>,
}

/// A robot on the bench. It outlives the fleet runs: it drives on while no fleet
/// is there to hear it.
pub(super) trait BenchRobot: Send + Sync {
    fn id(&self) -> Uuid;

    /// The robot as the roster declares it.
    fn declaration(&self) -> RobotDeclaration;

    /// Lets [`STEP`] pass for the robot, its messages and its side of the
    /// fleet's adapter.
    fn step(&self);

    /// Connects the robot to a fleet run and gives the fleet its port. `layouts`
    /// holds the layouts of that run.
    fn open(&self, layouts: Arc<BundleShelf>) -> Box<dyn FleetInterfacePort>;

    /// The fleet run is gone, and its broker with it: what was on its way in
    /// either direction is lost, and the port of that run reaches nothing more.
    fn close(&self);

    /// Drives into a dead spot: nothing more gets to or from it, and what is on its way is
    /// lost.
    fn lose_reach(&self);

    /// Whether it is in a dead spot.
    fn is_out_of_reach(&self) -> bool;

    /// The last that got from it to a fleet, whichever run that was; `None` before the first.
    fn last_word(&self) -> Option<Word>;

    /// Is in reach again, and connects anew.
    fn regain_reach(&self);

    /// A person takes it over with its key, or gives it back to automatic.
    fn is_driven_by_hand(&self, by_hand: bool);

    /// The person who has it drives it straight to `place`, m.
    fn is_driven_to(&self, place: (f64, f64));

    /// Where the robot really is (m), whatever was heard of it.
    fn standing(&self) -> (f64, f64);

    /// People put a payload on it. Nothing on one that has no word for what it carries.
    fn is_loaded_by_people(&self) {}

    /// Whether the robot says that it carries nothing. Not of one that has no word for it.
    fn reads_empty(&self) -> bool {
        false
    }

    /// Its charge, 0 to 1: a robot at a charger moves on by it alone.
    fn charge(&self) -> f64;
}

/// A robot goes off on its own, whatever it says of its orders.
#[derive(Debug, Clone, Copy)]
pub(super) struct Strays {
    /// How fast, m/s along either axis.
    pub(super) by: (f64, f64),
    /// It stands for a pause.
    pub(super) heeds: bool,
}

impl Strays {
    /// How far it goes in a step, `paused` or not.
    pub(super) fn step(&self, paused: bool) -> (f64, f64) {
        let s = if paused && self.heeds {
            0.0
        } else {
            STEP.as_secs_f64()
        };
        (self.by.0 * s, self.by.1 * s)
    }
}

/// How fast a person drives a robot by hand, m/s.
pub(super) const BY_HAND: f64 = 1.0;

/// Where a robot at `from` is a step later, with a person driving it straight to `to`.
pub(super) fn step_by_hand(from: (f64, f64), to: (f64, f64)) -> (f64, f64) {
    let far = (to.0 - from.0).hypot(to.1 - from.1);
    let step = BY_HAND * STEP.as_secs_f64();
    if far <= step {
        return to;
    }
    let part = step / far;
    (
        (to.0 - from.0).mul_add(part, from.0),
        (to.1 - from.1).mul_add(part, from.1),
    )
}

/// How far `at` is from the straight legs that join `way`, m; infinite for none.
pub(super) fn off_way(at: (f64, f64), way: &[(f64, f64)]) -> f64 {
    let ends = way.iter().map(|from| (*from, *from));
    let legs = way.windows(2).map(|leg| (leg[0], leg[1]));
    let off = |(from, to): ((f64, f64), (f64, f64))| {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let length = dx.mul_add(dx, dy * dy);
        let along = if length > 0.0 {
            ((at.0 - from.0).mul_add(dx, (at.1 - from.1) * dy) / length).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (at.0 - from.0 - along * dx).hypot(at.1 - from.1 - along * dy)
    };
    ends.chain(legs).map(off).fold(f64::INFINITY, f64::min)
}

/// The two lines between one robot and a fleet run. A message arrives `lag` after
/// it was sent, in the order sent; with nobody connected it is lost.
pub(super) struct Wire<M> {
    lag: Duration,
    up: VecDeque<(Instant, M)>,
    down: VecDeque<(Instant, M)>,
    /// The number of the fleet run's seat, while one is connected.
    seat: Option<u64>,
    seats: u64,
}

impl<M> Wire<M> {
    pub(super) fn new(lag: Duration) -> Self {
        Self {
            lag,
            up: VecDeque::new(),
            down: VecDeque::new(),
            seat: None,
            seats: 0,
        }
    }

    /// Connects a fleet run and returns the number of its seat.
    pub(super) fn open(&mut self) -> u64 {
        self.close();
        self.seats += 1;
        self.seat = Some(self.seats);
        self.seats
    }

    pub(super) fn close(&mut self) {
        self.seat = None;
        self.up.clear();
        self.down.clear();
    }

    /// Whether `seat` is the one connected: the actors of a run let go may ask
    /// their port once more.
    pub(super) fn serves(&self, seat: u64) -> bool {
        self.seat == Some(seat)
    }

    /// From the robot to the fleet.
    pub(super) fn send_up(&mut self, message: M) {
        if self.seat.is_some() {
            self.up.push_back((clock::now() + self.lag, message));
        }
    }

    /// From the fleet to the robot.
    pub(super) fn send_down(&mut self, message: M) {
        if self.seat.is_some() {
            self.down.push_back((clock::now() + self.lag, message));
        }
    }

    /// What has got to the fleet by now, each once.
    pub(super) fn take_up(&mut self) -> Vec<M> {
        take_due(&mut self.up)
    }

    /// What has got to the robot by now, each once.
    pub(super) fn take_down(&mut self) -> Vec<M> {
        take_due(&mut self.down)
    }

    /// All that is on its way to the fleet, arrived or not, in the order sent.
    pub(super) fn take_all_up(&mut self) -> Vec<M> {
        self.up.drain(..).map(|(_, message)| message).collect()
    }

    /// All that is on its way to the robot, arrived or not, in the order sent.
    pub(super) fn take_all_down(&mut self) -> Vec<M> {
        self.down.drain(..).map(|(_, message)| message).collect()
    }
}

fn take_due<M>(line: &mut VecDeque<(Instant, M)>) -> Vec<M> {
    let now = clock::now();
    let due = line.iter().take_while(|(at, _)| *at <= now).count();
    line.drain(..due).map(|(_, message)| message).collect()
}
