//! Bit-exact fingerprints of the judgements the console and the server share.
//!
//! The console runs the kernel as WebAssembly and the server runs it natively,
//! so the same input must give the same bits on both. [`kernel_identity_vectors`]
//! runs the kernel's public judgements over a fixed input set and returns every
//! result; the native test compares them with a committed baseline and the
//! console's test compares the WASM results with the same baseline. See
//! ADR-112.
//!
//! Inputs are written out here or built with `+ - * /`, `sqrt` and
//! `probe_math::float::mul_add`, which round the same everywhere. No
//! transcendental function builds an input directly. A few cases take the
//! curves the kernel itself builds (such as `Nurbs::arc`) as inputs, so those
//! rely on the kernel's own functions already being identical. Where a judgement flips at a
//! threshold, the input is stepped one ULP at a time across it and the case
//! records how the run of answers came out, so a last-bit difference in one
//! function shows up as a different count or fingerprint.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use probe_math::nurbs::{ControlPoint, Nurbs};
use probe_math::{
    OrientedRect, Quaternion, Transform3D, delta_theta, float, global_to_local, local_to_global,
    normalize_angle, point_to_point, point_to_segment,
};
use probe_motion::drive_limits::{Axes, Axis, Carried, LoadLimits, RobotModelLimits, Source};

use crate::entity::{LinkDrive, OrientationType, RouteLink, RouteNode};
use crate::interference::{
    ModelOutline, SiteLink, SiteNode, interfering_link_nodes, interfering_link_spans,
    interfering_pairs,
};
use crate::route_graph::{Congestion, Departure, RouteGraph, TravelTime};
use crate::types::{Polygon, Pose};

/// One judgement's result: a unique name and the value as an `f64`. Flags are
/// 0.0 or 1.0 and counts are whole numbers.
#[derive(Debug, Clone, PartialEq)]
pub struct IdentityCase {
    pub name: String,
    pub value: f64,
}

/// Every case, in a fixed order with unique names.
#[must_use]
pub fn kernel_identity_vectors() -> Vec<IdentityCase> {
    let mut cases = Cases::default();
    coordinates(&mut cases);
    transforms(&mut cases);
    distances(&mut cases);
    rectangles(&mut cases);
    curves(&mut cases);
    curve_thresholds(&mut cases);
    stalling_curves(&mut cases);
    interference(&mut cases);
    interference_drives(&mut cases);
    routing(&mut cases);
    routing_drives(&mut cases);
    motion(&mut cases);
    cases.0
}

#[derive(Default)]
struct Cases(Vec<IdentityCase>);

impl Cases {
    fn num(&mut self, name: impl Into<String>, value: f64) {
        // One NaN, so the sign and payload a platform picks do not count.
        let value = if value.is_nan() {
            f64::from_bits(0x7ff8_0000_0000_0000)
        } else {
            value
        };
        self.0.push(IdentityCase {
            name: name.into(),
            value,
        });
    }

    fn flag(&mut self, name: impl Into<String>, on: bool) {
        self.num(name, f64::from(u8::from(on)));
    }

    fn count(&mut self, name: impl Into<String>, n: usize) {
        self.num(name, small(n));
    }

    /// Finds where `judge` flips between `lo` (true) and `hi` (false) by
    /// halving, records that value, and scans around it. The threshold is
    /// whatever this build's kernel computes, so a platform whose threshold
    /// moves is caught by the threshold case and still scanned across its own.
    fn scan_flip(&mut self, name: &str, lo: f64, hi: f64, judge: impl Fn(f64) -> bool) {
        match flip(lo, hi, &judge) {
            Some(threshold) => {
                self.num(format!("{name}.threshold"), threshold);
                self.scan(name, threshold, 48, judge);
            }
            None => self.flag(format!("{name}.bracketed"), false),
        }
    }

    /// The answers of `judge` at `center` stepped by `-reach ..= reach` ULPs:
    /// how many were true, where the first was, and a fingerprint of the run.
    fn scan(&mut self, name: &str, center: f64, reach: i32, judge: impl Fn(f64) -> bool) {
        let mut trues = 0_usize;
        let mut first: Option<usize> = None;
        let mut print = 0_u32;
        for (i, k) in (-reach..=reach).enumerate() {
            let on = judge(ulps(center, k));
            if on {
                trues += 1;
                first.get_or_insert(i);
            }
            print = print
                .wrapping_mul(1_000_003)
                .wrapping_add(u32::from(on) + 1);
        }
        self.count(format!("{name}.true"), trues);
        self.num(format!("{name}.first"), first.map_or(-1.0, small));
        self.num(format!("{name}.print"), f64::from(print));
    }
}

