//! Keeps the robot's pose where its localization finds it.
//!
//! The wheels move the pose between two estimates. An estimate is worth as much as
//! the wheels' pose it was made from: set against that one, it says how far the
//! wheels were off, and the robot has driven on meanwhile. So each estimate comes
//! back with the pose it was made from, and what the robot drove since is added.
//!
//! A little off is drift, taken as it comes. Farther off, the robot was carried or the
//! localization is wrong, and which of the two one estimate cannot say. A robot that is
//! carried slowly is never far off: its localization follows it all the way. But its
//! wheels stand, and wheels that stand do not drift, so what is corrected while they do
//! adds up from where it came to stand. Either way the robot stands, its pose lost,
//! until enough estimates have put it at one place for a while. See ADR-011.

use probe_robot::types::Pose;

/// How far off the wheels' pose an estimate is still their drift. A wheel that slips
/// all through a cycle of the slowest localization stays below it, and it is no more
/// than a robot may stand off a node.
const DRIFT_M: f64 = 0.2;
const DRIFT_RAD: f64 = 0.09;
/// A difference below this is left: it is the estimate's own rounding.
const NONE_M: f64 = 0.001;
const NONE_RAD: f64 = 0.000_5;
/// How far apart the estimates of one place may be: more than their noise.
const ONE_PLACE_M: f64 = 0.1;
const ONE_PLACE_RAD: f64 = 0.05;
/// How long the estimates agree on another place before it is the robot's, and how many
/// of them: one that is not renewed is one word, however long it stands.
const AGREED_MS: u64 = 2_000;
const AGREED_ESTIMATES: u32 = 5;
/// How far apart the means of the two halves of [`AGREED_MS`] may be. A robot dragged or
/// turned slowly keeps its estimates as near each other as their noise does, but not
/// their means, once those lie half of that time apart ([`Offsets::apart_ms`]).
const STILL_M: f64 = 0.02;
const STILL_RAD: f64 = 0.01;
/// How far apart in time the means are before they are compared: half of [`AGREED_MS`],
/// as those of estimates that come evenly are.
const APART_MS: f64 = 1_000.0;

/// The wheels' pose as the localization is given it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Wheels {
    pub pose: Pose,
    /// Raised each time the pose was set rather than driven: an estimate made from an
    /// earlier one says nothing about this one.
    pub frame: u64,
    /// The place last given from outside and the frame it began.
    pub hint: Option<(u64, Pose)>,
}

/// An estimate and the wheels' pose it was made from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Found {
    pub pose: Pose,
    pub from: Pose,
}

impl Found {
    /// Where the robot is by this estimate, its wheels having it at `now`.
    fn at(&self, now: Pose) -> Pose {
        let turned = self.pose.theta - self.from.theta;
        let (sin, cos) = turned.sin_cos();
        let (dx, dy) = (now.x - self.from.x, now.y - self.from.y);
        Pose::new(
            self.pose.x + dx * cos - dy * sin,
            self.pose.y + dx * sin + dy * cos,
            now.theta + turned,
        )
        .normalized()
    }
}

/// What the localization says this tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Heard {
    /// It does not know where the robot is.
    Lost,
    /// Nothing since the last tick.
    Nothing,
    Found(Found),
}

/// What to do with the robot's pose.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Follow {
    Leave,
    /// The wheels drifted: the robot goes on from here.
    Correct(Pose),
    /// The robot is being carried and is here by now.
    Carry(Pose),
    /// The robot is elsewhere than it was driven.
    Relocate(Pose),
}

/// The robot is not where its wheels brought it, and the place it is at is still to
/// hold.
#[derive(Debug, Clone, Copy)]
struct Settling {
    place: Pose,
    /// Since the first estimate of `place`.
    ms: u64,
    estimates: u32,
    /// The estimates of the first half of [`AGREED_MS`], and those since.
    halves: [Offsets; 2],
    /// The robot's pose went along with it, so it no longer says that it was carried.
    carried: bool,
}

/// How far estimates lie from the place they are held against, added up.
#[derive(Debug, Clone, Copy, Default)]
struct Offsets {
    x: f64,
    y: f64,
    theta: f64,
    /// When each came, ms since the first.
    ms: f64,
    count: f64,
}

