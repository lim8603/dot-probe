//! Numerical tolerance constants shared across `probe-math`.
//!
//! Keeping every threshold here makes it auditable which tolerance applies
//! to which quantity.
//!
//! All values are chosen for `f64` double precision. At metre / radian
//! scales, a difference of `1e-9` is roughly a nanometre / nanoradian,
//! far below any physical measurement in the AGV/AMR domain.
//!
//! | constant                   | order | meaning                                                       |
//! |----------------------------|-------|---------------------------------------------------------------|
//! | [`LENGTH_EPSILON`]         | 1e-9  | Two length-dimensioned values are "equal".                    |
//! | [`ANGLE_EPSILON`]          | 1e-9  | Two angle-dimensioned values are "equal".                     |
//! | [`ZERO_DENOMINATOR_EPSILON`] | 1e-12 | A divisor is too close to zero to use without singular check. |
//! | [`SQUARED_LENGTH_EPSILON`] | 1e-30 | A squared length is effectively zero (avoids sqrt NaN).       |
//!
//! Callers that need a looser tolerance (e.g., test assertions at a
//! specific scale) should define their own local constant; these are
//! the library's *strict* defaults.

/// Length-scale equality threshold (≈ 1 nanometre at metre scale).
pub const LENGTH_EPSILON: f64 = 1e-9;

/// Angle-scale equality threshold (≈ 1 nanoradian).
pub const ANGLE_EPSILON: f64 = 1e-9;

/// Divisor magnitude below which we must treat a denominator as
/// singular rather than dividing (would produce `±Inf`).
pub const ZERO_DENOMINATOR_EPSILON: f64 = 1e-12;

/// Squared-length magnitude below which `sqrt` would amplify noise into
/// a meaningful value — treat the underlying length as zero.
pub const SQUARED_LENGTH_EPSILON: f64 = 1e-30;

#[cfg(test)]
mod tests {
    use super::*;

    // `const _: () = assert!(..)` would check the ordering at compile time,
    // but clippy rejects plain `assert!` on constant expressions, so the
    // check runs as an ordinary test.
    #[test]
    fn constants_have_expected_relative_ordering() {
        let a = SQUARED_LENGTH_EPSILON;
        let b = ZERO_DENOMINATOR_EPSILON;
        let c = LENGTH_EPSILON;
        let d = ANGLE_EPSILON;
        assert!(
            a < b,
            "SQUARED_LENGTH_EPSILON ({a}) >= ZERO_DENOMINATOR_EPSILON ({b})"
        );
        assert!(
            b < c,
            "ZERO_DENOMINATOR_EPSILON ({b}) >= LENGTH_EPSILON ({c})"
        );
        assert!(
            (c - d).abs() < f64::EPSILON,
            "LENGTH_EPSILON != ANGLE_EPSILON"
        );
    }

    #[test]
    fn constants_are_finite_and_positive() {
        for v in [
            LENGTH_EPSILON,
            ANGLE_EPSILON,
            ZERO_DENOMINATOR_EPSILON,
            SQUARED_LENGTH_EPSILON,
        ] {
            assert!(v.is_finite(), "{v} is not finite");
            assert!(v > 0.0, "{v} is not positive");
        }
    }
}