/// The value between `lo`, where `judge` holds, and `hi`, where it does not,
/// at which it flips: the largest value the halving finds that still holds.
/// `None` when the bracket does not straddle a flip.
fn flip(lo: f64, hi: f64, judge: &impl Fn(f64) -> bool) -> Option<f64> {
    if !judge(lo) || judge(hi) {
        return None;
    }
    let (mut lo, mut hi) = (lo, hi);
    for _ in 0..200 {
        let mid = f64::midpoint(lo, hi);
        if mid <= lo || mid >= hi {
            break;
        }
        if judge(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Some(lo)
}

/// A count as a float; every count here is far below 2^32.
fn small(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

/// `x` moved `k` ULPs away from zero (towards zero when `k` is negative). A step
/// that passes zero continues on the other side with the opposite sign.
fn ulps(x: f64, k: i32) -> f64 {
    const SIGN: u64 = 1 << 63;
    let bits = x.to_bits();
    let magnitude = i64::try_from(bits & !SIGN).unwrap_or(i64::MAX);
    let moved = magnitude.saturating_add(i64::from(k));
    if moved >= 0 {
        f64::from_bits((bits & SIGN) | moved.unsigned_abs())
    } else {
        f64::from_bits(((bits & SIGN) ^ SIGN) | moved.unsigned_abs())
    }
}

/// Uniform values in `[0, 1)` from a fixed linear congruential sequence.
fn unit_sequence(n: usize) -> Vec<f64> {
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    (0..n)
        .map(|_| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            f64::from(u32::try_from(state >> 40).unwrap_or(0)) / 16_777_216.0
        })
        .collect()
}

/// Angles that matter to a rotation: nothing, tiny, the turn points, their
/// neighbours, huge ones, and a sweep of the rest.
fn angles() -> Vec<f64> {
    let mut v = vec![
        0.0, 5e-324, -5e-324, 1e-300, -1e-300, 1e-17, -1e-17, 1e-8, -1e-8, 1e-3, -1e-3, 0.5, -0.5,
        1.0, 2.0, 3.0, -3.0,
    ];
    for k in -8..=8 {
        v.push(f64::from(k) * PI / 8.0);
    }
    for base in [PI, -PI, FRAC_PI_2, -FRAC_PI_2, TAU, -TAU] {
        for k in [-3, -1, 1, 3] {
            v.push(ulps(base, k));
        }
    }
    v.extend([1e3, -1e3, 1e6, -1e6, 1e10, 1e15, -1e15, 1e22]);
    v.extend(unit_sequence(40).into_iter().map(|u| (u - 0.5) * 2.0 * TAU));
    v
}

/// Rotations as `(cos, sin)` pairs from rational parameters, exact to
/// `+ - * /`: a direction without a transcendental function.
fn directions() -> Vec<(f64, f64)> {
    [
        0.0,
        0.1,
        0.25,
        1.0 / 3.0,
        0.5,
        0.7,
        1.0,
        1.5,
        2.0,
        3.0,
        7.0,
        -0.3,
        -1.0,
        -2.5,
    ]
    .into_iter()
    .map(|t: f64| {
        let d = float::mul_add(t, t, 1.0);
        ((1.0 - t * t) / d, 2.0 * t / d)
    })
    .collect()
}

fn coordinates(c: &mut Cases) {
    for (i, a) in angles().into_iter().enumerate() {
        let (gx, gy) = local_to_global(1.25, -0.75, 3.5, -2.0, a);
        let (lx, ly) = global_to_local(1.25, -0.75, 3.5, -2.0, a);
        c.num(format!("math.coord.to_global.x[{i}]"), gx);
        c.num(format!("math.coord.to_global.y[{i}]"), gy);
        c.num(format!("math.coord.to_local.x[{i}]"), lx);
        c.num(format!("math.coord.to_local.y[{i}]"), ly);
    }
    for (i, a) in angles().into_iter().take(17).enumerate() {
        let (gx, gy) = local_to_global(1.0e6, -3.0e5, -1.0e6, 1.0e6, a);
        c.num(format!("math.coord.far.x[{i}]"), gx);
        c.num(format!("math.coord.far.y[{i}]"), gy);
    }
    for (i, (a, b)) in [(PI, -PI), (ulps(PI, 1), -PI), (0.1, 6.5), (-3.0, 3.0)]
        .into_iter()
        .enumerate()
    {
        c.num(format!("math.angle.delta[{i}]"), delta_theta(a, b));
        c.num(format!("math.angle.normalize[{i}]"), normalize_angle(a - b));
    }
}

fn transforms(c: &mut Cases) {
    let all = angles();
    for (i, &a) in all.iter().enumerate() {
        let q = Quaternion::from_yaw(a);
        c.num(format!("math.quat.from_yaw.w[{i}]"), q.w);
        c.num(format!("math.quat.from_yaw.z[{i}]"), q.z);
        c.num(format!("math.quat.yaw[{i}]"), q.yaw());
    }
    let pitches = [0.0, 0.1, -0.1, 1.0, -1.0];
    let near = [-4, -1, 0, 1, 4];
    let edge = [FRAC_PI_2, -FRAC_PI_2]
        .into_iter()
        .flat_map(|p| near.into_iter().map(move |k| ulps(p, k)));
    for (i, pitch) in pitches.into_iter().chain(edge).enumerate() {
        let q = Quaternion::from_euler(0.3, pitch, -1.2);
        let (roll, pitch_back, yaw) = q.to_euler();
        c.num(format!("math.quat.euler.w[{i}]"), q.w);
        c.num(format!("math.quat.euler.x[{i}]"), q.x);
        c.num(format!("math.quat.euler.roll[{i}]"), roll);
        c.num(format!("math.quat.euler.pitch[{i}]"), pitch_back);
        c.num(format!("math.quat.euler.yaw[{i}]"), yaw);
    }
    let other = Transform3D::new(0.5, -1.5, 0.25, Quaternion::from_euler(0.2, -0.4, 0.9));
    for (i, &a) in all.iter().enumerate().step_by(3) {
        let t = Transform3D::from_2d(2.5, -1.0e3, a);
        let (x, y, yaw) = t.to_2d();
        let moved = t.compose(&other);
        let back = t.inverse();
        let (px, py, pz) = t.transform_point(1.0, 2.0, 3.0);
        c.num(format!("math.transform.to_2d.yaw[{i}]"), yaw);
        c.num(format!("math.transform.to_2d.x[{i}]"), x + y);
        c.num(
            format!("math.transform.compose.x[{i}]"),
            moved.translation[0],
        );
        c.num(
            format!("math.transform.compose.yaw[{i}]"),
            moved.rotation.yaw(),
        );
        c.num(
            format!("math.transform.inverse.x[{i}]"),
            back.translation[0],
        );
        c.num(
            format!("math.transform.inverse.y[{i}]"),
            back.translation[1],
        );
        c.num(format!("math.transform.point.x[{i}]"), px);
        c.num(format!("math.transform.point.y[{i}]"), py);
        c.num(format!("math.transform.point.z[{i}]"), pz);
    }
}

fn distances(c: &mut Cases) {
    let spans = [
        0.0, 1e-300, 1e-160, 3e-8, 0.5, 1.0, 12.5, 1e3, 1e6, 3.7e6, 1e150, 1e200,
    ];
    for (i, &d) in spans.iter().enumerate() {
        c.num(
            format!("math.distance.point[{i}]"),
            point_to_point(0.0, 0.0, d, -0.5 * d),
        );
        c.num(
            format!("math.distance.segment[{i}]"),
            point_to_segment(d, 0.25 * d, 0.0, 0.0, 3.0 * d, 0.5 * d),
        );
        let pose = Pose::new(d, -d, 0.0).distance_to(&Pose::new(0.3 * d, 0.1, 0.0));
        c.num(format!("world.pose.distance[{i}]"), pose);
    }
}

fn rectangles(c: &mut Cases) {
    for (i, a) in angles().into_iter().enumerate() {
        let rect = OrientedRect::in_frame(2.5, -1.5, a, -1.05, 1.05, -0.65, 0.65);
        let probe = OrientedRect::in_frame(4.4, -1.5, 0.0, -1.05, 1.05, -0.65, 0.65);
        c.num(format!("math.rect.cx[{i}]"), rect.cx);
        c.num(format!("math.rect.cy[{i}]"), rect.cy);
        c.num(
            format!("math.rect.distance[{i}]"),
            rect.distance_to(-3.0, 4.0),
        );
        c.flag(format!("math.rect.overlaps[{i}]"), rect.overlaps(&probe));
    }
    let rect = OrientedRect::in_frame(0.0, 0.0, 0.7, -1.0, 2.0, -0.5, 0.5);
    for (i, (x, y)) in rect.corners().into_iter().enumerate() {
        c.num(format!("math.rect.corner.x[{i}]"), x);
        c.num(format!("math.rect.corner.y[{i}]"), y);
    }
}

/// What a curve is, from every angle the kernel reads it by.
fn curve_facts(c: &mut Cases, name: &str, curve: &Nurbs) {
    let valid = curve.validate().is_ok();
    c.flag(format!("{name}.valid"), valid);
    if !valid {
        return;
    }
    let (u0, u1) = curve.domain();
    let mid = f64::midpoint(u0, u1);
    let at = curve.at(mid);
    let line = curve.polyline(0.005);
    let (mut sum_x, mut sum_y) = (0.0, 0.0);
    for s in &line {
        sum_x += s.x;
        sum_y += s.y;
    }
    let near = curve.project(3.1, 2.3);
    c.num(format!("{name}.length"), curve.length());
    c.num(format!("{name}.min_radius"), curve.min_radius());
    c.num(format!("{name}.heading.start"), curve.start_heading());
    c.num(format!("{name}.heading.end"), curve.end_heading());
    c.num(format!("{name}.mid.x"), at.x);
    c.num(format!("{name}.mid.y"), at.y);
    c.num(format!("{name}.mid.heading"), at.heading);
    c.num(format!("{name}.mid.curvature"), at.curvature);
    c.count(format!("{name}.polyline.len"), line.len());
    c.num(format!("{name}.polyline.x"), sum_x);
    c.num(format!("{name}.polyline.y"), sum_y);
    c.num(format!("{name}.project.s"), near.s);
    c.num(format!("{name}.project.offset"), near.offset);
    c.num(format!("{name}.project.heading"), near.heading);
    c.flag(
        format!("{name}.crosses_itself"),
        curve.crosses_itself(0.005),
    );
    c.num(format!("{name}.reversed.length"), curve.reversed().length());
}

fn curves(c: &mut Cases) {
    let headings = [
        0.0, 0.3, -0.3, 1.0, -1.0, FRAC_PI_2, -FRAC_PI_2, 2.5, -2.5, 3.0, 1e-4, 1e6,
    ];
    let ends = [[10.0, 0.0], [6.0, 8.0], [-4.0, 3.0]];
    for (i, h) in headings.into_iter().enumerate() {
        for (j, end) in ends.into_iter().enumerate() {
            let name = format!("math.nurbs.arc[{i}][{j}]");
            match Nurbs::arc([1.0, -2.0], h, end) {
                Some(curve) => {
                    c.flag(format!("{name}.some"), true);
                    curve_facts(c, &name, &curve);
                }
                None => c.flag(format!("{name}.some"), false),
            }
        }
    }
    for (i, (h0, h1)) in [
        (0.0, 0.0),
        (0.0, 1.0),
        (0.5, -0.5),
        (FRAC_PI_2, 2.0),
        (3.0, -3.0),
    ]
    .into_iter()
    .enumerate()
    {
        let joined = Nurbs::joining([0.0, 0.0], h0, [12.0, 5.0], h1);
        curve_facts(c, &format!("math.nurbs.joining[{i}]"), &joined);
        let blended = Nurbs::blend([0.0, 0.0], h0, [12.0, 5.0], h1, 3.0, 4.5);
        curve_facts(c, &format!("math.nurbs.blend[{i}]"), &blended);
    }
    for (i, (h_in, h_out)) in [
        (0.0, FRAC_PI_2),
        (0.0, -FRAC_PI_2),
        (0.4, 1.9),
        (-2.0, 2.5),
        (1.0, 1.2),
        (0.0, 3.0),
    ]
    .into_iter()
    .enumerate()
    {
        for (j, transition) in [0.0, 1.5].into_iter().enumerate() {
            let name = format!("math.nurbs.corner[{i}][{j}]");
            match Nurbs::rounded_corner([5.0, 2.0], h_in, h_out, 2.0, transition) {
                Some(corner) => {
                    c.flag(format!("{name}.some"), true);
                    c.num(format!("{name}.setback"), corner.setback);
                    curve_facts(c, &name, &corner.curve);
                }
                None => c.flag(format!("{name}.some"), false),
            }
        }
    }
    let wavy = Nurbs {
        degree: 3,
        knot_vector: vec![0.0, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0, 1.0],
        control_points: [
            (0.0, 0.0, 1.0),
            (3.0, 4.0, 1.0),
            (6.0, -4.0, 2.0),
            (9.0, 3.0, 0.5),
            (12.0, 0.0, 1.0),
        ]
        .into_iter()
        .map(|(x, y, weight)| ControlPoint { x, y, weight })
        .collect(),
    };
    curve_facts(c, "math.nurbs.wavy", &wavy);
    for (i, end) in [[11.0, 1.0], [12.0, 8.0], [-3.0, -2.0]]
        .into_iter()
        .enumerate()
    {
        if let Some(moved) = wavy.with_ends([0.5, 0.5], end) {
            curve_facts(c, &format!("math.nurbs.with_ends[{i}]"), &moved);
        }
    }
    let line = Nurbs::bendable_line([0.0, 0.0], [7.0, 24.0]);
    curve_facts(c, "math.nurbs.bendable_line", &line);
    // Cubics whose middle control points pull the curve into a loop, at four sizes.
    for (i, reach) in [2.0, 6.0, 10.0, 16.0].into_iter().enumerate() {
        let looped = Nurbs {
            degree: 3,
            knot_vector: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
            control_points: [
                [0.0, 0.0],
                [2.0 * reach, 10.0],
                [-reach, 10.0],
                [reach, 0.0],
            ]
            .into_iter()
            .map(|[x, y]| ControlPoint { x, y, weight: 1.0 })
            .collect(),
        };
        curve_facts(c, &format!("math.nurbs.loop[{i}]"), &looped);
    }
}

/// Where a curve builder switches on an angle that is nearly nothing.
fn curve_thresholds(c: &mut Cases) {
    let bent = |h: f64| Nurbs::arc([0.0, 0.0], h, [10.0, 0.0]).is_some_and(|k| k.degree == 2);
    c.scan_flip("math.nurbs.arc.lean", 0.0, 1e-6, |h| !bent(h));
    c.scan_flip("math.nurbs.arc.lean_negative", 0.0, 1e-6, |h| !bent(-h));
    let rounds = |turn: f64| Nurbs::rounded_corner([0.0, 0.0], 0.0, turn, 2.0, 0.0).is_some();
    c.scan_flip("math.nurbs.corner.slight", 0.0, 1e-6, |turn| !rounds(turn));
    c.scan_flip("math.nurbs.corner.reversal", PI - 1e-6, PI, rounds);
}

fn carrier() -> ModelOutline {
    ModelOutline {
        id: "carrier".to_owned(),
        length_m: 2.1,
        width_m: 1.3,
        side_margin_m: 0.3,
        front_margin_m: 0.3,
        turns_on_spot: true,
    }
}

fn small_model() -> ModelOutline {
    ModelOutline {
        id: "small".to_owned(),
        length_m: 0.8,
        width_m: 0.6,
        side_margin_m: 0.3,
        front_margin_m: 0.3,
        turns_on_spot: false,
    }
}

fn site(id: &str, x: f64, y: f64) -> SiteNode<'_> {
    SiteNode {
        id,
        x,
        y,
        stands: true,
        turns: true,
    }
}

fn site_link<'a>(from: &'a str, to: &'a str, curve: Option<&'a Nurbs>) -> SiteLink<'a> {
    SiteLink {
        from,
        to,
        curve,
        drive: LinkDrive::default(),
    }
}

