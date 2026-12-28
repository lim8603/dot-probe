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
//! so the judgement does not flip inside the band.
//!
//! The next band on is judged while the robot still crosses or eases back past
//! the one before, as it nears it: crossed at the higher of the two rates, so the
//! rate it eases back from is not cut, or held below. A band it would reach before
//! it could ease a rate off, it judges with the one before: it crosses neither
//! where it could not settle below the next. See ADR-099.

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
    /// The speed, m/s, the robot gains past a band's high end easing its
    /// acceleration off from the band's to none: how far above that end the next
    /// band must begin for the robot to settle below it.
    pub settle: f64,
}

/// What a tick drives by among the bands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crossing {
    /// The target speed, m/s, out of every band.
    pub target: f64,
    /// The acceleration the robot crosses the band at, or eases back from past
    /// its far end, m/s²: the band's, or the higher one of a band before or
    /// after it runs into; `None` away from any.
    pub min_accel: Option<f64>,
    /// How far past the far end of the band it crosses the robot is, m/s, easing
    /// back from the band's rate: `0.0` until it reaches that end.
    pub past: f64,
    /// Whether it crosses that band slowing down.
    pub down: bool,
    /// The low end, m/s, of the next band up that the robot holds below while it
    /// crosses or eases back past another: no step it takes rises past it.
    /// Infinite where none.
    pub below: f64,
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

/// `band` as `bands`, sorted low to high and apart, now have it: those that
/// overlap it as one, a tag changed on the way having widened or strengthened
/// it; itself where none does.
fn as_now(bands: &[VibrationBand], band: VibrationBand) -> VibrationBand {
    bands
        .iter()
        .filter(|b| b.low_mps <= band.high_mps && b.high_mps >= band.low_mps)
        .copied()
        .reduce(|a, b| VibrationBand {
            low_mps: a.low_mps.min(b.low_mps),
            high_mps: a.high_mps.max(b.high_mps),
            min_accel_mps2: a.min_accel_mps2.max(b.min_accel_mps2),
        })
        .unwrap_or(band)
}

/// Whether a robot crossing `band` at `rate` (m/s²) toward `target` (m/s) has
/// room past it: the next band up, where it begins before the robot has eased
/// that rate off, it must cross too, and so on up, as it would otherwise settle
/// inside one.
fn clears(
    bands: &[VibrationBand],
    band: &VibrationBand,
    rate: f64,
    target: f64,
    reach: &mut impl FnMut(f64) -> Reach,
) -> bool {
    let (mut near, mut rate) = (*band, rate);
    for next in bands.iter().filter(|b| b.low_mps > band.high_mps) {
        if next.low_mps - near.high_mps >= reach(rate).settle {
            return true;
        }
        if target <= next.high_mps || !reach(next.min_accel_mps2).crosses {
            return false;
        }
        near = *next;
        rate = rate.max(next.min_accel_mps2);
    }
    true
}

/// A band the robot crossed, or crosses slowing down.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Crossed {
    band: VibrationBand,
    down: bool,
    /// Slowing down, the lowest speed, m/s, out of every band, it was led toward
    /// since the crossing began.
    goal: f64,
    /// The acceleration, m/s², it crosses at: the band's, or more where it ran on
    /// from or toward a band of a higher one.
    rate: f64,
}

