//! `ReflectorLocalization` — `LocalizationPort` implementation using reflector
//! triangulation.
//!
//! # Pipeline per cycle
//!
//! ```text
//! LaserScan2D → detect → match → solve_pose → HDOP → PoseQuality
//! ```
//!
//! While tracking, matching is position-based around the last pose and falls
//! back to triangle matching when it finds fewer than `min_match_count`
//! reflectors; otherwise it is triangle matching. A cycle that yields no pose
//! reports the odometry pose as `Lost`, and `accuracy` is the RMS residual (m)
//! when at least three reflectors matched.

use probe_device::ScanData;
use probe_localization::{
    LocalizationError, LocalizationEstimate, LocalizationInput, LocalizationPort, PoseQuality,
};
use probe_math::coord::local_to_global;
use probe_robot::Pose;

use crate::pose_solver::{compute_hdop, judge_quality, solve_pose_robust};
use crate::reflector_detector::detect_reflectors;
use crate::reflector_matcher::{match_by_position, match_by_triangle};
use crate::reflector_types::{
    LocState, ReflectorConfig, ReflectorLocalizationResult, ReflectorMap,
};

/// Reflector-based localization using reflector matching and closed-form pose estimation.
pub struct ReflectorLocalization {
    config: ReflectorConfig,
    map: ReflectorMap,
    state: LocState,
    last_pose: Pose,
    estimate: LocalizationEstimate,
    /// Cached detailed result for diagnostics/visualization.
    last_detailed: ReflectorLocalizationResult,
}

impl ReflectorLocalization {
    /// Creates a localization instance in the `Init` phase.
    #[must_use]
    pub fn new(config: ReflectorConfig, map: ReflectorMap) -> Self {
        Self {
            config,
            map,
            state: LocState::Init,
            last_pose: Pose::ORIGIN,
            estimate: LocalizationEstimate {
                pose: Pose::ORIGIN,
                quality: PoseQuality::Lost,
                accuracy: None,
                timestamp_ms: 0,
            },
            last_detailed: ReflectorLocalizationResult {
                pose: Pose::ORIGIN,
                quality: PoseQuality::Lost,
                matched_count: 0,
                hdop: f64::INFINITY,
                matched_pairs: Vec::new(),
            },
        }
    }

    /// Current state machine phase.
    #[must_use]
    pub fn state(&self) -> LocState {
        self.state
    }

    /// Latest detailed result (for diagnostics/visualization).
    #[must_use]
    pub fn last_result(&self) -> &ReflectorLocalizationResult {
        &self.last_detailed
    }

    /// Scanner pose in map frame (applies scanner offset to robot pose).
    fn scanner_pose(&self) -> (f64, f64, f64) {
        let (ox, oy, ot) = self.config.scanner_offset;
        let (sx, sy) = local_to_global(
            ox,
            oy,
            self.last_pose.x,
            self.last_pose.y,
            self.last_pose.theta,
        );
        (sx, sy, self.last_pose.theta + ot)
    }
}