#[allow(
    clippy::too_many_lines,
    reason = "a flat list of independent cases reads best in one place"
)]
fn interference(c: &mut Cases) {
    let both = [carrier(), small_model()];
    let one = [carrier()];
    let every = |_: usize, _: usize| true;
    for (i, (cos, sin)) in directions().into_iter().enumerate() {
        let (ox, oy) = (3.7, -1.9);
        let row = move |g: f64| {
            let b = (ox + g * cos, oy + g * sin);
            let nodes = [site("a", ox, oy), site("b", b.0, b.1)];
            let links = [site_link("a", "b", None)];
            interfering_pairs(&nodes, &links, &[carrier()], every)
        };
        c.scan_flip(&format!("world.pairs.row[{i}]"), 1.0, 5.0, |g| {
            !row(g).is_empty()
        });
        if let Some(pair) = row(2.3).first() {
            c.num(format!("world.pairs.row[{i}].distance"), pair.distance_m);
            c.count(format!("world.pairs.row[{i}].models"), pair.models.len());
        }

        let lanes = move |g: f64| {
            let (nx, ny) = (-sin, cos);
            let a2 = (ox + 10.0 * cos, oy + 10.0 * sin);
            let b1 = (ox + g * nx, oy + g * ny);
            let b2 = (b1.0 + 10.0 * cos, b1.1 + 10.0 * sin);
            let nodes = [
                site("a1", ox, oy),
                site("a2", a2.0, a2.1),
                site("b1", b1.0, b1.1),
                site("b2", b2.0, b2.1),
            ];
            let links = [site_link("a1", "a2", None), site_link("b1", "b2", None)];
            interfering_pairs(&nodes, &links, &[carrier()], every)
        };
        c.scan_flip(&format!("world.pairs.lanes[{i}]"), 0.5, 4.0, |g| {
            lanes(g).iter().any(|p| p.a == "a1" && p.b == "b1")
        });

        let corner = move |g: f64| {
            // In along the direction, out to its left, and a lane beside the corner.
            let (nx, ny) = (-sin, cos);
            let at = |along: f64, across: f64| {
                (
                    ox + along * cos + across * nx,
                    oy + along * sin + across * ny,
                )
            };
            let (a, d, s1, s2) = (at(-10.0, 0.0), at(0.0, 10.0), at(g, 0.0), at(g, 10.0));
            let nodes = [
                site("a", a.0, a.1),
                site("c", ox, oy),
                site("d", d.0, d.1),
                site("s1", s1.0, s1.1),
                site("s2", s2.0, s2.1),
            ];
            let links = [
                site_link("a", "c", None),
                site_link("c", "d", None),
                site_link("s1", "s2", None),
            ];
            interfering_pairs(&nodes, &links, &[carrier()], every)
        };
        c.scan_flip(&format!("world.pairs.corner[{i}]"), 1.0, 4.0, |g| {
            corner(g).iter().any(|p| p.a == "c" || p.b == "c")
        });

        let nodes = [
            site("p", ox, oy),
            site("q", ox + 4.0 * cos, oy + 4.0 * sin),
            site("r", ox - 1.9 * sin, oy + 1.9 * cos),
        ];
        let links = [site_link("p", "q", None), site_link("p", "r", None)];
        let mixed = interfering_pairs(&nodes, &links, &both, |m, l| m == 0 || l == 0);
        c.count(format!("world.pairs.mixed[{i}].len"), mixed.len());
        for (j, pair) in mixed.iter().enumerate() {
            c.num(
                format!("world.pairs.mixed[{i}][{j}].distance"),
                pair.distance_m,
            );
        }
    }

    // A straight lane and a node off it, and two lanes side by side.
    for (i, (cos, sin)) in directions().into_iter().enumerate() {
        let (ox, oy) = (-2.2, 5.1);
        let at = move |along: f64, across: f64| {
            (
                ox + along * cos - across * sin,
                oy + along * sin + across * cos,
            )
        };
        let beside = move |h: f64| {
            let (b, cc, d) = (at(10.0, 0.0), at(5.0, h), at(5.0, h + 20.0));
            let nodes = [
                site("a", ox, oy),
                site("b", b.0, b.1),
                site("c", cc.0, cc.1),
                site("d", d.0, d.1),
            ];
            let links = [site_link("a", "b", None), site_link("c", "d", None)];
            interfering_link_nodes(&nodes, &links, &[carrier()], every)
        };
        c.scan_flip(&format!("world.link_nodes.beside[{i}]"), 1.0, 6.0, |h| {
            !beside(h).is_empty()
        });
        if let Some(found) = beside(1.5).first() {
            for (j, (lo, hi)) in found.along_m.iter().enumerate() {
                c.num(format!("world.link_nodes.beside[{i}].along[{j}].lo"), *lo);
                c.num(format!("world.link_nodes.beside[{i}].along[{j}].hi"), *hi);
            }
        }

        let spans = move |g: f64| {
            let (a2, b1, b2) = (at(10.0, 0.0), at(0.0, g), at(10.0, g));
            let nodes = [
                site("a1", ox, oy),
                site("a2", a2.0, a2.1),
                site("b1", b1.0, b1.1),
                site("b2", b2.0, b2.1),
            ];
            let links = [site_link("a1", "a2", None), site_link("b1", "b2", None)];
            interfering_link_spans(&nodes, &links, &[carrier()], every)
        };
        c.scan_flip(&format!("world.link_spans.lanes[{i}]"), 0.5, 6.0, |g| {
            !spans(g).is_empty()
        });
        if let Some(found) = spans(1.0).first() {
            c.num(format!("world.link_spans.lanes[{i}].a.lo"), found.a_m.0);
            c.num(format!("world.link_spans.lanes[{i}].a.hi"), found.a_m.1);
            c.num(format!("world.link_spans.lanes[{i}].b.lo"), found.b_m.0);
            c.num(format!("world.link_spans.lanes[{i}].b.hi"), found.b_m.1);
        }
    }

    let Some(bend) = Nurbs::arc([0.0, 0.0], 0.0, [10.0, 10.0]) else {
        return;
    };
    let against = |r: f64| {
        let (cx, cy) = (r * 0.6, 10.0 - r * 0.8);
        let nodes = [
            site("a", 0.0, 0.0),
            site("b", 10.0, 10.0),
            site("c", cx, cy),
            site("d", cx + 30.0, cy),
        ];
        let links = [site_link("a", "b", Some(&bend)), site_link("c", "d", None)];
        (
            interfering_link_nodes(&nodes, &links, &one, every),
            interfering_link_spans(&nodes, &links, &one, every),
        )
    };
    c.scan_flip("world.link_nodes.bend", 10.0, 16.0, |r| {
        !against(r).0.is_empty()
    });
    c.scan_flip("world.link_spans.bend", 10.0, 16.0, |r| {
        !against(r).1.is_empty()
    });
    let (inside_nodes, inside_spans) = against(10.5);
    c.count("world.link_nodes.bend.inside", inside_nodes.len());
    c.count("world.link_spans.bend.inside", inside_spans.len());
    for (j, span) in inside_spans.iter().enumerate() {
        c.num(
            format!("world.link_spans.bend.inside[{j}].a.lo"),
            span.a_m.0,
        );
        c.num(
            format!("world.link_spans.bend.inside[{j}].a.hi"),
            span.a_m.1,
        );
    }
}

