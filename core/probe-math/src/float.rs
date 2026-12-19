//! Transcendental functions computed by the pure-Rust `libm` crate.
//!
//! The standard `f64` methods call the platform math library (MSVC CRT, glibc,
//! or the WASM build's own), which can differ in the last bit; these wrappers
//! give every target the same bits. See ADR-112.

/// Sine of `x` (radians).
#[inline]
#[must_use]
pub fn sin(x: f64) -> f64 {
    libm::sin(x)
}

/// Cosine of `x` (radians).
#[inline]
#[must_use]
pub fn cos(x: f64) -> f64 {
    libm::cos(x)
}

/// Sine and cosine of `x` (radians), as `(sin, cos)`.
#[inline]
#[must_use]
pub fn sin_cos(x: f64) -> (f64, f64) {
    libm::sincos(x)
}

/// Tangent of `x` (radians).
#[inline]
#[must_use]
pub fn tan(x: f64) -> f64 {
    libm::tan(x)
}

/// Arcsine of `x`, in radians.
#[inline]
#[must_use]
pub fn asin(x: f64) -> f64 {
    libm::asin(x)
}

/// Four-quadrant arctangent of `y / x`, in radians.
#[inline]
#[must_use]
pub fn atan2(y: f64, x: f64) -> f64 {
    libm::atan2(y, x)
}

/// Length of the hypotenuse of a right triangle with legs `x` and `y`.
#[inline]
#[must_use]
pub fn hypot(x: f64, y: f64) -> f64 {
    libm::hypot(x, y)
}

/// `x` raised to the real power `y`.
#[inline]
#[must_use]
pub fn powf(x: f64, y: f64) -> f64 {
    libm::pow(x, y)
}

/// `x` raised to the integer power `n`, by repeated multiplication in a fixed
/// order. The standard `powi` leaves the order to the backend, which differs
/// between native and WASM builds.
#[must_use]
pub fn powi(x: f64, n: i32) -> f64 {
    let product = (0..n.unsigned_abs()).fold(1.0, |acc, _| acc * x);
    if n < 0 { 1.0 / product } else { product }
}
