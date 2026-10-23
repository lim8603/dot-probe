//! How the robot crosses the speed bands a payload shakes in.
//!
//! A payload may declare vibration bands: speed ranges it shakes in when held
//! there, each crossed at no less than its own acceleration. The robot never
//! cruises inside one: a target speed in a band drops to the band's low end. It
//! crosses a band at the band's acceleration at least, from one end to the
//! other, and eases back to its payload's past the far end, as it built the rate
//! up before the near one. Where the limits it may not exceed do not let it reach
//! that rate either way, it stays below the band. Whether it can cross is judged
//! once, as it nears the band's low end, and kept while the target stays beyond,
//! so the judgement does not flip inside the band. See ADR-099.

use crate::motion::CROSSING_SLACK_MPS;
use probe_motion::drive_limits::VibrationBand;

/// How near a band's end, m/s, a speed counts as at it: a robot held at the low
/// end that rounding puts a hair above is not inside the band.
const AT_END: f64 = 1e-6;

/// What the robot can do crossing a band at its acceleration.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reach {
    /// Whether the rate reaches the band's acceleration speeding up and slowing
    /// down alike.
    pub crosses: bool,
    /// The speed, m/s, the robot gains or sheds while its acceleration builds up
    /// to the band's: how far before the band the crossing begins.
    pub lead: f64,
    /// The speed, m/s, the robot still gains easing off the acceleration it
    /// speeds up at now, away from any band: how far below a band it is judged at
    /// the latest, so one it cannot cross it settles below instead of easing off
    /// into it.
    pub easing: f64,
    /// The speed, m/s, the robot gains past a band's high end easing its
    /// acceleration back down from the band's to its payload's.
    pub tail_up: f64,
    /// The speed, m/s, the robot sheds past a band's low end easing its
    /// deceleration back down from the band's to its payload's.
    pub tail_down: f64,
}

/// What a tick drives by among the bands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crossing {
    /// The target speed, m/s, out of every band.
    pub target: f64,
    /// The acceleration of the band the robot is crossing, or easing back from
    /// past its far end, m/s²; `None` away from any.
    pub min_accel: Option<f64>,
    /// How far past the far end of the band it crosses the robot is, m/s, easing
    /// back from the band's rate: `0.0` until it reaches that end.
    pub past: f64,
    /// Whether it crosses that band slowing down.
    pub down: bool,
}

/// The speed, m/s, a target of `speed` comes to among `bands`, sorted low to high
/// and apart: a band's low end where it lies inside one, up to its high end, or
/// itself.
#[must_use]
pub fn out_of_bands(bands: &[VibrationBand], speed: f64) -> f64 {
    bands
        .iter()
        .find(|b| speed > b.low_mps && speed <= b.high_mps)
        .map_or(speed, |b| b.low_mps)
}

/// The highest speed, m/s, a robot at `speed` heading for `goal` drives at below
/// the bands, sorted low to high and apart: the low end of the next band up from
/// it that the goal, in a band at its low end, lies no higher than; infinite
/// where none. Such a band it would only rise into to come back down.
#[must_use]
pub fn held_below(bands: &[VibrationBand], speed: f64, goal: f64) -> f64 {
    let goal = out_of_bands(bands, goal);
    bands
        .iter()
        .find(|b| speed < b.high_mps - AT_END && goal <= b.low_mps)
        .map_or(f64::INFINITY, |b| b.low_mps)
}

/// A band the robot crossed, or crosses slowing down.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Crossed {
    band: VibrationBand,
    down: bool,
    /// Slowing down, the lowest speed, m/s, out of every band, it was led toward
    /// since the crossing began.
    goal: f64,
}

/// The judgement on the band the robot last neared from below, and the band it
/// crosses or last crossed, while it eases back from its rate past the far end.
#[derive(Debug, Clone, Copy, Default)]
pub struct BandCrossing {
    judged: Option<(VibrationBand, bool)>,
    crossed: Option<Crossed>,
}