fn route_node(id: &str, x: f64, y: f64) -> RouteNode {
    RouteNode {
        id: id.to_owned(),
        label: None,
        position: Pose::new(x, y, 0.0),
        constraints: Vec::new(),
        service_point: false,
        wait_models: Vec::new(),
        arrival_radius: None,
        enabled: true,
    }
}

fn route_link(id: &str, from: &str, to: &str, curve: Option<Nurbs>) -> RouteLink {
    RouteLink {
        id: id.to_owned(),
        from: from.to_owned(),
        to: to.to_owned(),
        speed_limit: None,
        cost: None,
        drive: None,
        trajectory: curve,
        enabled: true,
    }
}

fn names(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|s| (*s).to_owned()).collect()
}

#[allow(
    clippy::too_many_lines,
    reason = "a flat list of independent cases reads best in one place"
)]
fn routing(c: &mut Cases) {
    let nodes = vec![
        route_node("N0", 0.0, 0.0),
        route_node("N1", 10.0, 0.0),
        route_node("N2", 10.0, 10.0),
        route_node("N3", 0.0, 10.0),
        route_node("N4", 20.0, 7.5),
        route_node("N5", 20.0, -2.0),
        route_node("N6", 1.0e6, 1.0e6),
        route_node("N7", 1.0e6, 1.0e6 + 25.0),
    ];
    let bend = Nurbs::arc([10.0, 0.0], 0.0, [20.0, 10.0]);
    let lane_change = Nurbs::joining([10.0, 10.0], 0.0, [20.0, 7.5], 0.0);
    let mut links = vec![
        route_link("L01", "N0", "N1", None),
        route_link("L12", "N1", "N2", None),
        route_link("L23", "N2", "N3", None),
        route_link("L30", "N3", "N0", None),
        route_link("L02", "N0", "N2", None),
        route_link("L24", "N2", "N4", Some(lane_change)),
        route_link("L15", "N1", "N5", None),
        route_link("L54", "N5", "N4", None),
        route_link("L67", "N6", "N7", None),
    ];
    if let Some(bend) = bend {
        links.push(route_link("L14", "N1", "N4", Some(bend)));
    }
    let graph = RouteGraph::from_nodes_and_links(nodes, &links);

    for link in &links {
        if let Some(shape) = graph.shape(&link.from, &link.to) {
            let id = &link.id;
            c.num(format!("world.route.shape.{id}.length"), shape.length);
            c.count(format!("world.route.shape.{id}.points"), shape.points.len());
            let (gap, along) = shape.place(7.3, 4.1);
            c.num(format!("world.route.shape.{id}.gap"), gap);
            c.num(format!("world.route.shape.{id}.along"), along);
            c.num(
                format!("world.route.shape.{id}.distance"),
                shape.distance_to(7.3, 4.1),
            );
            let ahead = shape.ahead_of(7.3, 4.1);
            c.count(format!("world.route.shape.{id}.ahead"), ahead.len());
        }
    }

    let travel = TravelTime::from_millis(1500, 800, 600);
    let busy = Congestion::default();
    for (from, goal) in [("N0", "N4"), ("N5", "N3"), ("N0", "N2"), ("N3", "N4")] {
        if let Ok(path) = graph.shortest_path(from, goal) {
            c.num(
                format!("world.route.shortest.{from}.{goal}"),
                path.total_cost,
            );
            c.count(
                format!("world.route.shortest.{from}.{goal}.len"),
                path.node_ids.len(),
            );
        }
        if let Ok(path) = graph.quickest_path_avoiding(from, goal, &[], &[], &travel, &busy) {
            c.num(
                format!("world.route.quickest.{from}.{goal}"),
                path.total_cost,
            );
            c.count(
                format!("world.route.quickest.{from}.{goal}.len"),
                path.node_ids.len(),
            );
        }
    }
    if let Ok(path) = graph.quickest_path_arriving(("N0", "N1"), "N3", &[], &[], &travel, &busy) {
        c.num("world.route.arriving.N3", path.total_cost);
    }
    for (i, route) in [
        names(&["N0", "N1", "N2", "N3", "N0"]),
        names(&["N0", "N1", "N4", "N5"]),
        names(&["N3", "N2", "N4"]),
    ]
    .iter()
    .enumerate()
    {
        c.num(
            format!("world.route.time_along[{i}]"),
            graph.time_along(route, &travel).unwrap_or(-1.0),
        );
        c.num(
            format!("world.route.corners_along[{i}]"),
            graph.corners_along(route, &travel).unwrap_or(-1.0),
        );
    }
    let (times, _) = graph.times_to_with_links("N4", &[], &[], &travel, &busy);
    let mut times: Vec<_> = times.into_iter().collect();
    times.sort_by(|a, b| a.0.cmp(&b.0));
    for (id, secs) in times {
        c.num(format!("world.route.times_to.N4.{id}"), secs);
    }

    // A turn a little over or under what a robot drives straight through.
    let turns = |off: f64| {
        graph
            .time_to_set_off(("N0", "N1"), off, &travel)
            .is_some_and(|secs| secs > 0.0)
    };
    c.scan_flip("world.route.set_off.straight_on", 0.0, 0.2, |off| {
        !turns(off)
    });
    c.scan_flip(
        "world.route.set_off.straight_on_negative",
        0.0,
        0.2,
        |off| !turns(-off),
    );
    for (i, a) in angles().into_iter().take(40).enumerate() {
        for (j, way) in [("N0", "N1"), ("N1", "N2"), ("N0", "N2"), ("N1", "N4")]
            .into_iter()
            .enumerate()
        {
            c.num(
                format!("world.route.set_off[{i}][{j}]"),
                graph.time_to_set_off(way, a, &travel).unwrap_or(-1.0),
            );
        }
    }

    // A robot standing on a link, facing within the tolerance or just outside.
    let exits = |x: f64, y: f64, theta: f64, tolerance: f64| match graph
        .departure(x, y, theta, 0.5, tolerance, true)
    {
        Some(Departure::OnLink(ends)) => ends,
        _ => Vec::new(),
    };
    for (i, tolerance) in [0.2, 1.0, 3.0].into_iter().enumerate() {
        c.scan_flip(
            &format!("world.route.departure.tolerance[{i}]"),
            0.0,
            PI,
            |t| !exits(5.0, 0.0, t, tolerance).is_empty(),
        );
        c.scan_flip(
            &format!("world.route.departure.tolerance_negative[{i}]"),
            0.0,
            PI,
            |t| !exits(5.0, 0.0, -t, tolerance).is_empty(),
        );
    }
    for (i, a) in angles().into_iter().take(40).enumerate() {
        let ends = exits(6.0, 0.3, a, 0.8);
        c.count(format!("world.route.departure.slope[{i}].len"), ends.len());
        for (j, end) in ends.iter().enumerate() {
            c.num(
                format!("world.route.departure.slope[{i}][{j}].left"),
                end.left,
            );
        }
    }
    for (i, (x, y)) in [
        (14.0, 3.0),
        (17.0, 5.5),
        (10.5, 9.7),
        (1.0e6 + 0.3, 1.0e6 + 12.0),
    ]
    .into_iter()
    .enumerate()
    {
        let ends = exits(x, y, 0.4, 1.2);
        c.count(format!("world.route.departure.spot[{i}].len"), ends.len());
        for (j, end) in ends.iter().enumerate() {
            c.num(
                format!("world.route.departure.spot[{i}][{j}].left"),
                end.left,
            );
        }
    }

    let zone = Polygon::new(vec![[3.0, -1.0], [8.0, -1.0], [8.0, 6.0], [3.0, 6.0]]);
    if let Some(shape) = graph.shape("N1", "N4") {
        c.num(
            "world.polygon.entry_along_path",
            zone.entry_along_path(&shape.points).unwrap_or(-1.0),
        );
    }
    c.num(
        "world.polygon.entry_along",
        zone.entry_along([0.0, 0.0], [10.0, 5.0]).unwrap_or(-1.0),
    );
}

