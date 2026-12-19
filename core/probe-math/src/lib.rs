//! Geometry and math utilities for Probe.
//!
//! Pure functions: no I/O, no state, no allocations where possible.

pub mod angle;
pub mod coord;
pub mod distance;
pub mod epsilon;
pub mod float;
pub mod geometry;
pub mod nurbs;
pub mod transform;

pub use angle::{delta_theta, normalize_angle};
pub use coord::{global_to_local, local_to_global};
pub use distance::{point_to_point, point_to_segment};
pub use epsilon::{
    ANGLE_EPSILON, LENGTH_EPSILON, SQUARED_LENGTH_EPSILON, ZERO_DENOMINATOR_EPSILON,
};
pub use geometry::OrientedRect;
pub use transform::{Quaternion, Transform3D};