impl BandCrossing {
    /// The crossing the robot at `speed`, led toward `target` (m/s), out of every
    /// band, carries on with: down through the band it crosses slowing down, or
    /// past the far end of the one it crossed while the band's rate eases back to
    /// the payload's at the crossing's jerk, as it built up before the near end.
    /// `None` once over.
    fn carry_on(
        &mut self,
        speed: f64,
        target: f64,
        reach: &mut impl FnMut(f64) -> Reach,
    ) -> Option<Crossing> {
        let crossed = self.crossed?;
        let band = crossed.band;
        let reach = reach(band.min_accel_mps2);
        let target = if crossed.down {
            target.min(crossed.goal)
        } else {
            target
        };
        let (past, beyond, tail) = if crossed.down {
            (band.low_mps - speed, true, reach.tail_down)
        } else {
            (speed - band.high_mps, target > band.high_mps, reach.tail_up)
        };
        let on = if past < -AT_END {
            // Inside the band, or above it within the lead, slowing down.
            crossed.down && speed <= band.high_mps + reach.lead
        } else {
            beyond && past < tail
        };
        if !on {
            if past >= -AT_END || crossed.down {
                self.crossed = None;
            }
            return None;
        }
        self.crossed = Some(Crossed {
            goal: target,
            ..crossed
        });
        Some(Crossing {
            target,
            min_accel: Some(band.min_accel_mps2),
            past: past.max(0.0),
            down: crossed.down,
        })
    }