fn motion(c: &mut Cases) {
    let load = |length_mm: f64, width_mm: f64| LoadLimits {
        payload: "crate".to_owned(),
        weight_kg: Some(10.0),
        length_mm: Some(length_mm),
        width_mm: Some(width_mm),
        height_mm: Some(1000.0),
        ..LoadLimits::default()
    };
    let robot = RobotModelLimits {
        hardware: Axes {
            speed_mps: Some(2.0),
            accel_mps2: Some(1.0),
            decel_mps2: Some(1.0),
            angular_accel_radps2: Some(5.0),
            lateral_accel_mps2: Some(2.0),
            jerk_mps3: Some(3.0),
            lateral_jerk_mps3: Some(3.0),
        },
        support_width_mm: Some(600.0),
        deck_height_mm: Some(300.0),
        body_cog_height_mm: Some(200.0),
        body_mass_kg: Some(120.0),
        max_payload_kg: Some(50.0),
        ..RobotModelLimits::default()
    };
    let sizes = [
        (300.0, 100.0),
        (1.0, 1.0),
        (1.0e-3, 2.0e-3),
        (1.0e3, 1.0),
        (4.0e3, 3.0e3),
        (1.0e6, 1.0e6),
        (1.0e9, 7.0),
        (123.456, 78.9),
    ];
    for (i, (length, width)) in sizes.into_iter().enumerate() {
        let name = format!("motion.limits[{i}]");
        let carried = Carried::Loads(vec![load(length, width)]);
        match probe_motion::drive_limits::drive_limits(&robot, &carried) {
            Ok(limits) => {
                c.flag(format!("{name}.ok"), true);
                for axis in Axis::ALL {
                    let limit = limits.axes.get(axis).as_ref();
                    c.num(
                        format!("{name}.{}", axis.name()),
                        limit.map_or(-1.0, |l| l.value),
                    );
                    c.flag(
                        format!("{name}.{}.hardware", axis.name()),
                        limit.is_some_and(|l| l.source == Source::Hardware),
                    );
                }
            }
            Err(_) => c.flag(format!("{name}.ok"), false),
        }
    }

    // The load's reach decides whether the hardware limit or the load's holds:
    // find the hardware limit at which the load's corner takes over.
    c.scan_flip("motion.limits.angular_tie", 1.0, 6.0, |angular| {
        let mut tied = robot.clone();
        // Without a body mass nothing scales the hardware limit first.
        tied.body_mass_kg = None;
        tied.hardware.angular_accel_radps2 = Some(angular);
        let carried = Carried::Loads(vec![load(300.0, 100.0)]);
        probe_motion::drive_limits::drive_limits(&tied, &carried).is_ok_and(|limits| {
            limits
                .axes
                .angular_accel_radps2
                .is_some_and(|l| l.source == Source::Hardware)
        })
    });
}

