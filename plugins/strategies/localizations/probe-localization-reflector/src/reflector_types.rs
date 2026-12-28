//! Data types and configuration for reflector-based localization.

use probe_localization::PoseQuality;
use probe_robot::Pose;

// ── Reflector map ────────────────────────────────────────────────────

/// Reflector physical type.
///
/// Carried on the map only: the detector groups high-intensity beams the same
/// way for both types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReflectorType {
    /// Flat (planar) reflector.
    Flat,
    /// Cylindrical reflector.
    Cylindrical,
}

/// A registered landmark (reflector) on the map.
#[derive(Debug, Clone)]
pub struct Landmark {
    pub id: u32,
    pub x: f64,
    pub y: f64,
    pub reflector_type: ReflectorType,
}

/// Pre-built reflector map with pairwise distance cache for matching acceleration.
#[derive(Debug, Clone)]
pub struct ReflectorMap {
    landmarks: Vec<Landmark>,
    /// `pairwise[i][j]` = Euclidean distance between landmark i and landmark j.
    /// Symmetric; both halves are filled so the matching loop can index either
    /// way.
    pairwise: Vec<Vec<f64>>,
}

impl ReflectorMap {
    /// Builds a map from a list of landmarks and caches their pairwise distances.
    #[must_use]
    pub fn new(landmarks: Vec<Landmark>) -> Self {
        let n = landmarks.len();
        let mut pairwise = vec![vec![0.0; n]; n];
        for i in 0..n {
            for j in (i + 1)..n {
                let dx = landmarks[i].x - landmarks[j].x;
                let dy = landmarks[i].y - landmarks[j].y;
                let d = (dx * dx + dy * dy).sqrt();
                pairwise[i][j] = d;
                pairwise[j][i] = d;
            }
        }
        Self {
            landmarks,
            pairwise,
        }
    }

    /// Number of landmarks.
    #[must_use]
    pub fn len(&self) -> usize {
        self.landmarks.len()
    }

    /// Whether the map is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.landmarks.is_empty()
    }

    /// Returns the landmark at `idx`.
    ///
    /// # Panics
    ///
    /// Panics if `idx >= self.len()`.
    #[must_use]
    pub fn get(&self, idx: usize) -> &Landmark {
        &self.landmarks[idx]
    }

    /// All landmarks.
    #[must_use]
    pub fn landmarks(&self) -> &[Landmark] {
        &self.landmarks
    }

    /// Pairwise distance between two landmarks (by index).
    ///
    /// # Panics
    ///
    /// Panics if either index is out of bounds.
    #[must_use]
    pub fn distance(&self, i: usize, j: usize) -> f64 {
        self.pairwise[i][j]
    }

    /// Returns the indices of landmarks within `radius` of `(x, y)` (tests only).
    #[cfg(test)]
    #[must_use]
    pub(crate) fn within_radius(&self, x: f64, y: f64, radius: f64) -> Vec<usize> {
        let r2 = radius * radius;
        self.landmarks
            .iter()
            .enumerate()
            .filter(|(_, lm)| {
                let dx = lm.x - x;
                let dy = lm.y - y;
                dx * dx + dy * dy <= r2
            })
            .map(|(i, _)| i)
            .collect()
    }
}

// ── Detected reflector ───────────────────────────────────────────────

/// A reflector detected from a single laser scan, in scanner-relative frame.
#[derive(Debug, Clone)]
pub struct DetectedReflector {
    /// X coordinate in scanner frame (meters).
    pub x: f64,
    /// Y coordinate in scanner frame (meters).
    pub y: f64,
    /// Euclidean distance from scanner (meters).
    pub distance: f64,
    /// Bearing angle from scanner forward axis (radians).
    pub angle: f64,
    /// Average reflected intensity.
    pub intensity: f64,
    /// Number of laser hits on this reflector.
    pub hit_count: u32,
}

// ── Matching result ──────────────────────────────────────────────────

/// A matched pair: detected reflector ↔ map landmark.
#[derive(Debug, Clone)]
pub struct MatchedPair {
    /// Index into the detected reflector list.
    pub detected_idx: usize,
    /// Landmark ID from the map.
    pub landmark_id: u32,
    /// Landmark position in map frame (meters).
    pub landmark_pos: (f64, f64),
    /// Detected reflector position in scanner frame (meters).
    pub detected_pos: (f64, f64),
}

// ── Localization result ──────────────────────────────────────────────

/// Full result from one localization cycle.
#[derive(Debug, Clone)]
pub struct ReflectorLocalizationResult {
    /// Robot pose in map frame (the scanner offset already undone).
    pub pose: Pose,
    pub quality: PoseQuality,
    pub matched_count: usize,
    pub hdop: f64,
    pub matched_pairs: Vec<MatchedPair>,
}

// ── Configuration ────────────────────────────────────────────────────

