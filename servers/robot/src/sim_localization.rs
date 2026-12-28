//! The localization of a simulated robot: it finds the robot where its wheels brought it,
//! until a simulation has it lose its place. See ADR-011 and ADR-101.
//!
//! A robot that lost its place still stands somewhere, and its wheels still move it from
//! there. That place is kept here, apart from the pose the robot goes by, which becomes
//! whatever a person says it is: so a wrong word leaves the robot lost, as it would a
//! real one, and a right one has it found where it stands and not where it was pointed at.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use probe_localization::{
    LocalizationError, LocalizationEstimate, LocalizationInput, LocalizationPort, PoseQuality,
};
use probe_robot::kinematics::delta_theta;
use probe_robot::types::Pose;

use crate::fleet_link::{POSE_TAKEN_M, POSE_TAKEN_RAD};

/// How near the place it was found at the robot's own pose has come once the robot took
/// that place: the two are then the same but for rounding.
const SAME_M: f64 = 0.001;
const SAME_RAD: f64 = 0.001;
/// How far wheels bring a robot between two cycles at most, m. Farther, its pose was set.
const DRIVEN_M: f64 = 0.15;

/// Set to have a simulated robot lose its place, and cleared to have it find itself; the
/// localization clears it once a place it is told finds the robot. Every clone is the same
/// robot's.
#[derive(Debug, Clone, Default)]
pub struct PlaceLost(Arc<AtomicBool>);

impl PlaceLost {
    pub fn set(&self, lost: bool) {
        self.0.store(lost, Ordering::Release);
    }