/// A robot whose fields reach further ahead than to its sides.
fn long_reach() -> ModelOutline {
    ModelOutline {
        id: "long_reach".to_owned(),
        front_margin_m: 0.9,
        ..carrier()
    }
}

fn drive_of(
    orientation_type: OrientationType,
    orientation: f64,
    rotation_allowed: bool,
) -> LinkDrive {
    LinkDrive {
        orientation,
        orientation_type,
        rotation_allowed,
        precise: false,
    }
}

/// How a link may be driven other than facing along it.
fn drives() -> Vec<(&'static str, LinkDrive)> {
    use OrientationType::{Global, Tangential};
    vec![
        ("slight", drive_of(Tangential, 0.05, true)),
        ("side", drive_of(Tangential, FRAC_PI_2, true)),
        ("back", drive_of(Tangential, PI, true)),
        ("skew", drive_of(Tangential, 0.7, true)),
        ("global", drive_of(Global, 0.7, true)),
        ("global_negative", drive_of(Global, -2.4, true)),
        ("no_turn", drive_of(Tangential, 1.0, false)),
    ]
}

/// The stretches `reached` names, as their count and sums.
fn record_nodes(c: &mut Cases, tag: &str, reached: &[crate::interference::LinkNodePair]) {
    let (mut n, mut lo, mut hi) = (0_usize, 0.0, 0.0);
    for (a, b) in reached.iter().flat_map(|pair| pair.along_m.iter()) {
        n += 1;
        lo += a;
        hi += b;
    }
    c.count(format!("{tag}.link_nodes.stretches"), n);
    c.num(format!("{tag}.link_nodes.lo"), lo);
    c.num(format!("{tag}.link_nodes.hi"), hi);
}

/// The link pairs `spans` names, as sums of their stretches.
fn record_spans(c: &mut Cases, tag: &str, spans: &[crate::interference::LinkSpanPair]) {
    let mut sums = [0.0_f64; 4];
    for pair in spans {
        sums[0] += pair.a_m.0;
        sums[1] += pair.a_m.1;
        sums[2] += pair.b_m.0;
        sums[3] += pair.b_m.1;
    }
    for (k, sum) in sums.into_iter().enumerate() {
        c.num(format!("{tag}.link_spans.sum[{k}]"), sum);
    }
}

