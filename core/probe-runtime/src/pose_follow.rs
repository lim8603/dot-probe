//! Keeps the robot's pose where its localization finds it.
//!
//! The wheels move the pose between two estimates. An estimate is worth as much as
//! the wheels' pose it was made from: set against that one, it says how far the
//! wheels were off, and the robot has driven on meanwhile. So each estimate comes
//! back with the pose it was made from, and what the robot drove since is added.
//!
//! A little off is drift, taken as it comes. Farther off, the robot was carried or the
//! localization is wrong, and which of the two one estimate cannot say: the robot
//! stands, its pose lost, until the estimates have agreed on the other place for a
//! while. See ADR-011.

use probe_robot::types::Pose;

/// How far off the wheels' pose an estimate is still their drift. A wheel that slips
/// all through a cycle of the slowest localization stays below it, and it is no more
/// than a robot may stand off a node.
const DRIFT_M: f64 = 0.2;
const DRIFT_RAD: f64 = 0.09;
/// A difference below this is left: it is the estimate's own rounding.
const NONE_M: f64 = 0.001;
const NONE_RAD: f64 = 0.000_5;
/// How long the estimates agree on another place before it is the robot's.
const AGREED_MS: u64 = 1_000;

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

/// What to do with the robot's pose.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Follow {
    Leave,
    /// The wheels drifted: the robot goes on from here.
    Correct(Pose),
    /// The robot is elsewhere than it was driven.
    Relocate(Pose),
}

#[derive(Debug, Default)]
pub(crate) struct PoseFollow {
    frame: u64,
    hint: Option<(u64, Pose)>,
    /// A place was given from outside and no estimate has confirmed one since.
    hinted: bool,
    /// The first of the estimates that agree on another place, and for how long.
    elsewhere: Option<(Found, u64)>,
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
    }

    /// Whether the robot does not know its place, whatever the quality of the last
    /// estimate.
    pub fn unplaced(&self) -> bool {
        self.hinted || self.elsewhere.is_some()
    }

    /// Follows the estimate `found`, `None` while the localization has none to go by,
    /// for a tick of `delta_ms`. The `first` one of all is taken at once: the robot
    /// knew of no place before it. Another place is taken only where the robot
    /// `stands`.
    pub fn follow(
        &mut self,
        found: Option<Found>,
        now: Pose,
        (first, stands): (bool, bool),
        delta_ms: u64,
    ) -> Follow {
        let Some(found) = found else {
            self.elsewhere = None;
            return Follow::Leave;
        };
        let at = found.at(now);
        if within(at, now, (DRIFT_M, DRIFT_RAD)) {
            self.elsewhere = None;
            if std::mem::take(&mut self.hinted) {
                self.set();
                return Follow::Relocate(at);
            }
            if within(at, now, (NONE_M, NONE_RAD)) {
                return Follow::Leave;
            }
            self.set();
            return Follow::Correct(at);
        }
        if first && !self.hinted {
            self.set();
            return Follow::Relocate(at);
        }
        let (since, agreed_ms) = match self.elsewhere {
            Some((since, ms)) if within(since.at(now), at, (DRIFT_M, DRIFT_RAD)) => {
                (since, ms.saturating_add(delta_ms))
            }
            _ => (found, 0),
        };
        if stands && agreed_ms >= AGREED_MS {
            self.elsewhere = None;
            self.hinted = false;
            self.set();
            return Follow::Relocate(at);
        }
        self.elsewhere = Some((since, agreed_ms));
        Follow::Leave
    }

    fn set(&mut self) {
        self.frame = self.frame.wrapping_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_PI_2;

    fn found(pose: Pose, from: Pose) -> Found {
        Found { pose, from }
    }

    const HERE: Pose = Pose::new(10.0, 5.0, 0.0);
    const STANDS: (bool, bool) = (false, true);
    const DRIVES: (bool, bool) = (false, false);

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
            follow.follow(Some(found(HERE, HERE)), HERE, DRIVES, 20),
            Follow::Leave
        );
        assert!(follow.is_current(0));
        let measured = Pose::new(10.05, 5.1, 0.02);
        let Follow::Correct(at) = follow.follow(Some(found(measured, HERE)), HERE, DRIVES, 20)
        else {
            panic!("not taken");
        };
        assert!(at.distance_to(&measured) < 1e-9);
        assert!(!follow.is_current(0), "one made before says nothing now");
        assert!(!follow.unplaced());
    }

    #[test]
    fn another_place_is_taken_once_agreed_on_and_standing() {
        let mut follow = PoseFollow::default();
        let there = Pose::new(50.0, 5.0, 1.0);
        for _ in 0..200 {
            let step = follow.follow(Some(found(there, HERE)), HERE, DRIVES, 20);
            assert_eq!(step, Follow::Leave, "it still drives");
            assert!(follow.unplaced());
        }
        assert!(matches!(
            follow.follow(Some(found(there, HERE)), HERE, STANDS, 20),
            Follow::Relocate(at) if at.distance_to(&there) < 1e-9
        ));
        assert!(!follow.unplaced());
    }

    #[test]
    fn a_wild_estimate_among_good_ones_moves_nothing() {
        let mut follow = PoseFollow::default();
        for i in 0..200 {
            let at = if i % 10 == 0 {
                Pose::new(f64::from(i), -20.0, 0.0)
            } else {
                HERE
            };
            assert_eq!(
                follow.follow(Some(found(at, HERE)), HERE, STANDS, 20),
                Follow::Leave
            );
        }
        // Places that do not agree with each other never add up to one.
        for i in 0..200 {
            let at = Pose::new(20.0 + f64::from(i % 2) * 10.0, 5.0, 0.0);
            assert_eq!(
                follow.follow(Some(found(at, HERE)), HERE, STANDS, 20),
                Follow::Leave
            );
        }
        // Nor does one with nothing heard in between.
        for _ in 0..200 {
            let at = Pose::new(20.0, 5.0, 0.0);
            for _ in 0..40 {
                assert_eq!(
                    follow.follow(Some(found(at, HERE)), HERE, STANDS, 20),
                    Follow::Leave
                );
            }
            follow.follow(None, HERE, STANDS, 20);
        }
    }

    #[test]
    fn a_place_given_from_outside_is_the_robots_once_an_estimate_says_so() {
        let near = Pose::new(10.1, 5.0, 0.0);
        let mut follow = PoseFollow::default();
        follow.take_hint(HERE);
        assert_eq!(follow.wheels(HERE).hint, Some((1, HERE)));
        for _ in 0..500 {
            assert_eq!(follow.follow(None, HERE, STANDS, 20), Follow::Leave);
            assert!(follow.unplaced(), "given, not found");
        }
        assert!(matches!(
            follow.follow(Some(found(near, HERE)), HERE, STANDS, 20),
            Follow::Relocate(_)
        ));
        assert!(!follow.unplaced());

        // Found far from the place given, it is there once the estimates agree.
        follow.take_hint(Pose::ORIGIN);
        let mut ticks = 0;
        while follow.follow(Some(found(near, Pose::ORIGIN)), Pose::ORIGIN, STANDS, 20)
            == Follow::Leave
        {
            ticks += 1;
            assert!(ticks < 60);
        }
        assert_eq!(ticks, 50);
        assert!(!follow.unplaced());
    }

    #[test]
    fn the_first_place_of_all_is_taken_at_once() {
        let mut follow = PoseFollow::default();
        let there = Pose::new(50.0, 5.0, 1.0);
        assert!(matches!(
            follow.follow(Some(found(there, HERE)), HERE, (true, true), 20),
            Follow::Relocate(_)
        ));
    }
}
