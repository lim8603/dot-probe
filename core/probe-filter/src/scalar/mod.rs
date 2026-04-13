//! Scalar smoothing filters.
//!
//! All filters implement [`ScalarFilter`], making them interchangeable
//! in composite filters like [`PoseFilter`](crate::PoseFilter).

mod ewma;
mod lwma;

pub use ewma::Ewma;
pub use lwma::Lwma;

/// A stateful scalar smoother.
///
/// Implementations consume raw `f64` measurements one at a time and
/// return a smoothed estimate.  The trait is intentionally minimal so
/// that composite filters (e.g. [`PoseFilter`](crate::PoseFilter)) can
/// accept any implementation via generics.
pub trait ScalarFilter: Send + Sync {
    /// Feed a new raw measurement and return the smoothed value.
    fn update(&mut self, value: f64) -> f64;

    /// Current smoothed value without feeding new data.
    /// Returns `None` before the first [`update`](ScalarFilter::update).
    fn value(&self) -> Option<f64>;

    /// Reset internal state.  Next [`update`](ScalarFilter::update) behaves
    /// as if it were the first call.
    fn reset(&mut self);
}