impl LocalizationPort for ReflectorLocalization {
    fn name(&self) -> &'static str {
        "ReflectorLocalization"
    }

    fn interval_ms(&self) -> u64 {
        self.config.interval_ms
    }

    fn update(&mut self, input: &LocalizationInput) -> Result<(), LocalizationError> {
        // 1. Without a 2D scan this algorithm cannot run at all (distinct from
        // "ran but Lost"). Per the port contract the previous output stays
        // valid on error: the estimate is left untouched, timestamp included,
        // so a frozen pose stays detectably stale to downstream consumers.
        let Some(ScanData::Scan2D(scan)) = &input.scan else {
            return Err(LocalizationError::MissingInput { what: "2D scan" });
        };

        // 2. Detect reflectors
        let detected = detect_reflectors(scan, &self.config);
        if detected.is_empty() {
            self.estimate = LocalizationEstimate {
                pose: input.odometry_pose,
                quality: PoseQuality::Lost,
                accuracy: None,
                timestamp_ms: input.timestamp_ms,
            };
            // Keep last_pose in sync with odometry so position-based matching
            // can search the right area when tracking resumes.
            self.last_pose = input.odometry_pose;
            if self.state == LocState::Tracking {
                self.state = LocState::Lost;
            }
            return Ok(());
        }

        // 3. Match detected reflectors to map landmarks
        let matches = if self.state == LocState::Tracking {
            // Try fast position-based matching first
            let (sx, sy, st) = self.scanner_pose();
            let pos_matches = match_by_position(&detected, &self.map, sx, sy, st, &self.config);
            if pos_matches.len() >= self.config.min_match_count as usize {
                pos_matches
            } else {
                // Fallback to triangle matching
                match_by_triangle(&detected, &self.map, &self.config)
            }
        } else {
            match_by_triangle(&detected, &self.map, &self.config)
        };

        // 4. Solve pose (needs at least 2 matches).
        let solved = if matches.len() >= 2 {
            solve_pose_robust(&matches, &self.config)
        } else {
            None
        };

        if let Some(pose) = solved {
            // 5. Compute quality
            let landmark_positions: Vec<(f64, f64)> =
                matches.iter().map(|m| m.landmark_pos).collect();
            let hdop = compute_hdop(&pose, &landmark_positions);
            let quality = judge_quality(matches.len(), hdop, &self.config);

            let accuracy = if matches.len() >= 3 {
                let residuals = crate::pose_solver::compute_residuals(&matches, &pose);
                // The residual count equals matches.len() (typically under
                // 100), exact in f64.
                #[allow(clippy::cast_precision_loss)]
                let rms =
                    (residuals.iter().map(|r| r * r).sum::<f64>() / residuals.len() as f64).sqrt();
                Some(rms)
            } else {
                None
            };

            self.last_detailed = ReflectorLocalizationResult {
                pose,
                quality,
                matched_count: matches.len(),
                hdop,
                matched_pairs: matches,
            };

            self.estimate = LocalizationEstimate {
                pose,
                quality,
                accuracy,
                timestamp_ms: input.timestamp_ms,
            };

            self.last_pose = pose;
            self.state = if quality == PoseQuality::Lost {
                LocState::Lost
            } else {
                LocState::Tracking
            };
            return Ok(());
        }

        // Fallback: use odometry
        self.estimate = LocalizationEstimate {
            pose: input.odometry_pose,
            quality: PoseQuality::Lost,
            accuracy: None,
            timestamp_ms: input.timestamp_ms,
        };
        // Keep last_pose in sync with odometry for tracking recovery
        self.last_pose = input.odometry_pose;
        if self.state == LocState::Tracking {
            self.state = LocState::Lost;
        }
        Ok(())
    }

    fn output(&self) -> LocalizationEstimate {
        self.estimate
    }

    fn reset(&mut self, pose: Pose) {
        self.state = LocState::Init;
        self.last_pose = pose;
        self.estimate = LocalizationEstimate {
            pose,
            quality: PoseQuality::Lost,
            accuracy: None,
            timestamp_ms: 0,
        };
        self.last_detailed = ReflectorLocalizationResult {
            pose,
            quality: PoseQuality::Lost,
            matched_count: 0,
            hdop: f64::INFINITY,
            matched_pairs: Vec::new(),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reflector_types::{Landmark, ReflectorType};
    use probe_device::{LaserScan2D, ScanData};
    use std::f64::consts::PI;

    fn test_map() -> ReflectorMap {
        ReflectorMap::new(vec![
            Landmark {
                id: 1,
                x: 5.0,
                y: 0.0,
                reflector_type: ReflectorType::Flat,
            },
            Landmark {
                id: 2,
                x: 0.0,
                y: 5.0,
                reflector_type: ReflectorType::Flat,
            },
            Landmark {
                id: 3,
                x: -5.0,
                y: 0.0,
                reflector_type: ReflectorType::Flat,
            },
            Landmark {
                id: 4,
                x: 0.0,
                y: -5.0,
                reflector_type: ReflectorType::Flat,
            },
        ])
    }

    // Test fixture: `n = 360` is a constant and `(angle - angle_min) /
    // angle_inc` is bounded by the scan range (non-negative after `.round()`).
    #[allow(dead_code)]
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    fn scan_with_reflectors_at(positions: &[(f64, f64)]) -> LaserScan2D {
        let n = 360;
        let mut ranges = vec![20.0; n];
        let mut intensities = vec![0.0; n];
        let angle_min = -PI;
        let angle_inc = 2.0 * PI / n as f64;

        for &(rx, ry) in positions {
            let angle = ry.atan2(rx);
            let dist = (rx * rx + ry * ry).sqrt();
            // Find the closest scan index
            let idx = ((angle - angle_min) / angle_inc).round() as usize;
            if idx < n {
                // Place reflector: 5 consecutive hits
                for offset in 0..5 {
                    let i = (idx + offset).min(n - 1);
                    ranges[i] = dist;
                    intensities[i] = 1000.0;
                }
            }
        }

        LaserScan2D {
            angle_min,
            angle_max: PI,
            angle_increment: angle_inc,
            range_min: 0.05,
            range_max: 30.0,
            scan_time_ms: 50.0,
            timestamp_ms: 0,
            safety_status: None,
            ranges,
            intensities: Some(intensities),
        }
    }

    #[test]
    fn new_starts_in_init() {
        let loc = ReflectorLocalization::new(ReflectorConfig::default(), test_map());
        assert_eq!(loc.state(), LocState::Init);
        assert_eq!(loc.output().quality, PoseQuality::Lost);
    }

    #[test]
    fn reset_returns_to_init() {
        let mut loc = ReflectorLocalization::new(ReflectorConfig::default(), test_map());
        loc.state = LocState::Tracking;
        loc.reset(Pose::new(1.0, 2.0, 0.5));
        assert_eq!(loc.state(), LocState::Init);
        assert_eq!(loc.output().pose, Pose::new(1.0, 2.0, 0.5));
    }

    #[test]
    fn no_scan_stays_lost() {
        let mut loc = ReflectorLocalization::new(ReflectorConfig::default(), test_map());
        let input = LocalizationInput {
            odometry_pose: Pose::new(1.0, 2.0, 0.0),
            scan: None,
            scan_health: None,
            imu: None,
            imu_health: None,
            timestamp_ms: 100,
        };
        // No scan is a reported failure, and per the port contract the previous
        // output stays untouched, timestamp included, so a frozen pose stays
        // detectably stale.
        let before = loc.output();
        assert_eq!(
            loc.update(&input),
            Err(LocalizationError::MissingInput { what: "2D scan" })
        );
        assert_eq!(loc.output(), before);
        assert_eq!(loc.output().quality, PoseQuality::Lost);
    }

    #[test]
    fn empty_scan_stays_lost() {
        let mut loc = ReflectorLocalization::new(ReflectorConfig::default(), test_map());
        let scan = LaserScan2D {
            angle_min: -PI,
            angle_max: PI,
            angle_increment: 2.0 * PI / 359.0,
            range_min: 0.05,
            range_max: 30.0,
            scan_time_ms: 50.0,
            timestamp_ms: 0,
            safety_status: None,
            ranges: vec![10.0; 360],
            intensities: Some(vec![0.0; 360]), // no reflectors
        };
        let input = LocalizationInput {
            odometry_pose: Pose::ORIGIN,
            scan: Some(ScanData::Scan2D(scan)),
            scan_health: None,
            imu: None,
            imu_health: None,
            timestamp_ms: 200,
        };
        loc.update(&input).expect("empty scan still runs the cycle");
        assert_eq!(loc.output().quality, PoseQuality::Lost);
    }

    #[test]
    fn name_and_interval() {
        let loc = ReflectorLocalization::new(ReflectorConfig::default(), test_map());
        assert_eq!(loc.name(), "ReflectorLocalization");
        assert_eq!(loc.interval_ms(), 50);
    }

    #[test]
    fn trait_object_safe() {
        let loc: Box<dyn LocalizationPort> = Box::new(ReflectorLocalization::new(
            ReflectorConfig::default(),
            test_map(),
        ));
        assert_eq!(loc.name(), "ReflectorLocalization");
    }
}
