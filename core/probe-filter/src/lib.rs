//! Signal filtering utilities for Probe.
//!
//! # Structure
//!
//! - [`scalar`] — Scalar smoothing filters ([`ScalarFilter`] trait + [`Ewma`], [`Lwma`])
//! - [`pose`] — 2-D pose filter composing scalar filters with circular angle averaging
//! - [`debounce`] — Debounce filter requiring N consecutive identical readings

pub mod debounce;
pub mod pose;
pub mod scalar;

pub use debounce::Debounce;
pub use pose::PoseFilter;
pub use scalar::{Ewma, Lwma, ScalarFilter};