/// The next band on from the one the robot crosses or eases back past.
enum Onward {
    /// None near enough to tell.
    Away,
    /// One it holds below, at this low end, m/s.
    Below(f64),
    /// One it crosses at this acceleration, m/s², from its lead on.
    Cross(VibrationBand, f64),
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
    /// The band is read as `bands` now have it. Past the far end, a next band on
    /// it reaches takes over. `None` once over.
    fn carry_on(
        &mut self,
        bands: &[VibrationBand],
        speed: f64,
        target: f64,
        reach: &mut impl FnMut(f64) -> Reach,
    ) -> Option<Crossing> {
        let mut crossed = self.crossed?;
        crossed.band = as_now(bands, crossed.band);
        crossed.rate = crossed.rate.max(crossed.band.min_accel_mps2);
        let band = crossed.band;
        let at = reach(crossed.rate);
        let target = if crossed.down {
            target.min(crossed.goal)
        } else {
            target
        };
        let (past, beyond, tail) = if crossed.down {
            (band.low_mps - speed, true, at.tail_down)
        } else {
            (speed - band.high_mps, target > band.high_mps, at.tail_up)
        };
        let on = if past < -AT_END {
            // Inside the band, or above it within the lead, slowing down.
            crossed.down && speed <= band.high_mps + at.lead
        } else {
            beyond && past < tail
        };
        if !on {
            // Speeding up inside the band, the crossing goes on as judged.
            self.crossed = (past < -AT_END && !crossed.down).then_some(crossed);
            return None;
        }
        crossed.goal = target;
        let mut below = f64::INFINITY;
        match self.onward(bands, &crossed, speed, target, reach) {
            Onward::Cross(next, rate) if past >= -AT_END => {
                self.crossed = Some(Crossed {
                    band: next,
                    rate,
                    ..crossed
                });
                return Some(Crossing {
                    target,
                    min_accel: Some(rate),
                    past: 0.0,
                    down: crossed.down,
                    below,
                });
            }
            Onward::Cross(_, rate) => crossed.rate = rate,
            Onward::Below(low) => below = low,
            Onward::Away => {}
        }
        self.crossed = Some(crossed);
        Some(Crossing {
            target: target.min(below),
            min_accel: Some(crossed.rate),
            past: past.max(0.0),
            down: crossed.down,
            below,
        })
    }

