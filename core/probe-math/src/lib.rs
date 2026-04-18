//! Geometry and math utilities for Probe.
//!
//! Pure functions — no I/O, no state, no allocations where possible.
//! Shared by `probe-robot`, `probe-world`, navigation, and localization.

pub mod angle;
pub mod coord;
pub mod distance;
pub mod epsilon;
pub mod geometry;
pub mod odometry;
pub mod transform;

pub use angle::{normalize_angle, normalize_angle_positive, delta_theta, bearing_angle};
pub use coord::{global_to_local, local_to_global};
pub use distance::{point_to_point, point_to_line, point_to_segment};
pub use epsilon::{
    ANGLE_EPSILON, LENGTH_EPSILON, SQUARED_LENGTH_EPSILON, ZERO_DENOMINATOR_EPSILON,
};
pub use geometry::{
    circle_line_intersections, circle_circle_intersections, circumscribed_circle,
};
#[allow(deprecated)]
pub use odometry::differentiate_exact;
pub use odometry::{find_optimal_icc, inverse_odometry_exact};
pub use transform::{Quaternion, Transform3D};