impl Offsets {
    fn add(&mut self, place: Pose, at: Pose, ms: u64) {
        self.x += at.x - place.x;
        self.y += at.y - place.y;
        self.theta += probe_robot::delta_theta(place.theta, at.theta);
        // Exact: a robot does not wait for its place for 285,000 years.
        #[allow(clippy::cast_precision_loss)]
        let ms = ms as f64;
        self.ms += ms;
        self.count += 1.0;
    }

    /// How long after the mean time of `earlier` the mean time of these is, ms. Bunched
    /// about the middle of the time, the two lie close however long that is, and a robot
    /// on the move is hardly farther on from one to the other than its noise.
    fn apart_ms(&self, earlier: &Self) -> f64 {
        self.ms / self.count - earlier.ms / earlier.count
    }

    /// Whether the mean of these is where the mean of `other` is. Without an estimate on
    /// either side there is nothing to compare, and it is not.
    fn agrees_with(&self, other: &Self) -> bool {
        let apart = |sum: fn(&Self) -> f64| sum(self) / self.count - sum(other) / other.count;
        apart(|o| o.x).hypot(apart(|o| o.y)) <= STILL_M && apart(|o| o.theta).abs() <= STILL_RAD
    }
}

#[derive(Debug, Default)]
pub(crate) struct PoseFollow {
    frame: u64,
    hint: Option<(u64, Pose)>,
    /// A place was given from outside and no estimate has confirmed one since.
    hinted: bool,
    /// Where the robot came to stand; `None` while its wheels turn.
    stood: Option<Pose>,
    settling: Option<Settling>,
}

/// How far `b` is from `a`: metres and radians.
fn off(a: Pose, b: Pose) -> (f64, f64) {
    let turned = probe_robot::delta_theta(a.theta, b.theta);
    (a.distance_to(&b), turned.abs())
}

fn within(a: Pose, b: Pose, (metres, radians): (f64, f64)) -> bool {
    let (far, turned) = off(a, b);
    far <= metres && turned <= radians
}

impl PoseFollow {
    /// What the localization is given for its next cycle, the wheels at `pose`.
    pub fn wheels(&self, pose: Pose) -> Wheels {
        Wheels {
            pose,
            frame: self.frame,
            hint: self.hint,
        }
    }

    /// Whether an estimate made from the wheels' pose of `frame` is of the pose the
    /// robot has now.
    pub fn is_current(&self, frame: u64) -> bool {
        frame == self.frame
    }

    /// Takes `pose` as where a person says the robot is, for the localization to look
    /// around. It is not the robot's place until an estimate says so.
    pub fn take_hint(&mut self, pose: Pose) {
        self.set();
        self.hint = Some((self.frame, pose));
        self.hinted = true;
        self.stood = Some(pose);
        self.settling = None;
    }

    /// Whether the robot does not know its place, whatever the quality of the last
    /// estimate.
    pub fn unplaced(&self) -> bool {
        self.hinted || self.settling.is_some()
    }

    /// Follows what the localization says for a tick of `delta_ms`. The `first` place of
    /// all is taken at once: the robot knew of none before it. Another place is taken
    /// only where the robot `stands`.
    pub fn follow(
        &mut self,
        heard: Heard,
        now: Pose,
        (first, stands): (bool, bool),
        delta_ms: u64,
    ) -> Follow {
        self.stood = stands.then(|| self.stood.unwrap_or(now));
        if let Some(settling) = &mut self.settling {
            settling.ms = settling.ms.saturating_add(delta_ms);
        }
        let found = match heard {
            Heard::Found(found) => found,
            Heard::Nothing => return Follow::Leave,
            Heard::Lost => {
                // A robot carried so far still has to come to rest somewhere.
                self.settling = self.settling.filter(|s| s.carried);
                if let Some(settling) = &mut self.settling {
                    settling.estimates = 0;
                }
                return Follow::Leave;
            }
        };
        let at = found.at(now);
        if !within(at, now, (DRIFT_M, DRIFT_RAD)) {
            if (first && !self.hinted) || self.is_settled(at, stands) {
                return self.place(at, stands);
            }
            return Follow::Leave;
        }
        if self.hinted {
            return self.place(at, stands);
        }
        self.settling = self.settling.filter(|s| s.carried);
        let lifted = self
            .stood
            .is_some_and(|stood| !within(stood, at, (DRIFT_M, DRIFT_RAD)));
        if lifted || self.settling.is_some() {
            if self.is_settled(at, stands) {
                return self.place(at, stands);
            }
            if let Some(settling) = &mut self.settling {
                settling.carried = true;
            }
            self.set();
            return Follow::Carry(at);
        }
        if within(at, now, (NONE_M, NONE_RAD)) {
            return Follow::Leave;
        }
        self.set();
        Follow::Correct(at)
    }

