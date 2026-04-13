//! Signal filtering utilities for Probe.
//!
//! # Structure
//!
//! - [`scalar`] — Scalar smoothing filters ([`ScalarFilter`] trait + [`Ewma`], [`Lwma`])
//! - [`pose`] — 2-D pose filter composing scalar filters with circular angle averaging

pub mod pose;
pub mod scalar;

pub use pose::PoseFilter;
pub use scalar::{Ewma, Lwma, ScalarFilter};