/// All tunable parameters for reflector-based localization.
///
/// Every tuning threshold of the pipeline is a parameter here with a default;
/// the constants left in the algorithm are numerical guards.
#[derive(Debug, Clone)]
pub struct ReflectorConfig {
    // ── Detection ──
    /// Minimum number of laser hits to accept a reflector.
    pub min_hit_count: u32,
    /// Intensity a beam needs to count as a reflector hit; consecutive hits
    /// form one reflector candidate.
    pub min_intensity: f64,
    /// Minimum gap between distinct reflectors (meters). Closer ones are merged.
    pub min_reflector_gap: f64,
    /// Apply low-pass filter to range data before detection.
    pub low_pass_filter: bool,

    // ── Matching ──
    /// Maximum allowed distance error for triangle side matching (meters).
    pub max_distance_error: f64,
    /// Maximum allowed angle error for triangle matching (radians).
    pub max_angle_error: f64,
    /// Minimum matched reflectors required for a valid pose.
    pub min_match_count: u32,
    /// Maximum matched reflectors used for pose computation.
    pub n_closest: usize,
    /// Radius for position-based matching in tracking mode (meters).
    pub match_radius: f64,
    /// Distance hash bucket resolution for triangle matching (meters).
    pub distance_bucket_size: f64,

    // ── Quality ──
    /// HDOP below this → `PoseQuality::Tracking`.
    pub dop_tracking_threshold: f64,
    /// HDOP below this → `PoseQuality::Degraded` (above → `Lost`).
    pub dop_degraded_threshold: f64,
    /// Maximum per-match residual to keep (meters). Outliers above this are removed.
    pub max_residual: f64,

    // ── Motion compensation ──
    /// Scan-time motion compensation switch. Not read by the pipeline yet.
    pub motion_compensation: bool,

    // ── Timing ──
    /// Localization update interval in milliseconds.
    pub interval_ms: u64,

    // ── Scanner geometry ──
    /// Scanner mounting offset from robot center: (x m, y m, theta rad).
    pub scanner_offset: (f64, f64, f64),
}

impl Default for ReflectorConfig {
    fn default() -> Self {
        Self {
            // Detection
            min_hit_count: 3,
            min_intensity: 500.0,
            min_reflector_gap: 0.1,
            low_pass_filter: true,
            // Matching
            max_distance_error: 0.3,
            max_angle_error: 0.035, // ~2 degrees
            min_match_count: 3,
            n_closest: 10,
            match_radius: 0.5,
            distance_bucket_size: 0.1,
            // Quality
            dop_tracking_threshold: 5.0,
            dop_degraded_threshold: 15.0,
            max_residual: 0.15,
            // Motion compensation
            motion_compensation: true,
            // Timing
            interval_ms: 50,
            // Scanner
            scanner_offset: (0.0, 0.0, 0.0),
        }
    }
}

// ── Internal state ───────────────────────────────────────────────────

/// Localization state machine phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocState {
    /// Waiting for first successful position fix.
    Init,
    /// Normal tracking — position-based matching preferred.
    Tracking,
    /// Position lost — fall back to triangle matching.
    Lost,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reflector_map_pairwise_distances() {
        let map = ReflectorMap::new(vec![
            Landmark {
                id: 1,
                x: 0.0,
                y: 0.0,
                reflector_type: ReflectorType::Flat,
            },
            Landmark {
                id: 2,
                x: 3.0,
                y: 0.0,
                reflector_type: ReflectorType::Flat,
            },
            Landmark {
                id: 3,
                x: 0.0,
                y: 4.0,
                reflector_type: ReflectorType::Cylindrical,
            },
        ]);
        assert_eq!(map.len(), 3);
        assert!((map.distance(0, 1) - 3.0).abs() < 1e-10);
        assert!((map.distance(0, 2) - 4.0).abs() < 1e-10);
        assert!((map.distance(1, 2) - 5.0).abs() < 1e-10);
        // Symmetric
        assert!((map.distance(1, 0) - 3.0).abs() < 1e-10);
    }

    #[test]
    fn reflector_map_within_radius() {
        let map = ReflectorMap::new(vec![
            Landmark {
                id: 1,
                x: 0.0,
                y: 0.0,
                reflector_type: ReflectorType::Flat,
            },
            Landmark {
                id: 2,
                x: 1.0,
                y: 0.0,
                reflector_type: ReflectorType::Flat,
            },
            Landmark {
                id: 3,
                x: 10.0,
                y: 10.0,
                reflector_type: ReflectorType::Flat,
            },
        ]);
        let nearby = map.within_radius(0.5, 0.0, 1.5);
        assert_eq!(nearby.len(), 2);
        assert!(nearby.contains(&0));
        assert!(nearby.contains(&1));
    }

    #[test]
    fn reflector_map_empty() {
        let map = ReflectorMap::new(vec![]);
        assert!(map.is_empty());
        assert_eq!(map.len(), 0);
    }

    #[test]
    fn default_config_values() {
        let cfg = ReflectorConfig::default();
        assert_eq!(cfg.min_hit_count, 3);
        assert_eq!(cfg.min_match_count, 3);
        assert!((cfg.max_angle_error - 0.035).abs() < 1e-10);
        assert!(cfg.motion_compensation);
    }
}