    /// Counts one more estimate of `at`, and returns whether the robot has come to rest
    /// there. An estimate of another place starts over from it, and so does a robot whose
    /// wheels turn, or one that still moves by the time enough of them are in.
    fn is_settled(&mut self, at: Pose, stands: bool) -> bool {
        if let Some(settling) = &mut self.settling
            && stands
            && settling.estimates > 0
            && within(settling.place, at, (ONE_PLACE_M, ONE_PLACE_RAD))
        {
            settling.estimates = settling.estimates.saturating_add(1);
            let half = usize::from(settling.ms >= AGREED_MS / 2);
            settling.halves[half].add(settling.place, at, settling.ms);
            if settling.ms < AGREED_MS || settling.estimates < AGREED_ESTIMATES {
                return false;
            }
            let [before, since] = &settling.halves;
            // Those still to come lie later, and bring the means apart.
            if since.apart_ms(before) < APART_MS {
                return false;
            }
            if before.agrees_with(since) {
                return true;
            }
        }
        let mut halves = [Offsets::default(); 2];
        halves[0].add(at, at, 0);
        self.settling = Some(Settling {
            place: at,
            ms: 0,
            estimates: 1,
            halves,
            carried: self.settling.is_some_and(|s| s.carried),
        });
        false
    }

    /// Has the robot at `at` from now on.
    fn place(&mut self, at: Pose, stands: bool) -> Follow {
        self.set();
        self.hinted = false;
        self.settling = None;
        self.stood = stands.then_some(at);
        Follow::Relocate(at)
    }

