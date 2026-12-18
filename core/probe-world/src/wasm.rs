//! WASM bindings for `probe-world`.
//!
//! Activated by the `wasm` feature flag. Exposes the curve kernel a link's
//! shape is judged by and the drive-limit kernel to JavaScript via
//! `wasm-bindgen` + `serde-wasm-bindgen`, so the console draws and measures a
//! curve as the server and the robot do. See ADR-096.

// JS-facing FFI layer — pedantic Rust-doc and #[must_use] rules don't apply.
#![allow(
    clippy::missing_errors_doc,
    clippy::must_use_candidate,
    clippy::redundant_closure_for_method_calls
)]

use wasm_bindgen::prelude::*;

use crate::nurbs::Nurbs;

/// A link's curve as the console holds it (the overlay's `trajectory` object).
fn curve_from(trajectory: JsValue) -> Result<Nurbs, JsError> {
    serde_wasm_bindgen::from_value(trajectory).map_err(|e| JsError::new(&e.to_string()))
}

/// A link's curve, checked as the server's save checks it.
fn checked_curve(trajectory: JsValue) -> Result<Nurbs, JsError> {
    let curve = curve_from(trajectory)?;
    curve.validate().map_err(|e| JsError::new(&e.to_string()))?;
    Ok(curve)
}

/// A link's curve as a polyline that strays from it by at most `tolerance_m`,
/// flat `[x0, y0, x1, y1, …]` in metres from start to end. Throws the rule the
/// curve breaks when it is not one a link may have.
#[wasm_bindgen(js_name = "curvePolyline")]
pub fn curve_polyline(trajectory: JsValue, tolerance_m: f64) -> Result<Vec<f64>, JsError> {
    let curve = checked_curve(trajectory)?;
    Ok(curve
        .polyline(tolerance_m)
        .iter()
        .flat_map(|s| [s.x, s.y])
        .collect())
}

/// What the link card shows of a curve.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct CurveFacts {
    /// Metres.
    length: f64,
    /// Metres; `None` for a curve that does not bend.
    min_radius: Option<f64>,
}

/// A link's curve length and tightest radius, `{ length, minRadius }` in
/// metres, `minRadius` null where it does not bend. Throws the rule the curve
/// breaks when it is not one a link may have.
#[wasm_bindgen(js_name = "curveFacts")]
pub fn curve_facts(trajectory: JsValue) -> Result<JsValue, JsError> {
    let curve = checked_curve(trajectory)?;
    let radius = curve.min_radius();
    let facts = CurveFacts {
        length: curve.length(),
        min_radius: radius.is_finite().then_some(radius),
    };
    serde_wasm_bindgen::to_value(&facts).map_err(|e| JsError::new(&e.to_string()))
}

/// The curve moved, turned and scaled as one onto new ends: what a link's
/// curve does when a node it joins moves. `undefined` when either pair of ends
/// is one point. The curve is not checked: one already off its nodes follows
/// all the same, and the save says what is wrong with it.
#[wasm_bindgen(js_name = "curveWithEnds")]
pub fn curve_with_ends(
    trajectory: JsValue,
    from_x: f64,
    from_y: f64,
    to_x: f64,
    to_y: f64,
) -> Result<JsValue, JsError> {
    let curve = curve_from(trajectory)?;
    match curve.with_ends([from_x, from_y], [to_x, to_y]) {
        Some(moved) => {
            serde_wasm_bindgen::to_value(&moved).map_err(|e| JsError::new(&e.to_string()))
        }
        None => Ok(JsValue::UNDEFINED),
    }
}

/// The headings a link's curve leaves its start and arrives at its end with,
/// `{ start, end }` in radians. Throws the rule the curve breaks when it is
/// not one a link may have.
#[wasm_bindgen(js_name = "curveHeadings")]
pub fn curve_headings(trajectory: JsValue) -> Result<JsValue, JsError> {
    let curve = checked_curve(trajectory)?;
    serde_wasm_bindgen::to_value(&CurveHeadings {
        start: curve.start_heading(),
        end: curve.end_heading(),
    })
    .map_err(|e| JsError::new(&e.to_string()))
}

#[derive(serde::Serialize)]
struct CurveHeadings {
    start: f64,
    end: f64,
}

