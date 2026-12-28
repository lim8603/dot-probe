//! The outline of a robot's safety fields, as a scanner draws them round its body.
//!
//! A set's fields reach out the way the robot drives in the situations the set
//! serves, as far as the field goes, across the body's width and a side margin
//! either side: ahead driving forward, behind only reversing, to the turning side
//! in a curve, both sides moving sideways, and all round, past the circle the
//! body sweeps, turning on the spot. A set only for standing draws none.
//!
//! The simulated world checks other bodies against these outlines in place of a
//! real scanner, and traffic planning is to keep robots out of them, so both read
//! this one rule: two outlines would let planning send a robot where its scanner
//! stops it. See ADR-101.

use probe_math::OrientedRect;

use crate::field_set::{FieldSetConfig, Situation};
use crate::types::Pose;

/// A robot's body: a rectangle centred on its pose, m.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Body {
    /// Along its heading.
    pub length_m: f64,
    pub width_m: f64,
}

impl Body {
    /// The body standing at `pose`.
    #[must_use]
    pub fn at(&self, pose: &Pose) -> OrientedRect {
        let (l, w) = (0.5 * self.length_m, 0.5 * self.width_m);
        OrientedRect::in_frame(pose.x, pose.y, pose.theta, -l, l, -w, w)
    }
}

/// One piece of a field: a rectangle, or the disc a body sweeps turning on the spot.
///
/// The turn is a disc and not the square round it: the square turns with the body,
/// and its corners reach √2 times as far, so a robot traffic planning lets stand
/// beside a turning one would stop it at some headings and not at others.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FieldPiece {
    Rect(OrientedRect),
    /// Centred on `(x, y)`, `r` in radius, m.
    Disc {
        x: f64,
        y: f64,
        r: f64,
    },
}

impl FieldPiece {
    /// Whether it shares any point with `body`, edges that only touch included.
    #[must_use]
    pub fn overlaps(&self, body: &OrientedRect) -> bool {
        match self {
            Self::Rect(rect) => rect.overlaps(body),
            Self::Disc { x, y, r } => body.distance_to(*x, *y) <= *r,
        }
    }
}

/// The fields of one set drawn round a body at a pose.
#[derive(Debug, Clone, PartialEq)]
pub struct SetOutline {
    pub protective: Vec<FieldPiece>,
    /// Each warning field, nearest first.
    pub warnings: Vec<Vec<FieldPiece>>,
}

/// The fields of set `set` of `config` round `body` at `pose`, `side_margin_m`
/// wider than the body either side. `None` for a set the model does not declare
/// or draws without a protective field length.
#[must_use]
pub fn set_outline(
    config: &FieldSetConfig,
    set: u8,
    body: Body,
    side_margin_m: f64,
    pose: &Pose,
) -> Option<SetOutline> {
    let protective_m = config.protective_of(set)?;
    let reach = Reach::of(config.situations_of(set));
    let draw = |length_m| reach.outline(body, side_margin_m, length_m, pose);
    Some(SetOutline {
        protective: draw(protective_m),
        warnings: config
            .plan(set)
            .map(|plan| plan.bounds_m.iter().map(|&bound| draw(bound)).collect())
            .unwrap_or_default(),
    })
}

/// Which ways a set's fields reach out from the body, as bits.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Reach(u8);

impl Reach {
    const AHEAD: u8 = 1;
    const BEHIND: u8 = 1 << 1;
    const LEFT: u8 = 1 << 2;
    const RIGHT: u8 = 1 << 3;
    const ROUND: u8 = 1 << 4;

    fn of(situations: impl IntoIterator<Item = Situation>) -> Self {
        let ways = situations.into_iter().fold(0, |ways, situation| {
            ways | match situation {
                Situation::Standing | Situation::Transfer => 0,
                Situation::Forward | Situation::ForwardFast => Self::AHEAD,
                Situation::Reverse => Self::BEHIND,
                Situation::CurveLeft => Self::AHEAD | Self::LEFT,
                Situation::CurveRight => Self::AHEAD | Self::RIGHT,
                Situation::Sideways => Self::LEFT | Self::RIGHT,
                Situation::Rotate => Self::ROUND,
                // A dock may be driven into either way round.
                Situation::Docking | Situation::Undocking => Self::AHEAD | Self::BEHIND,
            }
        });
        Self(ways)
    }