    /// Leads the robot at `speed` toward `goal` (m/s), the speed it heads for,
    /// through `bands`, sorted low to high and apart; `reach` tells what it can
    /// do crossing at a given acceleration.
    ///
    /// A crossing slowing down, once begun, runs on to the band's low end and
    /// past it over the tail, toward the lowest goal it has been led toward
    /// meanwhile: a goal that comes and goes from one tick to the next, as a
    /// slowdown planned under a jerk holds the robot back one tick and not the
    /// next, does not turn it back inside the band.
    pub fn step(
        &mut self,
        bands: &[VibrationBand],
        speed: f64,
        goal: f64,
        mut reach: impl FnMut(f64) -> Reach,
    ) -> Crossing {
        let target = out_of_bands(bands, goal);
        if let Some(crossing) = self.carry_on(speed, target, &mut reach) {
            return crossing;
        }
        if let Some((band, _)) = self.judged
            && (target <= band.low_mps || speed >= band.high_mps - AT_END)
        {
            self.judged = None;
        }
        let away = Crossing {
            target,
            min_accel: None,
            past: 0.0,
            down: false,
        };

        if let Some(band) = bands.iter().find(|b| speed < b.high_mps - AT_END)
            && target > band.high_mps
        {
            let reach = reach(band.min_accel_mps2);
            let crosses = match self.judged {
                Some((judged, crosses)) if judged == *band => crosses,
                _ => {
                    if speed < band.low_mps - reach.lead.max(reach.easing) {
                        self.crossed = None;
                        return away;
                    }
                    self.judged = Some((*band, reach.crosses));
                    reach.crosses
                }
            };
            if crosses && speed < band.low_mps - reach.lead {
                self.crossed = None;
                return away;
            }
            if !crosses {
                self.crossed = None;
                return Crossing {
                    target: band.low_mps,
                    ..away
                };
            }
            self.crossed = Some(Crossed {
                band: *band,
                down: false,
                goal: target,
            });
            return Crossing {
                min_accel: Some(band.min_accel_mps2),
                ..away
            };
        }

        // A robot landing on a band's low end from below may run past it by the
        // slack a jerk-limited ramp eases back from: not inside it to cross.
        if let Some(band) = bands
            .iter()
            .rev()
            .find(|b| speed > b.low_mps + CROSSING_SLACK_MPS)
            && target <= band.low_mps
            && speed <= band.high_mps + reach(band.min_accel_mps2).lead
        {
            self.crossed = Some(Crossed {
                band: *band,
                down: true,
                goal: target,
            });
            return Crossing {
                min_accel: Some(band.min_accel_mps2),
                down: true,
                ..away
            };
        }
        self.crossed = None;
        away
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BAND: VibrationBand = VibrationBand {
        low_mps: 0.4,
        high_mps: 0.6,
        min_accel_mps2: 0.5,
    };

    fn can(lead: f64) -> impl FnMut(f64) -> Reach {
        move |_| Reach {
            crosses: true,
            lead,
            easing: 0.0,
            tail_up: 0.0,
            tail_down: 0.0,
        }
    }

    fn cannot(_: f64) -> Reach {
        Reach {
            crosses: false,
            lead: 0.0,
            easing: 0.0,
            tail_up: 0.0,
            tail_down: 0.0,
        }
    }

    /// A robot still easing off its acceleration is judged that much below a
    /// band: one that cannot cross settles at the low end from there, and one
    /// that can still begins to cross only at its lead.
    #[test]
    fn a_robot_is_judged_as_far_below_as_it_takes_to_ease_off() {
        let easing = |crosses: bool| {
            move |_| Reach {
                crosses,
                lead: 0.05,
                easing: 0.1,
                tail_up: 0.0,
                tail_down: 0.0,
            }
        };
        let mut bands = BandCrossing::default();
        let got = bands.step(&[BAND], 0.28, 1.0, easing(false));
        assert!((got.target - 1.0).abs() < 1e-12, "not yet judged");
        let got = bands.step(&[BAND], 0.32, 1.0, easing(false));
        assert!((got.target - 0.4).abs() < 1e-12, "settles below");

        let mut bands = BandCrossing::default();
        let got = bands.step(&[BAND], 0.32, 1.0, easing(true));
        assert_eq!(got.min_accel, None, "judged, not crossing yet");
        assert!((got.target - 1.0).abs() < 1e-12);
        let got = bands.step(&[BAND], 0.36, 1.0, easing(true));
        assert_eq!(got.min_accel, Some(0.5));
    }

    /// A target in a band, up to its high end, drops to its low end; one on
    /// either side stays.
    #[test]
    fn a_target_in_a_band_drops_to_its_low_end() {
        let mut bands = BandCrossing::default();
        for (target, expected) in [(0.3, 0.3), (0.4, 0.4), (0.5, 0.4), (0.6, 0.4), (0.7, 0.7)] {
            let crossing = bands.step(&[BAND], 0.0, target, can(0.0));
            assert!(
                (crossing.target - expected).abs() < 1e-12,
                "{target} → {}",
                crossing.target
            );
        }
    }

    /// Speeding up past a band, the robot crosses at the band's acceleration from
    /// `lead` below its low end until its high end.
    #[test]
    fn speeding_up_crosses_from_the_lead_to_the_high_end() {
        let mut bands = BandCrossing::default();
        for (speed, crossing) in [
            (0.2, false),
            (0.34, false),
            (0.36, true),
            (0.5, true),
            (0.6, false),
        ] {
            let got = bands.step(&[BAND], speed, 1.0, can(0.05));
            assert_eq!(got.min_accel.is_some(), crossing, "at {speed}");
            assert!((got.target - 1.0).abs() < 1e-12);
        }
    }

    /// Slowing down past a band, the robot crosses at its acceleration from `lead`
    /// above its high end until its low end.
    #[test]
    fn slowing_down_crosses_from_the_lead_to_the_low_end() {
        let mut bands = BandCrossing::default();
        for (speed, crossing) in [
            (1.0, false),
            (0.66, false),
            (0.64, true),
            (0.5, true),
            (0.4, false),
        ] {
            let got = bands.step(&[BAND], speed, 0.0, can(0.05));
            assert_eq!(got.min_accel.is_some(), crossing, "at {speed}");
        }
    }

    /// A robot that cannot cross at the band's rate holds its low end, and keeps
    /// that judgement, however its rate changes, while the target stays beyond.
    /// A target that comes down below the band clears it.
    #[test]
    fn a_robot_that_cannot_cross_holds_the_low_end_while_it_is_asked_to() {
        let mut bands = BandCrossing::default();
        let got = bands.step(&[BAND], 0.4, 1.0, cannot);
        assert_eq!(
            got,
            Crossing {
                target: 0.4,
                min_accel: None,
                past: 0.0,
                down: false,
            }
        );
        let got = bands.step(&[BAND], 0.4, 1.0, can(0.0));
        assert!((got.target - 0.4).abs() < 1e-12, "judged once");

        bands.step(&[BAND], 0.4, 0.3, can(0.0));
        let got = bands.step(&[BAND], 0.4, 1.0, can(0.0));
        assert_eq!(got.min_accel, Some(0.5), "judged anew");
    }

    /// Once a robot that can cross has begun, it crosses: a rate that falls
    /// inside the band does not turn it back.
    #[test]
    fn a_crossing_begun_goes_on() {
        let mut bands = BandCrossing::default();
        bands.step(&[BAND], 0.4, 1.0, can(0.0));
        let got = bands.step(&[BAND], 0.5, 1.0, cannot);
        assert_eq!(got.min_accel, Some(0.5));
        assert!((got.target - 1.0).abs() < 1e-12);
    }

    /// Of several bands, the robot crosses the one next on its way.
    #[test]
    fn the_band_next_on_the_way_is_crossed() {
        let upper = VibrationBand {
            low_mps: 0.9,
            high_mps: 1.1,
            min_accel_mps2: 0.8,
        };
        let bands = [BAND, upper];
        let mut crossing = BandCrossing::default();
        assert_eq!(
            crossing.step(&bands, 0.4, 1.5, can(0.0)).min_accel,
            Some(0.5)
        );
        assert_eq!(
            crossing.step(&bands, 0.95, 1.5, can(0.0)).min_accel,
            Some(0.8)
        );
        assert_eq!(
            crossing.step(&bands, 1.0, 0.0, can(0.0)).min_accel,
            Some(0.8)
        );
        assert_eq!(
            crossing.step(&bands, 0.5, 0.0, can(0.0)).min_accel,
            Some(0.5)
        );
        assert_eq!(crossing.step(&bands, 0.7, 0.0, can(0.0)).min_accel, None);
    }

    fn tails(up: f64, down: f64) -> impl FnMut(f64) -> Reach {
        move |_| Reach {
            crosses: true,
            lead: 0.0,
            easing: 0.0,
            tail_up: up,
            tail_down: down,
        }
    }

    /// Past the far end of a band it crossed, the robot eases back from the band's
    /// rate over its tail, speeding up and slowing down alike, and the tail tells
    /// how far past it is.
    #[test]
    fn past_the_far_end_the_rate_eases_back_over_the_tail() {
        let mut bands = BandCrossing::default();
        assert_eq!(
            bands.step(&[BAND], 0.5, 1.0, tails(0.02, 0.01)).min_accel,
            Some(0.5)
        );
        let got = bands.step(&[BAND], 0.61, 1.0, tails(0.02, 0.01));
        assert_eq!(got.min_accel, Some(0.5));
        assert!(!got.down);
        assert!((got.past - 0.01).abs() < 1e-12);
        assert_eq!(
            bands.step(&[BAND], 0.625, 1.0, tails(0.02, 0.01)).min_accel,
            None
        );
        assert_eq!(
            bands.step(&[BAND], 0.61, 1.0, tails(0.02, 0.01)).min_accel,
            None,
            "done"
        );

        let mut bands = BandCrossing::default();
        assert!(bands.step(&[BAND], 0.5, 0.0, tails(0.02, 0.01)).down);
        let got = bands.step(&[BAND], 0.395, 0.0, tails(0.02, 0.01));
        assert_eq!(got.min_accel, Some(0.5));
        assert!(got.down);
        assert!((got.past - 0.005).abs() < 1e-12);
        assert_eq!(
            bands.step(&[BAND], 0.385, 0.0, tails(0.02, 0.01)).min_accel,
            None
        );
    }

    /// A goal no longer beyond the band ends the tail.
    #[test]
    fn a_goal_back_short_of_the_far_end_ends_the_tail() {
        let mut bands = BandCrossing::default();
        bands.step(&[BAND], 0.5, 1.0, tails(0.02, 0.01));
        let got = bands.step(&[BAND], 0.61, 0.6, tails(0.02, 0.01));
        assert_eq!(got.min_accel, None);
    }
}
