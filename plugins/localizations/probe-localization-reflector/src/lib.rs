//! Localization algorithm implementations for Probe.
//!
//! Contains `LocalizationPort` implementations extracted per ADR-006.
//!
//! # Crate contents
//!
//! - [`ReflectorLocalization`] — reflector-based triangulation (TASK-035)
//! - [`LocalizationFusion`] — multi-source priority selection framework (TASK-036)
//! - [`pose_solver`] — SVD rigid-body registration + HDOP

pub mod fusion;
pub mod pose_solver;
pub mod reflector;
pub mod reflector_detector;
pub mod reflector_matcher;
pub mod reflector_types;

pub use fusion::{FusionConfig, FusionPolicy, LocalizationFusion, SourceDiagnostic};
pub use pose_solver::{compute_hdop, judge_quality, solve_pose, solve_pose_robust};
pub use reflector::ReflectorLocalization;
pub use reflector_detector::detect_reflectors;
pub use reflector_matcher::{match_by_position, match_by_triangle};
pub use reflector_types::{
    DetectedReflector, Landmark, LocState, MatchedPair, ReflectorConfig,
    ReflectorLocalizationResult, ReflectorMap, ReflectorType,
};