/// Interference where a link is not driven facing along it, and robots whose
/// fields reach further ahead or that cannot turn on the spot.
#[allow(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    reason = "a flat list of independent cases reads best in one place"
)]
fn interference_drives(c: &mut Cases) {
    let models = [carrier(), long_reach(), small_model()];
    let every = |_: usize, _: usize| true;
    for (i, (cos, sin)) in directions().into_iter().enumerate().take(6) {
        let (ox, oy) = (1.3, 2.7);
        let at = move |along: f64, across: f64| {
            (
                ox + along * cos - across * sin,
                oy + along * sin + across * cos,
            )
        };
        for (name, drive) in drives() {
            let (q, r, s, t, u, p2) = (
                at(6.0, 0.0),
                at(6.0, 5.0),
                at(8.5, 1.0),
                at(2.0, -2.2),
                at(2.0, -8.0),
                at(0.0, 0.4),
            );
            let nodes = [
                site("p", ox, oy),
                site("q", q.0, q.1),
                site("r", r.0, r.1),
                site("s", s.0, s.1),
                site("t", t.0, t.1),
                site("u", u.0, u.1),
                site("p2", p2.0, p2.1),
            ];
            let mut first = site_link("p", "q", None);
            first.drive = drive;
            let mut second = site_link("p2", "q", None);
            second.drive = drive;
            let links = [
                first,
                second,
                site_link("q", "r", None),
                site_link("q", "s", None),
                site_link("t", "u", None),
            ];
            let tag = format!("world.drive.{name}[{i}]");
            let pairs = interfering_pairs(&nodes, &links, &models, every);
            c.count(format!("{tag}.pairs"), pairs.len());
            for (k, pair) in pairs.iter().enumerate() {
                c.num(format!("{tag}.pairs[{k}].distance"), pair.distance_m);
                c.count(format!("{tag}.pairs[{k}].models"), pair.models.len());
                c.flag(
                    format!("{tag}.pairs[{k}].turns"),
                    pair.turns.0 || pair.turns.1,
                );
            }
            let reached = interfering_link_nodes(&nodes, &links, &models, every);
            c.count(format!("{tag}.link_nodes"), reached.len());
            record_nodes(c, &tag, &reached);
            let spans = interfering_link_spans(&nodes, &links, &models, every);
            c.count(format!("{tag}.link_spans"), spans.len());
            record_spans(c, &tag, &spans);
        }
    }

    // The same drives along a curve.
    if let Some(bend) = Nurbs::arc([0.0, 0.0], 0.0, [10.0, 10.0]) {
        for (name, drive) in drives() {
            let nodes = [
                site("a", 0.0, 0.0),
                site("b", 10.0, 10.0),
                site("c", 11.5, 8.0),
                site("d", 11.5, 20.0),
            ];
            let mut curved = site_link("a", "b", Some(&bend));
            curved.drive = drive;
            let links = [curved, site_link("c", "d", None)];
            let tag = format!("world.drive.bend.{name}");
            let pairs = interfering_pairs(&nodes, &links, &models, every);
            c.count(format!("{tag}.pairs"), pairs.len());
            let reached = interfering_link_nodes(&nodes, &links, &models, every);
            c.count(format!("{tag}.link_nodes"), reached.len());
            record_nodes(c, &tag, &reached);
            let spans = interfering_link_spans(&nodes, &links, &models, every);
            c.count(format!("{tag}.link_spans"), spans.len());
            record_spans(c, &tag, &spans);
        }
    }

    // A heading a little more or less than the 5 degrees at which a robot turns
    // on the spot, and at which a body is read as facing along its way.
    for (i, (cos, sin)) in directions().into_iter().enumerate() {
        let (ox, oy) = (-1.1, 0.9);
        let at = move |along: f64, across: f64| {
            (
                ox + along * cos - across * sin,
                oy + along * sin + across * cos,
            )
        };
        let turning = move |o: f64| {
            let (b, c2, s1, s2) = (at(-8.0, 0.0), at(8.0, 0.0), at(0.0, 2.0), at(10.0, 2.0));
            let nodes = [
                site("a", b.0, b.1),
                site("b", ox, oy),
                site("c", c2.0, c2.1),
                site("s1", s1.0, s1.1),
                site("s2", s2.0, s2.1),
            ];
            let mut out = site_link("b", "c", None);
            out.drive = drive_of(OrientationType::Tangential, o, true);
            let links = [site_link("a", "b", None), out, site_link("s1", "s2", None)];
            interfering_pairs(&nodes, &links, &[carrier()], every)
                .iter()
                .any(|p| p.a == "b" || p.b == "b")
        };
        c.scan_flip(&format!("world.drive.turning[{i}]"), 0.0, 0.5, |o| {
            !turning(o)
        });

        // Read as one piece, all of so short a link meets the node ahead of it; read pose by
        // pose, only its end does.
        let facing = move |o: f64| {
            let (b, n1, n2) = (at(0.5, 0.0), at(2.35, 1.5), at(2.35, 21.5));
            let nodes = [
                site("a", ox, oy),
                site("b", b.0, b.1),
                site("c", n1.0, n1.1),
                site("d", n2.0, n2.1),
            ];
            let mut along = site_link("a", "b", None);
            along.drive = drive_of(OrientationType::Tangential, o, true);
            let links = [along, site_link("c", "d", None)];
            let reached = interfering_link_nodes(&nodes, &links, &[carrier()], every);
            let whole = |pair: &crate::interference::LinkNodePair| {
                pair.along_m[0].1 - pair.along_m[0].0 > 0.45
            };
            reached.first().is_some_and(whole)
        };
        c.scan_flip(&format!("world.drive.facing[{i}]"), 0.0, 0.5, facing);
    }
}

