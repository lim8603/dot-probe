//! Localization algorithm implementations for Probe.
//!
//! Contains `LocalizationPort` implementations extracted per ADR-006.
//!
//! # Crate contents
//!
//! - [`ReflectorLocalization`] — reflector-based triangulation (TASK-035)
//! - [`LocalizationFusion`] — multi-source priority selection framework (TASK-036)
//! - [`pose_solver`] — SVD rigid-body registration + HDOP

pub mod reflector_types;
pub mod pose_solver;
pub mod reflector_detector;
pub mod reflector_matcher;
pub mod reflector;
pub mod fusion;

pub use reflector_types::{
    ReflectorConfig, ReflectorMap, ReflectorType, Landmark,
    DetectedReflector, MatchedPair, ReflectorLocalizationResult,
    LocState,
};
pub use pose_solver::{solve_pose, solve_pose_robust, compute_hdop, judge_quality};
pub use reflector_detector::detect_reflectors;
pub use reflector_matcher::{match_by_triangle, match_by_position};
pub use reflector::ReflectorLocalization;
pub use fusion::{LocalizationFusion, FusionConfig, FusionPolicy, SourceDiagnostic};