    fn set(&mut self) {
        self.frame = self.frame.wrapping_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_PI_2;

    fn found(pose: Pose, from: Pose) -> Heard {
        Heard::Found(Found { pose, from })
    }

    const HERE: Pose = Pose::new(10.0, 5.0, 0.0);
    const STANDS: (bool, bool) = (false, true);
    const DRIVES: (bool, bool) = (false, false);

    /// Follows estimates of `truth`, one each 50 ms, for `ms`, the robot's wheels having
    /// it at `pose` and standing. Returns every answer but [`Follow::Leave`].
    fn standing_for(
        follow: &mut PoseFollow,
        pose: &mut Pose,
        ms: u64,
        mut truth: impl FnMut(u64) -> Pose,
    ) -> Vec<Follow> {
        let mut answers = Vec::new();
        for tick in 1..=ms / 10 {
            let heard = if tick % 5 == 0 {
                found(truth(tick * 10), *pose)
            } else {
                Heard::Nothing
            };
            let answer = follow.follow(heard, *pose, STANDS, 10);
            match answer {
                Follow::Leave => continue,
                Follow::Correct(at) | Follow::Carry(at) | Follow::Relocate(at) => *pose = at,
            }
            answers.push(answer);
        }
        answers
    }

    /// The robot drove 1 m on while the estimate was made, and turned with the frame.
    #[test]
    fn what_the_robot_drove_since_its_estimate_is_added_to_it() {
        let made = Found {
            pose: Pose::new(3.0, 4.0, FRAC_PI_2),
            from: Pose::new(10.0, 5.0, 0.0),
        };
        let at = made.at(Pose::new(11.0, 5.0, 0.1));
        assert!((at.x - 3.0).abs() < 1e-9 && (at.y - 5.0).abs() < 1e-9);
        assert!((at.theta - FRAC_PI_2 - 0.1).abs() < 1e-9);
    }

    #[test]
    fn drift_is_taken_as_it_comes_and_nothing_is_no_change() {
        let mut follow = PoseFollow::default();
        assert_eq!(
            follow.follow(found(HERE, HERE), HERE, DRIVES, 20),
            Follow::Leave
        );
        assert!(follow.is_current(0));
        let measured = Pose::new(10.05, 5.1, 0.02);
        let Follow::Correct(at) = follow.follow(found(measured, HERE), HERE, DRIVES, 20) else {
            panic!("not taken");
        };
        assert!(at.distance_to(&measured) < 1e-9);
        assert!(!follow.is_current(0), "one made before says nothing now");
        assert!(!follow.unplaced());

        // Under way the wheels may drift any distance, a little at a time.
        let mut pose = HERE;
        for _ in 0..200 {
            let on = Pose::new(pose.x, pose.y + 0.05, 0.0);
            assert_eq!(
                follow.follow(found(on, pose), pose, DRIVES, 20),
                Follow::Correct(on)
            );
            pose = on;
        }
    }

    #[test]
    fn another_place_is_taken_once_agreed_on_and_standing() {
        let mut follow = PoseFollow::default();
        let there = Pose::new(50.0, 5.0, 1.0);
        for _ in 0..200 {
            let step = follow.follow(found(there, HERE), HERE, DRIVES, 20);
            assert_eq!(step, Follow::Leave, "it still drives");
            assert!(follow.unplaced());
        }
        let mut pose = HERE;
        assert_eq!(
            standing_for(&mut follow, &mut pose, 1_950, |_| there),
            [],
            "agreed on for less than two seconds"
        );
        let answers = standing_for(&mut follow, &mut pose, 100, |_| there);
        assert!(matches!(answers[..], [Follow::Relocate(at)] if at.distance_to(&there) < 1e-9));
        assert!(!follow.unplaced());
    }

    #[test]
    fn a_wild_estimate_among_good_ones_moves_nothing() {
        let mut follow = PoseFollow::default();
        let mut pose = HERE;
        let wild = |ms: u64| match ms / 50 % 10 {
            0 => Pose::new(20.0, -20.0, 0.0),
            _ => HERE,
        };
        assert_eq!(standing_for(&mut follow, &mut pose, 20_000, wild), []);
        // Places that do not agree with each other never add up to one.
        let two = |ms: u64| match ms / 50 % 2 {
            0 => Pose::new(20.0, 5.0, 0.0),
            _ => Pose::new(30.0, 5.0, 0.0),
        };
        assert_eq!(standing_for(&mut follow, &mut pose, 20_000, two), []);
        // Nor does one with the robot lost in between.
        for _ in 0..20 {
            let there = |_| Pose::new(20.0, 5.0, 0.0);
            assert_eq!(standing_for(&mut follow, &mut pose, 1_900, there), []);
            follow.follow(Heard::Lost, pose, STANDS, 10);
        }
    }

    /// Neither time without estimates nor estimates without time agree on a place.
    #[test]
    fn a_few_estimates_are_no_agreement_however_long_they_stand() {
        let there = Pose::new(50.0, 5.0, 1.0);
        let mut follow = PoseFollow::default();
        for nth in 1..=AGREED_ESTIMATES {
            let answer = follow.follow(found(there, HERE), HERE, STANDS, 10);
            let last = nth == AGREED_ESTIMATES;
            assert_eq!(answer != Follow::Leave, last, "estimate {nth}");
            for _ in 0..500 {
                assert_eq!(
                    follow.follow(Heard::Nothing, there, STANDS, 10),
                    Follow::Leave
                );
            }
        }
        let mut follow = PoseFollow::default();
        for _ in 0..100 {
            assert_eq!(
                follow.follow(found(there, HERE), HERE, STANDS, 5),
                Follow::Leave,
                "half a second of them"
            );
        }
    }

    /// Carried at `speed`, never far off between two estimates, the robot's pose goes
    /// along and is lost until the robot has been put down.
    #[test]
    fn a_standing_robot_carried_slowly_is_elsewhere_once_it_is_put_down() {
        for speed in [0.15, 0.5, 1.0, 2.0] {
            let mut follow = PoseFollow::default();
            let mut pose = HERE;
            // Exact: a few thousand milliseconds.
            #[allow(clippy::cast_precision_loss)]
            let off = |ms: u64| Pose::new(10.0, 5.0 + speed * ms as f64 / 1_000.0, 0.0);
            let answers = standing_for(&mut follow, &mut pose, 6_000, off);
            let [drift @ .., Follow::Carry(_)] = &answers[..] else {
                panic!("{speed} m/s: {:?}", answers.last());
            };
            assert!(!drift.iter().any(|a| matches!(a, Follow::Relocate(_))));
            assert!(follow.unplaced(), "{speed} m/s");
            assert!(pose.distance_to(&off(6_000)) < 0.01, "its pose goes along");

            // The slowest has been within one place's reach of it for a while.
            let down = off(6_000);
            assert!(
                !standing_for(&mut follow, &mut pose, 300, |_| down)
                    .iter()
                    .any(|a| matches!(a, Follow::Relocate(_)))
            );
            let answers = standing_for(&mut follow, &mut pose, 2_100, |_| down);
            assert!(matches!(answers.last(), Some(Follow::Relocate(_))));
            assert!(!follow.unplaced() && pose.distance_to(&down) < 1e-9);
            assert_eq!(standing_for(&mut follow, &mut pose, 5_000, |_| down), []);
        }
    }

    /// Dragged or turned as slowly as people move a robot of its weight, it is never
    /// taken for put down on the way, and is once it is.
    #[test]
    fn a_robot_dragged_slowly_is_not_put_down_on_the_way() {
        for (metres, radians) in [(0.03, 0.0), (0.05, 0.0), (0.08, 0.0), (0.0, 0.03)] {
            let mut follow = PoseFollow::default();
            let mut pose = HERE;
            // Exact: a few thousand milliseconds.
            #[allow(clippy::cast_precision_loss)]
            let off = |ms: u64| {
                let s = ms as f64 / 1_000.0;
                Pose::new(10.0, 5.0 + metres * s, radians * s)
            };
            let answers = standing_for(&mut follow, &mut pose, 20_000, off);
            assert!(
                !answers.iter().any(|a| matches!(a, Follow::Relocate(_))),
                "{metres} m/s, {radians} rad/s"
            );
            assert!(follow.unplaced());
            let down = off(20_000);
            standing_for(&mut follow, &mut pose, 5_000, |_| down);
            assert!(!follow.unplaced() && pose.distance_to(&down) < 1e-9);
        }
    }

    /// Estimates that come bunched about the middle of the time say little of whether the
    /// robot moves: it is not taken for put down on them, and is once they come from far
    /// enough apart in time and agree.
    #[test]
    fn a_robot_dragged_is_not_put_down_on_estimates_bunched_in_time() {
        // Exact: a few thousand milliseconds.
        #[allow(clippy::cast_precision_loss)]
        let dragged = |ms: u64| Pose::new(10.3, 5.0 + 0.045 * ms as f64 / 1_000.0, 0.0);
        let bunched = |ms: u64| ms == 0 || (900..=1_080).contains(&ms) && ms.is_multiple_of(20);
        let mut follow = PoseFollow::default();
        let mut pose = HERE;
        for ms in (0..=6_000).step_by(10) {
            let heard = if bunched(ms % 2_000) {
                found(dragged(ms), pose)
            } else {
                Heard::Nothing
            };
            match follow.follow(heard, pose, STANDS, 10) {
                Follow::Relocate(at) => panic!("put down at {ms} ms, at {at:?}"),
                Follow::Correct(at) | Follow::Carry(at) => pose = at,
                Follow::Leave => {}
            }
        }
        assert!(follow.unplaced());

        let down = dragged(6_000);
        for ms in (6_010..=12_000).step_by(10) {
            let heard = if bunched(ms % 2_000) {
                found(down, pose)
            } else {
                Heard::Nothing
            };
            match follow.follow(heard, pose, STANDS, 10) {
                Follow::Correct(at) | Follow::Carry(at) | Follow::Relocate(at) => pose = at,
                Follow::Leave => {}
            }
        }
        assert!(!follow.unplaced() && pose.distance_to(&down) < 1e-9);
    }

    /// Put back where it stood, or lost on the way, a carried robot is still one.
    #[test]
    fn a_carried_robot_has_to_come_to_rest_wherever_it_is_put() {
        let mut follow = PoseFollow::default();
        let mut pose = HERE;
        let up = |ms: u64| Pose::new(10.0, if ms <= 500 { 5.3 } else { 5.0 }, 0.0);
        standing_for(&mut follow, &mut pose, 500, |ms| {
            Pose::new(10.0, if ms < 250 { 5.15 } else { 5.3 }, 0.0)
        });
        assert!(follow.unplaced());
        follow.follow(Heard::Lost, pose, STANDS, 10);
        assert!(follow.unplaced(), "lost, not put down");
        let answers = standing_for(&mut follow, &mut pose, 3_500, up);
        assert!(matches!(answers.last(), Some(Follow::Relocate(at)) if at.y < 5.01));
        assert!(!follow.unplaced());
    }

    /// A robot that stands for an hour goes on standing under estimates that wander a few
    /// centimetres and a degree or two about its place.
    #[test]
    fn noise_does_not_carry_a_standing_robot() {
        let mut follow = PoseFollow::default();
        let mut pose = HERE;
        let noisy = |ms: u64| {
            // Three rhythms that never fall together again within the hour.
            let wave = |period: u64| {
                if ms / 50 % period < period / 2 {
                    1.0
                } else {
                    -1.0
                }
            };
            Pose::new(
                10.0 + 0.04 * wave(7),
                5.0 + 0.04 * wave(11),
                0.03 * wave(13),
            )
        };
        let answers = standing_for(&mut follow, &mut pose, 3_600_000, noisy);
        assert!(answers.iter().all(|a| matches!(a, Follow::Correct(_))));

        // Nor does it keep one that was carried there from being found.
        for start in 0..200 {
            let mut follow = PoseFollow::default();
            let mut pose = Pose::new(20.0, 5.0, 0.0);
            let answers = standing_for(&mut follow, &mut pose, 10_000, |ms| {
                let n = noisy(ms + start * 50);
                Pose::new(
                    10.0 + (n.x - 10.0) * 0.8,
                    5.0 + (n.y - 5.0) * 0.8,
                    n.theta * 0.8,
                )
            });
            assert!(
                answers.iter().any(|a| matches!(a, Follow::Relocate(_))),
                "from {start}"
            );
        }
    }

    #[test]
    fn a_place_given_from_outside_is_the_robots_once_an_estimate_says_so() {
        let near = Pose::new(10.1, 5.0, 0.0);
        let mut follow = PoseFollow::default();
        follow.take_hint(HERE);
        assert_eq!(follow.wheels(HERE).hint, Some((1, HERE)));
        for heard in [Heard::Lost, Heard::Nothing] {
            for _ in 0..500 {
                assert_eq!(follow.follow(heard, HERE, STANDS, 20), Follow::Leave);
                assert!(follow.unplaced(), "given, not found");
            }
        }
        assert!(matches!(
            follow.follow(found(near, HERE), HERE, STANDS, 20),
            Follow::Relocate(_)
        ));
        assert!(!follow.unplaced());

        // Found far from the place given, it is there once the estimates agree.
        follow.take_hint(Pose::ORIGIN);
        let mut pose = Pose::ORIGIN;
        assert_eq!(standing_for(&mut follow, &mut pose, 2_000, |_| near), []);
        let answers = standing_for(&mut follow, &mut pose, 100, |_| near);
        assert!(matches!(answers[..], [Follow::Relocate(_)]));
        assert!(!follow.unplaced());
    }

    #[test]
    fn the_first_place_of_all_is_taken_at_once() {
        let mut follow = PoseFollow::default();
        let there = Pose::new(50.0, 5.0, 1.0);
        assert!(matches!(
            follow.follow(found(there, HERE), HERE, (true, true), 20),
            Follow::Relocate(_)
        ));
    }
}