/// The same curve driven the other way: the shape of a link's reverse twin.
#[wasm_bindgen(js_name = "curveReversed")]
pub fn curve_reversed(trajectory: JsValue) -> Result<JsValue, JsError> {
    let curve = curve_from(trajectory)?;
    serde_wasm_bindgen::to_value(&curve.reversed()).map_err(|e| JsError::new(&e.to_string()))
}

/// The straight line from `from` to `to` as a cubic whose two inner control
/// points can be moved: a straight link made ready to bend freely.
#[wasm_bindgen(js_name = "curveBendableLine")]
pub fn curve_bendable_line(
    from_x: f64,
    from_y: f64,
    to_x: f64,
    to_y: f64,
) -> Result<JsValue, JsError> {
    let curve = Nurbs::bendable_line([from_x, from_y], [to_x, to_y]);
    serde_wasm_bindgen::to_value(&curve).map_err(|e| JsError::new(&e.to_string()))
}

/// The curve that joins `from`, heading `start_heading`, to `to`, heading
/// `end_heading`, straight at both ends: a lane change between parallel lanes.
#[wasm_bindgen(js_name = "curveJoining")]
pub fn curve_joining(
    from_x: f64,
    from_y: f64,
    start_heading: f64,
    to_x: f64,
    to_y: f64,
    end_heading: f64,
) -> Result<JsValue, JsError> {
    let curve = Nurbs::joining([from_x, from_y], start_heading, [to_x, to_y], end_heading);
    serde_wasm_bindgen::to_value(&curve).map_err(|e| JsError::new(&e.to_string()))
}

/// A corner rounded off: the curve from where a link arriving at `corner`
/// heading `heading_in` is set back, to where the link leaving it heading
/// `heading_out` is, bending no tighter than `radius`, with `transition`
/// metres at each end over which its curvature grows from zero (0 = an exact
/// arc). `{ trajectory, setback }`, the setback in metres from the corner along
/// each link; `undefined` when the links do not turn or turn back.
#[wasm_bindgen(js_name = "curveRoundedCorner")]
pub fn curve_rounded_corner(
    corner_x: f64,
    corner_y: f64,
    heading_in: f64,
    heading_out: f64,
    radius: f64,
    transition: f64,
) -> Result<JsValue, JsError> {
    let Some(rounded) = Nurbs::rounded_corner(
        [corner_x, corner_y],
        heading_in,
        heading_out,
        radius,
        transition,
    ) else {
        return Ok(JsValue::UNDEFINED);
    };
    serde_wasm_bindgen::to_value(&RoundedCornerOut {
        trajectory: rounded.curve,
        setback: rounded.setback,
    })
    .map_err(|e| JsError::new(&e.to_string()))
}

#[derive(serde::Serialize)]
struct RoundedCornerOut {
    trajectory: Nurbs,
    setback: f64,
}

/// The limits a robot model drives by carrying `carried`, each axis with the
/// source that set it — the numbers the robot itself works out. Throws where a
/// declared value is not a limit, mass or band. See ADR-099.
#[wasm_bindgen(js_name = "driveLimits")]
pub fn drive_limits(robot: &JsValue, carried: &JsValue) -> Result<JsValue, JsError> {
    let robot: probe_motion::drive_limits::RobotModelLimits = from_json(robot)?;
    let carried: probe_motion::drive_limits::Carried = from_json(carried)?;
    let limits = probe_motion::drive_limits::drive_limits(&robot, &carried)
        .map_err(|e| JsError::new(&e.to_string()))?;
    serde_wasm_bindgen::to_value(&limits).map_err(|e| JsError::new(&e.to_string()))
}

/// Reads `value` through JSON text rather than `serde_wasm_bindgen`, which looks
/// up only the fields a struct knows and so lets a misspelt key through that the
/// robot and the server refuse. A `NaN` becomes `null` on the way.
fn from_json<T: serde::de::DeserializeOwned>(value: &JsValue) -> Result<T, JsError> {
    let text = js_sys::JSON::stringify(value)
        .map_err(|_| JsError::new("value cannot be written as JSON"))?;
    serde_json::from_str(&String::from(text)).map_err(|e| JsError::new(&e.to_string()))
}