    fn reaches(self, way: u8) -> bool {
        self.0 & way != 0
    }

    /// The field `length_m` long, in the frame of `body` at `pose`.
    fn outline(self, body: Body, margin: f64, length_m: f64, pose: &Pose) -> Vec<FieldPiece> {
        let (l, w) = (0.5 * body.length_m, 0.5 * body.width_m);
        let at = |x0, x1, y0, y1| {
            FieldPiece::Rect(OrientedRect::in_frame(
                pose.x, pose.y, pose.theta, x0, x1, y0, y1,
            ))
        };
        let mut rects = Vec::new();
        if self.reaches(Self::ROUND) {
            rects.push(FieldPiece::Disc {
                x: pose.x,
                y: pose.y,
                r: l.hypot(w) + margin,
            });
        }
        if self.reaches(Self::AHEAD) {
            rects.push(at(l, l + length_m, -(w + margin), w + margin));
        }
        if self.reaches(Self::BEHIND) {
            rects.push(at(-(l + length_m), -l, -(w + margin), w + margin));
        }
        if self.reaches(Self::LEFT) {
            rects.push(at(-(l + margin), l + margin, w, w + length_m));
        }
        if self.reaches(Self::RIGHT) {
            rects.push(at(-(l + margin), l + margin, -(w + length_m), -w));
        }
        rects
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: Body = Body {
        length_m: 2.0,
        width_m: 1.0,
    };

    const ORIGIN: Pose = Pose {
        x: 0.0,
        y: 0.0,
        theta: 0.0,
    };

    fn other_at(x: f64, y: f64) -> OrientedRect {
        BODY.at(&Pose { x, y, theta: 0.0 })
    }

    fn sets(curves: bool) -> FieldSetConfig {
        use crate::field_set::{FieldSet, FieldSetSpec};
        let spec = |id, situations: &[Situation]| FieldSetSpec {
            set: FieldSet { id, max_speed: 1.0 },
            situations: situations.to_vec(),
            protective_m: Some(1.0),
        };
        let mut specs = vec![
            spec(0, &[Situation::Standing]),
            spec(1, &[Situation::Forward]),
            spec(2, &[Situation::Reverse]),
            spec(3, &[Situation::Rotate]),
        ];
        if curves {
            specs.push(spec(4, &[Situation::CurveLeft]));
        }
        FieldSetConfig::new(&specs, None, curves.then_some(0.2), None).unwrap()
    }

    /// A curve with no set of its own drives inside the forward set's drawing, so
    /// falling back to it does not widen that drawing to the sides.
    #[test]
    fn a_set_is_drawn_for_the_situations_given_it_not_those_falling_back() {
        let beside = other_at(0.0, 1.4);
        let forward = set_outline(&sets(false), 1, BODY, 0.3, &ORIGIN).unwrap();
        assert_eq!(forward.protective.len(), 1, "ahead only");
        assert!(!forward.protective.iter().any(|r| r.overlaps(&beside)));
        let curve = set_outline(&sets(true), 4, BODY, 0.3, &ORIGIN).unwrap();
        assert!(curve.protective.iter().any(|r| r.overlaps(&beside)));
        assert!(
            set_outline(&sets(false), 0, BODY, 0.3, &ORIGIN)
                .unwrap()
                .protective
                .is_empty()
        );
        assert!(
            set_outline(&sets(false), 9, BODY, 0.3, &ORIGIN).is_none(),
            "no such set"
        );
    }

    fn hits(reach: Reach, other: &OrientedRect) -> bool {
        reach
            .outline(BODY, 0.3, 1.0, &ORIGIN)
            .iter()
            .any(|r| r.overlaps(other))
    }

    #[test]
    fn a_forward_field_reaches_ahead_across_the_body_and_its_margin() {
        let ahead = Reach::of([Situation::Forward]);
        // Its front 1.0 m ahead of centre, the field to 2.0 m: another body's rear
        // 2.0 m ahead (centre at 3.0) touches its tip.
        assert!(hits(ahead, &other_at(3.0, 0.0)));
        assert!(!hits(ahead, &other_at(3.1, 0.0)));
        // Across: half width 0.5 + margin 0.3; another body half width 0.5.
        assert!(hits(ahead, &other_at(2.0, 1.3)));
        assert!(!hits(ahead, &other_at(2.0, 1.4)));
        assert!(!hits(ahead, &other_at(-3.0, 0.0)), "nothing behind");
        assert!(!hits(ahead, &other_at(0.0, 1.4)), "nothing beside it");
    }

    #[test]
    fn behind_only_reversing_and_beside_only_sideways_or_turning() {
        let behind = other_at(-3.0, 0.0);
        let beside = other_at(0.0, 1.4);
        assert!(hits(Reach::of([Situation::Reverse]), &behind));
        assert!(!hits(Reach::of([Situation::Forward]), &behind));
        assert!(hits(Reach::of([Situation::Sideways]), &beside));
        assert!(hits(Reach::of([Situation::CurveLeft]), &beside));
        assert!(!hits(Reach::of([Situation::CurveRight]), &beside));
        assert!(hits(Reach::of([Situation::Rotate]), &beside));
        assert!(
            Reach::of([Situation::Standing, Situation::Transfer])
                .outline(BODY, 0.3, 1.0, &ORIGIN)
                .is_empty()
        );
    }

    #[test]
    fn turning_on_the_spot_covers_the_circle_its_corners_sweep() {
        let round = Reach::of([Situation::Rotate]);
        // Corners at hypot(1.0, 0.5) ≈ 1.118 m; with the margin 1.418 m.
        let sweep = 1.0_f64.hypot(0.5) + 0.3;
        assert!(hits(round, &other_at(sweep + 0.99, 0.0)));
        assert!(!hits(round, &other_at(sweep + 1.01, 0.0)));
    }

    /// The circle holds whichever way the body faces mid-turn: a square of the same
    /// reach turns with the body and its corners reach farther.
    #[test]
    fn a_turn_reaches_the_circle_whichever_way_the_body_faces() {
        let round = Reach::of([Situation::Rotate]);
        let sweep = 1.0_f64.hypot(0.5) + 0.3;
        for theta in [0.0, std::f64::consts::FRAC_PI_4, -0.85, 1.11, 2.0] {
            let pose = Pose { theta, ..ORIGIN };
            let reaches = |other: &OrientedRect| {
                round
                    .outline(BODY, 0.3, 1.0, &pose)
                    .iter()
                    .any(|r| r.overlaps(other))
            };
            assert!(reaches(&other_at(sweep + 0.99, 0.0)), "inside at {theta}");
            assert!(!reaches(&other_at(sweep + 1.01, 0.0)), "outside at {theta}");
        }
    }

    /// A carrier turning on the spot, its body 2.1 m by 1.283 m, does not stop for
    /// one standing square to it 3.2 m away, though a square field turned to -0.85
    /// rad would reach it with a corner.
    #[test]
    fn a_turning_carrier_leaves_one_standing_beyond_its_circle() {
        let carrier = Body {
            length_m: 2.1,
            width_m: 1.283,
        };
        let pose = Pose {
            theta: -0.85,
            ..ORIGIN
        };
        let ahead = carrier.at(&Pose { x: -3.2, ..ORIGIN });
        let field = Reach::of([Situation::Rotate]).outline(carrier, 0.3, 0.3, &pose);
        assert!(!field.iter().any(|r| r.overlaps(&ahead)));
        let reach = 1.05_f64.hypot(0.6415) + 0.3;
        let square = OrientedRect::in_frame(0.0, 0.0, -0.85, -reach, reach, -reach, reach);
        assert!(square.overlaps(&ahead), "the corner the circle leaves out");
    }
}