/// Links with a drive, a speed limit or a cost of their own, and searches with
/// something in the way.
#[allow(
    clippy::too_many_lines,
    reason = "a flat list of independent cases reads best in one place"
)]
fn routing_drives(c: &mut Cases) {
    use OrientationType::{Global, Tangential};
    let nodes = vec![
        route_node("M0", 0.0, 0.0),
        route_node("M1", 10.0, 0.0),
        route_node("M2", 10.0, 10.0),
        route_node("M3", 0.0, 10.0),
        route_node("M4", 20.0, 5.0),
    ];
    let arc = Nurbs::arc([10.0, 0.0], 0.0, [20.0, 5.0]);
    let join = Nurbs::joining([10.0, 10.0], 0.3, [20.0, 5.0], -0.4);
    let with = |mut link: RouteLink, drive: LinkDrive, speed: Option<f64>, cost: Option<f64>| {
        link.drive = Some(drive);
        link.speed_limit = speed;
        link.cost = cost;
        link
    };
    let mut links = vec![
        with(
            route_link("A01", "M0", "M1", None),
            drive_of(Tangential, 0.3, true),
            Some(0.8),
            None,
        ),
        with(
            route_link("A12", "M1", "M2", None),
            drive_of(Global, 1.0, true),
            Some(1.2),
            None,
        ),
        with(
            route_link("A23", "M2", "M3", None),
            drive_of(Tangential, PI, true),
            None,
            None,
        ),
        with(
            route_link("A30", "M3", "M0", None),
            drive_of(Global, -2.0, true),
            Some(0.0),
            None,
        ),
        with(
            route_link("A02", "M0", "M2", None),
            drive_of(Tangential, 0.0, true),
            Some(2.0),
            Some(11.0),
        ),
        with(
            route_link("A24", "M2", "M4", Some(join)),
            drive_of(Global, 0.0, false),
            None,
            None,
        ),
    ];
    if let Some(arc) = arc {
        links.push(with(
            route_link("A14", "M1", "M4", Some(arc)),
            drive_of(Tangential, 0.5, true),
            Some(1.5),
            None,
        ));
    }
    let graph = RouteGraph::from_nodes_and_links(nodes, &links);
    let busy = Congestion {
        nodes: [("M2".to_owned(), 3.5), ("M4".to_owned(), 1.25)]
            .into_iter()
            .collect(),
        links: [("A12".to_owned(), 2.0), ("A14".to_owned(), 0.75)]
            .into_iter()
            .collect(),
    };
    let quick = TravelTime::from_millis(600, 2500, 1800);
    let fast = TravelTime::from_millis(1500, 800, 600);

    for (k, travel) in [quick, fast].iter().enumerate() {
        for (from, goal) in [("M0", "M4"), ("M3", "M4"), ("M1", "M3"), ("M0", "M2")] {
            let tag = format!("world.drive_route.quickest[{k}].{from}.{goal}");
            if let Ok(path) = graph.quickest_path_avoiding(from, goal, &[], &[], travel, &busy) {
                c.num(format!("{tag}.busy"), path.total_cost);
                c.count(format!("{tag}.busy.len"), path.node_ids.len());
            }
            let idle = Congestion::default();
            if let Ok(path) = graph.quickest_path_avoiding(from, goal, &[], &[], travel, &idle) {
                c.num(format!("{tag}.idle"), path.total_cost);
            }
        }
        if let Ok(path) = graph.quickest_path_arriving(("M0", "M1"), "M3", &[], &[], travel, &busy)
        {
            c.num(format!("world.drive_route.arriving[{k}]"), path.total_cost);
        }
        for (i, route) in [
            names(&["M0", "M1", "M2", "M3", "M0"]),
            names(&["M0", "M1", "M4"]),
            names(&["M3", "M0", "M2", "M4"]),
        ]
        .iter()
        .enumerate()
        {
            c.num(
                format!("world.drive_route.time_along[{k}][{i}]"),
                graph.time_along(route, travel).unwrap_or(-1.0),
            );
            c.num(
                format!("world.drive_route.corners_along[{k}][{i}]"),
                graph.corners_along(route, travel).unwrap_or(-1.0),
            );
        }
        let (times, legs) = graph.times_to_with_links("M4", &[], &[], travel, &busy);
        let mut times: Vec<_> = times.into_iter().collect();
        times.sort_by(|a, b| a.0.cmp(&b.0));
        for (id, secs) in times {
            c.num(format!("world.drive_route.times_to[{k}].{id}"), secs);
        }
        for (j, way) in [("M0", "M1"), ("M1", "M2"), ("M2", "M3"), ("M1", "M4")]
            .into_iter()
            .enumerate()
        {
            c.num(
                format!("world.drive_route.from_link[{k}][{j}]"),
                graph
                    .time_from_link(&legs, way, 3.0, travel, &busy)
                    .unwrap_or(-1.0),
            );
            c.num(
                format!("world.drive_route.far_end[{k}][{j}]"),
                graph
                    .time_to_far_end(way, 3.0, travel, &busy)
                    .unwrap_or(-1.0),
            );
            for (f, facing) in [0.0, 0.3, 1.0, PI, -2.0, 2.9].into_iter().enumerate() {
                c.num(
                    format!("world.drive_route.set_off[{k}][{j}][{f}]"),
                    graph.time_to_set_off(way, facing, travel).unwrap_or(-1.0),
                );
            }
        }
    }
    for (from, goal) in [("M0", "M4"), ("M3", "M1")] {
        if let Ok(path) = graph.shortest_path(from, goal) {
            c.num(
                format!("world.drive_route.shortest.{from}.{goal}"),
                path.total_cost,
            );
        }
    }

    // A robot standing on those links, with each way of reading its facing.
    // Each point is tried facing as its link says and turned away from it by
    // steps that fall inside and outside the tolerance.
    let mut stands = vec![
        (5.0, 0.0, 0.3),
        (10.0, 5.0, 1.0),
        (5.0, 10.0, TAU),
        (0.0, 5.0, -2.0),
    ];
    if let Some(arc) = Nurbs::arc([10.0, 0.0], 0.0, [20.0, 5.0]) {
        let (u0, u1) = arc.domain();
        let mid = arc.at(f64::midpoint(u0, u1));
        stands.push((mid.x, mid.y, mid.heading + 0.5));
    }
    for (i, (x, y, facing)) in stands.into_iter().enumerate() {
        for (j, follows) in [true, false].into_iter().enumerate() {
            for (k, turn) in [0.0, 0.3, -0.3, 0.7, 1.5, PI].into_iter().enumerate() {
                let tag = format!("world.drive_route.departure[{i}][{j}][{k}]");
                match graph.departure(x, y, facing + turn, 0.5, 0.8, follows) {
                    Some(Departure::OnLink(ends)) => {
                        c.count(format!("{tag}.len"), ends.len());
                        for (e, end) in ends.iter().enumerate() {
                            c.num(format!("{tag}[{e}].left"), end.left);
                        }
                    }
                    Some(Departure::AtNode(_)) => c.flag(format!("{tag}.at_node"), true),
                    None => c.flag(format!("{tag}.none"), true),
                }
            }
        }
    }
}

/// Curves whose curvature the kernel narrows down until its budget runs out,
/// or its depth: control points that almost stop the curve.
fn stalling_curves(c: &mut Cases) {
    let cubic = |p: [[f64; 2]; 4], w: [f64; 4]| Nurbs {
        degree: 3,
        knot_vector: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        control_points: p
            .iter()
            .zip(w)
            .map(|(q, weight)| ControlPoint {
                x: q[0],
                y: q[1],
                weight,
            })
            .collect(),
    };
    let curves = [
        cubic(
            [[2.0, 6.0], [2.0, 2.0], [2.0, 6.0], [6.0, 6.0]],
            [0.01, 0.01, 1.0, 100.0],
        ),
        cubic(
            [[4.0, 4.0], [4.0, 4.0], [8.0, 6.0], [6.0, 2.0]],
            [0.01, 100.0, 10.0, 100.0],
        ),
        cubic(
            [[6.0, 6.0], [6.0, 6.0], [4.0, 6.0], [6.0, 2.0]],
            [1.0, 100.0, 0.01, 0.01],
        ),
        cubic(
            [[0.0, 0.0], [0.0, 0.0], [9.0, 4.0], [12.0, 0.0]],
            [1.0, 1.0, 1.0, 1.0],
        ),
        cubic(
            [[0.0, 0.0], [10.0, 0.0], [10.0, 0.01], [0.0, 0.01]],
            [1.0; 4],
        ),
    ];
    for (i, curve) in curves.iter().enumerate() {
        let name = format!("math.nurbs.stalling[{i}]");
        let valid = curve.validate().is_ok();
        c.flag(format!("{name}.valid"), valid);
        if valid {
            c.num(format!("{name}.min_radius"), curve.min_radius());
            let (u0, u1) = curve.domain();
            c.num(
                format!("{name}.curvature"),
                curve.max_curvature_between(u0, f64::midpoint(u0, u1)),
            );
            c.num(format!("{name}.length"), curve.length());
        }
    }
}