    pub(crate) fn get(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// Where the robot stands, the wheels' last pose beside it to tell what they drove since.
#[derive(Debug, Clone, Copy)]
struct Stands {
    at: Pose,
    /// `None` since the wheels' pose was set anew.
    wheels: Option<Pose>,
}

impl Stands {
    /// Moves on by what the wheels drove up to `now`, in the robot's own frame: their pose
    /// may be of quite another place.
    fn drive(&mut self, now: Pose) {
        let Some(from) = self.wheels.replace(now) else {
            return;
        };
        if from.distance_to(&now) > DRIVEN_M {
            return;
        }
        let (sin, cos) = (self.at.theta - from.theta).sin_cos();
        let (dx, dy) = (now.x - from.x, now.y - from.y);
        self.at = Pose::new(
            self.at.x + dx * cos - dy * sin,
            self.at.y + dx * sin + dy * cos,
            self.at.theta + delta_theta(from.theta, now.theta),
        )
        .normalized();
    }

    fn is_within(&self, place: Pose, (metres, radians): (f64, f64)) -> bool {
        self.at.distance_to(&place) <= metres
            && delta_theta(self.at.theta, place.theta).abs() <= radians
    }
}

#[derive(Debug, Clone, Copy)]
enum Place {
    /// Where the wheels brought the robot.
    Known,
    Lost(Stands),
    /// Found again, the robot's own pose still elsewhere until it takes the place.
    Found(Stands),
}

/// The localization of a robot simulated down to its localization.
#[derive(Debug)]
pub struct SimLocalization {
    estimate: LocalizationEstimate,
    place: Place,
    lost: PlaceLost,
}

impl SimLocalization {
    /// The localization of a robot that starts at `start` and loses its place by `lost`.
    #[must_use]
    pub fn new(start: Pose, lost: PlaceLost) -> Self {
        Self {
            estimate: LocalizationEstimate {
                pose: start,
                quality: PoseQuality::Lost,
                accuracy: None,
                timestamp_ms: 0,
            },
            place: Place::Known,
            lost,
        }
    }
}

impl LocalizationPort for SimLocalization {
    // The trait's signature pins the return type.
    #[allow(clippy::unnecessary_literal_bound)]
    fn name(&self) -> &str {
        "SimLocalization"
    }

    fn interval_ms(&self) -> u64 {
        50
    }

    fn update(&mut self, input: &LocalizationInput) -> Result<(), LocalizationError> {
        let wheels = input.odometry_pose;
        let lost = self.lost.get();
        self.place = match self.place {
            Place::Known if lost => Place::Lost(Stands {
                at: wheels,
                wheels: Some(wheels),
            }),
            Place::Known => Place::Known,
            Place::Lost(mut stands) | Place::Found(mut stands) => {
                // Taken over, the place is the wheels' own pose from then on.
                if !lost && stands.is_within(wheels, (SAME_M, SAME_RAD)) {
                    Place::Known
                } else {
                    stands.drive(wheels);
                    if lost {
                        Place::Lost(stands)
                    } else {
                        Place::Found(stands)
                    }
                }
            }
        };
        let (pose, quality) = match self.place {
            Place::Known => (wheels, PoseQuality::Tracking),
            Place::Found(stands) => (stands.at, PoseQuality::Tracking),
            Place::Lost(_) => (wheels, PoseQuality::Lost),
        };
        self.estimate = LocalizationEstimate {
            pose,
            quality,
            accuracy: None,
            timestamp_ms: input.timestamp_ms,
        };
        Ok(())
    }

    fn output(&self) -> LocalizationEstimate {
        self.estimate
    }

    /// A person says the robot is at `pose`: it finds itself where it stands when that is
    /// near enough, by the measure a robot that knows its place takes such a word by.
    fn reset(&mut self, pose: Pose) {
        let (Place::Lost(stands) | Place::Found(stands)) = &mut self.place else {
            self.estimate.pose = pose;
            return;
        };
        stands.wheels = None;
        if stands.is_within(pose, (POSE_TAKEN_M, POSE_TAKEN_RAD)) {
            self.lost.set(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cycle(localization: &mut SimLocalization, wheels: Pose) -> LocalizationEstimate {
        let input = LocalizationInput {
            odometry_pose: wheels,
            scan: None,
            scan_health: None,
            imu: None,
            imu_health: None,
            timestamp_ms: 0,
        };
        localization.update(&input).unwrap();
        localization.output()
    }

    fn is_at(estimate: &LocalizationEstimate, place: Pose) -> bool {
        estimate.quality == PoseQuality::Tracking
            && estimate.pose.distance_to(&place) < 1e-9
            && delta_theta(estimate.pose.theta, place.theta).abs() < 1e-9
    }

    /// A lost robot drives on a little and comes to stand; told a wrong place it stays
    /// lost, told one near enough it is found where it stands, and goes by its wheels
    /// again once it took that place.
    #[test]
    fn a_lost_robot_is_found_where_it_stands_by_a_place_near_it_alone() {
        let lost = PlaceLost::default();
        let mut sim = SimLocalization::new(Pose::ORIGIN, lost.clone());
        assert_eq!(sim.output().quality, PoseQuality::Lost, "before it looked");
        let start = Pose::new(4.0, 2.0, 0.5);
        assert!(is_at(&cycle(&mut sim, start), start));

        lost.set(true);
        assert_eq!(cycle(&mut sim, start).quality, PoseQuality::Lost);
        let stands = Pose::new(4.1, 2.0, 0.6);
        assert_eq!(cycle(&mut sim, stands).quality, PoseQuality::Lost);

        let turned = Pose::new(4.1, 2.0, 0.6 + POSE_TAKEN_RAD + 0.01);
        for wrong in [Pose::new(4.1 + POSE_TAKEN_M + 0.01, 2.0, 0.6), turned] {
            sim.reset(wrong);
            for _ in 0..3 {
                assert_eq!(cycle(&mut sim, wrong).quality, PoseQuality::Lost);
            }
        }
        let near = Pose::new(3.5, 2.3, 0.2);
        sim.reset(near);
        for _ in 0..3 {
            assert!(is_at(&cycle(&mut sim, near), stands));
        }
        assert!(is_at(&cycle(&mut sim, stands), stands), "taken");
        let on = Pose::new(4.2, 2.05, 0.6);
        assert!(is_at(&cycle(&mut sim, on), on));

        lost.set(true);
        assert_eq!(cycle(&mut sim, on).quality, PoseQuality::Lost, "and again");
    }

    /// Moved while it is lost and told wrong, a robot goes from where it stands and not
    /// from where it was said to be; left to find itself, it is there.
    #[test]
    fn a_lost_robot_that_is_moved_finds_itself_where_that_brought_it() {
        let lost = PlaceLost::default();
        let mut sim = SimLocalization::new(Pose::ORIGIN, lost.clone());
        let start = Pose::new(4.0, 2.0, 0.0);
        cycle(&mut sim, start);
        lost.set(true);
        cycle(&mut sim, start);
        // Said to be elsewhere and facing the other way, it drives 0.1 m forward.
        let quarter = std::f64::consts::FRAC_PI_2;
        let said = Pose::new(20.0, 20.0, quarter);
        sim.reset(said);
        cycle(&mut sim, said);
        cycle(&mut sim, Pose::new(20.0, 20.1, quarter));
        lost.set(false);
        let found = cycle(&mut sim, Pose::new(20.0, 20.1, quarter));
        assert!(is_at(&found, Pose::new(4.1, 2.0, 0.0)), "{found:?}");
    }
}