    /// The next band on from `from`, which the robot at `speed` crosses or eases
    /// back past toward `target` (m/s). Up, one the target lies beyond is judged
    /// as the robot nears it, as one away from any band would be, and crossed at
    /// its rate or `from`'s, whichever is more; one it cannot cross, or that the
    /// target stops short of, it holds below. Down, one the target lies below it
    /// crosses from its lead on, at the higher of the two rates.
    fn onward(
        &mut self,
        bands: &[VibrationBand],
        from: &Crossed,
        speed: f64,
        target: f64,
        reach: &mut impl FnMut(f64) -> Reach,
    ) -> Onward {
        if from.down {
            return match bands.iter().rev().find(|b| b.high_mps < from.band.low_mps) {
                Some(next) if target <= next.low_mps => {
                    let rate = from.rate.max(next.min_accel_mps2);
                    if speed <= next.high_mps + reach(rate).lead {
                        Onward::Cross(*next, rate)
                    } else {
                        Onward::Away
                    }
                }
                _ => Onward::Away,
            };
        }
        let Some(next) = bands.iter().find(|b| b.low_mps > from.band.high_mps) else {
            return Onward::Away;
        };
        if target <= next.high_mps {
            return Onward::Below(next.low_mps);
        }
        let rate = from.rate.max(next.min_accel_mps2);
        let at = reach(rate);
        let crosses = match self.judged {
            Some((judged, crosses)) if judged == *next => crosses,
            _ => {
                if speed < next.low_mps - at.lead.max(at.easing) {
                    return Onward::Away;
                }
                let crosses =
                    reach(next.min_accel_mps2).crosses && clears(bands, next, rate, target, reach);
                self.judged = Some((*next, crosses));
                crosses
            }
        };
        if !crosses {
            Onward::Below(next.low_mps)
        } else if speed < next.low_mps - at.lead {
            Onward::Away
        } else {
            Onward::Cross(*next, rate)
        }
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
        if let Some((band, _)) = self.judged
            && (target <= band.low_mps || speed >= band.high_mps - AT_END)
        {
            self.judged = None;
        }
        if let Some(crossing) = self.carry_on(bands, speed, target, &mut reach) {
            return crossing;
        }
        let away = Crossing {
            target,
            min_accel: None,
            past: 0.0,
            down: false,
            below: f64::INFINITY,
        };

        if let Some(band) = bands.iter().find(|b| speed < b.high_mps - AT_END)
            && target > band.high_mps
        {
            // A crossing begun goes on, at the rate it has come to.
            let begun = self.crossed.filter(|c| !c.down && c.band == *band);
            let rate = begun.map_or(band.min_accel_mps2, |c| c.rate);
            let at = reach(rate);
            let crosses = match self.judged {
                _ if begun.is_some() => true,
                Some((judged, crosses)) if judged == *band => crosses,
                _ => {
                    if speed < band.low_mps - at.lead.max(at.easing) {
                        self.crossed = None;
                        return away;
                    }
                    let crosses = at.crosses && clears(bands, band, rate, target, &mut reach);
                    self.judged = Some((*band, crosses));
                    crosses
                }
            };
            if crosses && begun.is_none() && speed < band.low_mps - at.lead {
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
            let mut record = Crossed {
                band: *band,
                down: false,
                goal: target,
                rate,
            };
            let mut below = f64::INFINITY;
            match self.onward(bands, &record, speed, target, &mut reach) {
                Onward::Cross(_, rate) => record.rate = rate,
                Onward::Below(low) => below = low,
                Onward::Away => {}
            }
            self.crossed = Some(record);
            return Crossing {
                target: target.min(below),
                min_accel: Some(record.rate),
                below,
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
                rate: band.min_accel_mps2,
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
            settle: 0.0,
        }
    }

    fn cannot(_: f64) -> Reach {
        Reach {
            crosses: false,
            lead: 0.0,
            easing: 0.0,
            tail_up: 0.0,
            tail_down: 0.0,
            settle: 0.0,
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
                settle: 0.0,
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
                below: f64::INFINITY,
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
            settle: 0.0,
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

    /// A band from 0.7 to 0.8 m/s, past [`BAND`]'s tail end in [`long_tails`].
    fn next_up(min_accel_mps2: f64) -> VibrationBand {
        VibrationBand {
            low_mps: 0.7,
            high_mps: 0.8,
            min_accel_mps2,
        }
    }

    /// Tails of 0.2 m/s either way, crossing at up to 1 m/s², and settling taking
    /// nothing, so a band is crossed for its tail to run into the next.
    fn long_tails(min_accel: f64) -> Reach {
        Reach {
            crosses: min_accel <= 1.0,
            lead: 0.05,
            easing: 0.0,
            tail_up: 0.2,
            tail_down: 0.2,
            settle: 0.0,
        }
    }

    /// Easing back past a band, a robot nearing the next one it cannot cross holds
    /// below it, still easing back.
    #[test]
    fn easing_back_past_a_band_the_next_one_it_cannot_cross_holds_it_below() {
        let bands = [BAND, next_up(2.0)];
        let mut crossing = BandCrossing::default();
        crossing.step(&bands, 0.4, 1.2, long_tails);
        let got = crossing.step(&bands, 0.66, 1.2, long_tails);
        assert!((got.target - 0.7).abs() < 1e-12, "{got:?}");
        let got = crossing.step(&bands, 0.71, 1.2, long_tails);
        assert!((got.target - 0.7).abs() < 1e-12, "{got:?}");
        assert!((got.below - 0.7).abs() < 1e-12, "{got:?}");
        assert_eq!(got.min_accel, Some(0.5), "still easing back");
        assert!((got.past - 0.11).abs() < 1e-12, "{got:?}");
    }

    /// Easing back past a band, a robot crosses the next from its lead on at the
    /// higher of the two rates: the next one's where it is more, the rate it
    /// eases back from where that is.
    #[test]
    fn easing_back_past_a_band_the_next_is_crossed_at_the_higher_rate() {
        let bands = [BAND, next_up(0.9)];
        let mut crossing = BandCrossing::default();
        crossing.step(&bands, 0.4, 1.2, long_tails);
        let got = crossing.step(&bands, 0.62, 1.2, long_tails);
        assert_eq!(got.min_accel, Some(0.5), "not near the next yet");
        assert!(got.past > 0.0);
        let got = crossing.step(&bands, 0.66, 1.2, long_tails);
        assert_eq!(
            got,
            Crossing {
                target: 1.2,
                min_accel: Some(0.9),
                past: 0.0,
                down: false,
                below: f64::INFINITY,
            }
        );
        assert_eq!(
            crossing.step(&bands, 0.75, 1.2, long_tails).min_accel,
            Some(0.9)
        );

        let hard = VibrationBand {
            min_accel_mps2: 0.8,
            ..BAND
        };
        let bands = [hard, next_up(0.3)];
        let mut crossing = BandCrossing::default();
        crossing.step(&bands, 0.4, 1.2, long_tails);
        crossing.step(&bands, 0.62, 1.2, long_tails);
        assert_eq!(
            crossing.step(&bands, 0.75, 1.2, long_tails).min_accel,
            Some(0.8)
        );
    }

    /// Slowing down past a band, a robot crosses the next one down from its lead
    /// on at the higher of the two rates.
    #[test]
    fn slowing_down_past_a_band_the_next_down_is_crossed_at_the_higher_rate() {
        let bands = [BAND, next_up(0.3)];
        let mut crossing = BandCrossing::default();
        assert!(crossing.step(&bands, 0.75, 0.0, long_tails).down);
        let got = crossing.step(&bands, 0.68, 0.0, long_tails);
        assert_eq!(got.min_accel, Some(0.3), "not near the next yet");
        let got = crossing.step(&bands, 0.64, 0.0, long_tails);
        assert_eq!(got.min_accel, Some(0.5));
        assert!(got.down);
        assert!(got.past.abs() < 1e-12, "{got:?}");
    }

    /// A band a tag widens or strengthens while the robot eases back past it is
    /// read as it now is: the robot is inside again, or eases back from the
    /// stronger rate.
    #[test]
    fn a_band_changed_on_the_way_is_read_as_it_now_is() {
        let mut crossing = BandCrossing::default();
        crossing.step(&[BAND], 0.5, 1.0, tails(0.02, 0.01));
        let wide = VibrationBand {
            high_mps: 0.7,
            ..BAND
        };
        let got = crossing.step(&[wide], 0.61, 1.0, tails(0.02, 0.01));
        assert_eq!(got.min_accel, Some(0.5));
        assert!(got.past.abs() < 1e-12, "inside again: {got:?}");

        let mut crossing = BandCrossing::default();
        crossing.step(&[BAND], 0.5, 1.0, tails(0.02, 0.01));
        let strong = VibrationBand {
            min_accel_mps2: 0.8,
            ..BAND
        };
        let got = crossing.step(&[strong], 0.61, 1.0, tails(0.02, 0.01));
        assert_eq!(got.min_accel, Some(0.8));
        assert!((got.past - 0.01).abs() < 1e-12, "{got:?}");
    }

    /// A band that begins before the robot could ease the rate off the one below,
    /// and that it cannot cross or that the goal stops at, is judged with that
    /// one: the robot crosses neither. Further up, it crosses.
    #[test]
    fn a_band_too_near_the_one_below_is_judged_with_it() {
        let settling = |settle: f64| {
            move |min_accel: f64| Reach {
                crosses: min_accel <= 1.0,
                lead: 0.05,
                easing: 0.0,
                tail_up: 0.0,
                tail_down: 0.0,
                settle,
            }
        };
        let bands = [BAND, next_up(2.0)];
        let got = BandCrossing::default().step(&bands, 0.4, 1.2, settling(0.15));
        assert!((got.target - 0.4).abs() < 1e-12, "{got:?}");
        let got = BandCrossing::default().step(&bands, 0.4, 0.75, settling(0.15));
        assert!(
            (got.target - 0.4).abs() < 1e-12,
            "goal at its low end: {got:?}"
        );
        let got = BandCrossing::default().step(&bands, 0.4, 1.2, settling(0.05));
        assert_eq!(got.min_accel, Some(0.5), "room to settle: {got:?}");

        let bands = [BAND, next_up(0.9)];
        let got = BandCrossing::default().step(&bands, 0.4, 1.2, settling(0.15));
        assert_eq!(got.min_accel, Some(0.5), "crosses both: {got:?}");
    }
}
