//! Reflector-to-landmark matching.
//!
//! Two matching modes:
//! - **Triangle matching** (initialization / recovery): geometry only, no prior
//!   pose needed; a distance hash plus voting over congruent triangles.
//! - **Position-based matching** (tracking): nearest neighbor around the known
//!   pose.

use std::collections::HashMap;

use probe_math::coord::global_to_local;

use crate::reflector_types::{DetectedReflector, MatchedPair, ReflectorConfig, ReflectorMap};

// ── Triangle matching ────────────────────────────────────────────────

/// Matches detected reflectors to map landmarks using triangle geometry.
///
/// Algorithm (distance-hash accelerated):
/// 1. Build a hash map: landmark pair distance (bucketed) → list of `(li, lj)`
///    with `li < lj`.
/// 2. For each pair of detected reflectors, look up landmark pairs within
///    `max_distance_error` over the buckets that tolerance spans, trying each
///    pair in both orientations.
/// 3. For each candidate pair, try every third detected reflector against
///    every third landmark, with a side-length pre-filter before full triangle
///    validation.
/// 4. Each validated triangle adds one vote to each of its three
///    `(detected, landmark)` correspondences.
/// 5. Assign the best-voted landmark to each detected reflector.
///
/// Complexity: O(R³ × B × L) for R detected reflectors, L landmarks and B
/// landmark pairs inside the tolerance window (B ≪ L²).
///
/// Returns an empty list for fewer than three detected reflectors or landmarks.
#[must_use]
// `d_ik` / `d_jk` are the usual triangle side names.
#[allow(clippy::similar_names)]
pub fn match_by_triangle(
    detected: &[DetectedReflector],
    map: &ReflectorMap,
    config: &ReflectorConfig,
) -> Vec<MatchedPair> {
    let r = detected.len();
    let l = map.len();
    if r < 3 || l < 3 {
        return Vec::new();
    }

    // Vote table: votes[detected_idx][landmark_idx]
    let mut votes = vec![vec![0u32; l]; r];

    let dist_tol = config.max_distance_error;
    let angle_tol = config.max_angle_error;

    // 1. Distance hash over landmark pairs.
    let dist_hash = distance_hash(map, config.distance_bucket_size);

    // Pre-compute detected pairwise distances
    let mut det_dist = vec![vec![0.0f64; r]; r];
    for i in 0..r {
        for j in (i + 1)..r {
            let d = dist_2d(detected[i].x, detected[i].y, detected[j].x, detected[j].y);
            det_dist[i][j] = d;
            det_dist[j][i] = d;
        }
    }

    // 2. For each detected pair (i, j), look up matching landmark pairs
    for i in 0..r {
        for j in (i + 1)..r {
            for (li, lj) in candidate_pairs(&dist_hash, map, det_dist[i][j], config) {
                // 3. Try all third detected points with distance pre-filter
                for k in 0..r {
                    if k == i || k == j {
                        continue;
                    }
                    let d_ik = det_dist[i][k];
                    let d_jk = det_dist[j][k];

                    for lk in 0..l {
                        if lk == li || lk == lj {
                            continue;
                        }
                        // Distance pre-filter on remaining two sides
                        if (d_ik - map.distance(li, lk)).abs() > dist_tol {
                            continue;
                        }
                        if (d_jk - map.distance(lj, lk)).abs() > dist_tol {
                            continue;
                        }

                        if validate_triangle(
                            [
                                (detected[i].x, detected[i].y),
                                (detected[j].x, detected[j].y),
                                (detected[k].x, detected[k].y),
                            ],
                            [
                                (map.get(li).x, map.get(li).y),
                                (map.get(lj).x, map.get(lj).y),
                                (map.get(lk).x, map.get(lk).y),
                            ],
                            dist_tol,
                            angle_tol,
                        ) {
                            // One vote per correspondence of the validated triangle.
                            votes[i][li] += 1;
                            votes[j][lj] += 1;
                            votes[k][lk] += 1;
                        }
                    }
                }
            }
        }
    }

    assign_matches(detected, map, &votes, config.n_closest)
}

/// Landmark pairs `(li, lj)` with `li < lj`, keyed by bucketed distance.
// The key is a non-negative distance (typically ≤ 100 m) over a positive bucket
// size, far inside i64.
#[allow(clippy::cast_possible_truncation)]
fn distance_hash(map: &ReflectorMap, bucket_size: f64) -> HashMap<i64, Vec<(usize, usize)>> {
    let mut dist_hash: HashMap<i64, Vec<(usize, usize)>> = HashMap::new();
    for li in 0..map.len() {
        for lj in (li + 1)..map.len() {
            let key = (map.distance(li, lj) / bucket_size).round() as i64;
            dist_hash.entry(key).or_default().push((li, lj));
        }
    }
    dist_hash
}

/// Landmark pairs whose distance is within `max_distance_error` of `d_det`,
/// each in both orientations: detection order says nothing about which end of
/// the pair is which landmark.
// Same key range as `distance_hash`; the window is a few buckets wide.
#[allow(clippy::cast_possible_truncation)]
fn candidate_pairs(
    dist_hash: &HashMap<i64, Vec<(usize, usize)>>,
    map: &ReflectorMap,
    d_det: f64,
    config: &ReflectorConfig,
) -> Vec<(usize, usize)> {
    let center_key = (d_det / config.distance_bucket_size).round() as i64;
    // Wide enough that no pair inside the tolerance falls outside the window,
    // with one more bucket for key rounding.
    let reach = (config.max_distance_error / config.distance_bucket_size).ceil() as i64 + 1;
    let mut found = Vec::new();
    for key in (center_key - reach)..=(center_key + reach) {
        let Some(candidates) = dist_hash.get(&key) else {
            continue;
        };
        for &(li, lj) in candidates {
            if (d_det - map.distance(li, lj)).abs() <= config.max_distance_error {
                found.push((li, lj));
                found.push((lj, li));
            }
        }
    }
    found
}

/// Validates that two triangles have matching geometry.
///
/// Checks:
/// 1. All three side lengths match within `dist_tol`.
/// 2. All three interior angles match within `angle_tol`.
/// 3. Neither triangle is degenerate (collinear).
/// 4. Chirality (winding order) matches, by the cross product sign.
fn validate_triangle(
    det: [(f64, f64); 3],
    lmk: [(f64, f64); 3],
    dist_tol: f64,
    angle_tol: f64,
) -> bool {
    // Side lengths
    for i in 0..3 {
        let j = (i + 1) % 3;
        let d_det = dist_2d(det[i].0, det[i].1, det[j].0, det[j].1);
        let d_lmk = dist_2d(lmk[i].0, lmk[i].1, lmk[j].0, lmk[j].1);
        if (d_det - d_lmk).abs() > dist_tol {
            return false;
        }
    }

    // Interior angles
    for i in 0..3 {
        let a_det = interior_angle(det[(i + 2) % 3], det[i], det[(i + 1) % 3]);
        let a_lmk = interior_angle(lmk[(i + 2) % 3], lmk[i], lmk[(i + 1) % 3]);
        if (a_det - a_lmk).abs() > angle_tol {
            return false;
        }
    }

    // Reject degenerate (collinear) triangles
    let cross_det = cross_2d(det[0], det[1], det[2]);
    let cross_lmk = cross_2d(lmk[0], lmk[1], lmk[2]);
    if cross_det.abs() < 1e-9 || cross_lmk.abs() < 1e-9 {
        return false;
    }

    // Chirality (same winding order)
    cross_det.signum() == cross_lmk.signum()
}

// ── Position-based matching ──────────────────────────────────────────

/// Matches detected reflectors to landmarks around the current scanner pose
/// (map frame; m, m, rad).
///
/// Transforms landmarks to the scanner frame, then takes detected reflectors
/// closest first and gives each the nearest unused landmark within
/// `match_radius`, stopping at `n_closest` matches. O(R × L) after the sort.
#[must_use]
pub fn match_by_position(
    detected: &[DetectedReflector],
    map: &ReflectorMap,
    scanner_pose_x: f64,
    scanner_pose_y: f64,
    scanner_pose_theta: f64,
    config: &ReflectorConfig,
) -> Vec<MatchedPair> {
    let r2 = config.match_radius * config.match_radius;
    let mut result = Vec::new();
    let mut used_landmarks: Vec<bool> = vec![false; map.len()];

    // Pre-compute landmark positions in scanner frame (avoids repeated trig)
    let local_landmarks: Vec<(f64, f64)> = (0..map.len())
        .map(|j| {
            global_to_local(
                map.get(j).x,
                map.get(j).y,
                scanner_pose_x,
                scanner_pose_y,
                scanner_pose_theta,
            )
        })
        .collect();

    // Sort detected by distance (closest first — less likely to be outlier)
    let mut sorted_idx: Vec<usize> = (0..detected.len()).collect();
    sorted_idx.sort_by(|&a, &b| {
        detected[a]
            .distance
            .partial_cmp(&detected[b].distance)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    for &di in &sorted_idx {
        let det = &detected[di];

        let mut best_lj = None;
        let mut best_dist2 = f64::INFINITY;

        for (lj, used) in used_landmarks.iter().enumerate() {
            if *used {
                continue;
            }

            let (lx, ly) = local_landmarks[lj];
            let dx = det.x - lx;
            let dy = det.y - ly;
            let d2 = dx * dx + dy * dy;

            if d2 < r2 && d2 < best_dist2 {
                best_dist2 = d2;
                best_lj = Some(lj);
            }
        }

        if let Some(lj) = best_lj {
            used_landmarks[lj] = true;
            result.push(MatchedPair {
                detected_idx: di,
                landmark_id: map.get(lj).id,
                landmark_pos: (map.get(lj).x, map.get(lj).y),
                detected_pos: (det.x, det.y),
            });
        }

        if result.len() >= config.n_closest {
            break;
        }
    }

    result
}

// ── Vote resolution ──────────────────────────────────────────────────

/// Assigns the best-voted landmark to each detected reflector, up to
/// `n_closest` matches.
///
/// When several detected reflectors pick the same landmark, the one with more
/// votes wins; ties go to the closer reflector.
fn assign_matches(
    detected: &[DetectedReflector],
    map: &ReflectorMap,
    votes: &[Vec<u32>],
    n_closest: usize,
) -> Vec<MatchedPair> {
    let r = detected.len();
    let l = map.len();

    // For each detected, find the landmark with highest votes
    let mut best: Vec<Option<(usize, u32)>> = vec![None; r]; // (landmark_idx, vote_count)
    for di in 0..r {
        let mut max_vote = 0;
        let mut max_lj = None;
        for (lj, &vote) in votes[di].iter().enumerate() {
            if vote > max_vote {
                max_vote = vote;
                max_lj = Some(lj);
            }
        }
        if let Some(lj) = max_lj.filter(|_| max_vote > 0) {
            best[di] = Some((lj, max_vote));
        }
    }

    let mut used_landmarks: Vec<bool> = vec![false; l];
    let mut result = Vec::new();

    // Vote count descending, then distance ascending.
    let mut ranked: Vec<(usize, usize, u32)> = (0..r)
        .filter_map(|di| best[di].map(|(lj, votes)| (di, lj, votes)))
        .collect();
    ranked.sort_by(|&(a, _, va), &(b, _, vb)| {
        vb.cmp(&va).then_with(|| {
            detected[a]
                .distance
                .partial_cmp(&detected[b].distance)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    });

    for (di, lj, _) in ranked {
        if used_landmarks[lj] {
            continue;
        }
        used_landmarks[lj] = true;
        result.push(MatchedPair {
            detected_idx: di,
            landmark_id: map.get(lj).id,
            landmark_pos: (map.get(lj).x, map.get(lj).y),
            detected_pos: (detected[di].x, detected[di].y),
        });

        if result.len() >= n_closest {
            break;
        }
    }

    result
}

// ── Geometry helpers ─────────────────────────────────────────────────

fn dist_2d(x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    let dx = x2 - x1;
    let dy = y2 - y1;
    (dx * dx + dy * dy).sqrt()
}

fn interior_angle(a: (f64, f64), vertex: (f64, f64), b: (f64, f64)) -> f64 {
    let v1 = (a.0 - vertex.0, a.1 - vertex.1);
    let v2 = (b.0 - vertex.0, b.1 - vertex.1);
    let dot = v1.0 * v2.0 + v1.1 * v2.1;
    let mag1 = (v1.0 * v1.0 + v1.1 * v1.1).sqrt();
    let mag2 = (v2.0 * v2.0 + v2.1 * v2.1).sqrt();
    let denom = mag1 * mag2;
    if denom < 1e-12 {
        return 0.0;
    }
    (dot / denom).clamp(-1.0, 1.0).acos()
}

fn cross_2d(a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> f64 {
    (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reflector_types::{Landmark, ReflectorType};

    fn make_landmark(id: u32, x: f64, y: f64) -> Landmark {
        Landmark {
            id,
            x,
            y,
            reflector_type: ReflectorType::Flat,
        }
    }

    fn make_detected(x: f64, y: f64) -> DetectedReflector {
        let distance = (x * x + y * y).sqrt();
        let angle = y.atan2(x);
        DetectedReflector {
            x,
            y,
            distance,
            angle,
            intensity: 1000.0,
            hit_count: 5,
        }
    }

    #[test]
    fn validate_identical_triangles() {
        let tri = [(0.0, 0.0), (3.0, 0.0), (0.0, 4.0)];
        assert!(validate_triangle(tri, tri, 0.1, 0.1));
    }

    #[test]
    fn validate_mirrored_triangle_fails() {
        // Original: CCW, Mirrored: CW
        let det = [(0.0, 0.0), (3.0, 0.0), (0.0, 4.0)];
        let lmk = [(0.0, 0.0), (0.0, 4.0), (3.0, 0.0)]; // swapped → different chirality
        assert!(!validate_triangle(det, lmk, 0.1, 0.1));
    }

    #[test]
    fn validate_scaled_triangle_fails() {
        let det = [(0.0, 0.0), (3.0, 0.0), (0.0, 4.0)];
        let lmk = [(0.0, 0.0), (6.0, 0.0), (0.0, 8.0)]; // 2x scale
        assert!(!validate_triangle(det, lmk, 0.1, 0.1));
    }

    #[test]
    fn validate_translated_triangle() {
        let det = [(0.0, 0.0), (3.0, 0.0), (0.0, 4.0)];
        let lmk = [(10.0, 10.0), (13.0, 10.0), (10.0, 14.0)];
        assert!(validate_triangle(det, lmk, 0.1, 0.1));
    }

    #[test]
    fn validate_rotated_triangle() {
        // Rotate 90° CCW: (x,y) → (-y, x)
        let det = [(0.0, 0.0), (3.0, 0.0), (0.0, 4.0)];
        let lmk = [(0.0, 0.0), (0.0, 3.0), (-4.0, 0.0)];
        assert!(validate_triangle(det, lmk, 0.1, 0.1));
    }

    #[test]
    fn triangle_matching_basic() {
        // 3 landmarks forming a right triangle
        let map = ReflectorMap::new(vec![
            make_landmark(1, 10.0, 0.0),
            make_landmark(2, 13.0, 0.0),
            make_landmark(3, 10.0, 4.0),
        ]);

        // Detected at scanner origin with same relative geometry
        let detected = vec![
            make_detected(2.0, 0.0), // maps to landmark 1 (shifted -8)
            make_detected(5.0, 0.0), // maps to landmark 2
            make_detected(2.0, 4.0), // maps to landmark 3
        ];

        let config = ReflectorConfig {
            max_distance_error: 0.5,
            max_angle_error: 0.1,
            n_closest: 10,
            ..Default::default()
        };

        let matches = match_by_triangle(&detected, &map, &config);
        assert_eq!(
            matches.len(),
            3,
            "expected 3 matches, got {}",
            matches.len()
        );
    }

    /// Landmark ids assigned to each detected reflector, by detected index.
    fn ids_by_detected(matches: &[MatchedPair], r: usize) -> Vec<Option<u32>> {
        let mut ids = vec![None; r];
        for m in matches {
            ids[m.detected_idx] = Some(m.landmark_id);
        }
        ids
    }

    #[test]
    fn triangle_matching_finds_detections_listed_in_reverse_landmark_order() {
        let map = ReflectorMap::new(vec![
            make_landmark(1, 10.0, 0.0),
            make_landmark(2, 13.0, 0.0),
            make_landmark(3, 10.0, 4.0),
        ]);
        // The same triangle, seen in the order (2, 1, 0).
        let detected = vec![
            make_detected(2.0, 4.0),
            make_detected(5.0, 0.0),
            make_detected(2.0, 0.0),
        ];
        let config = ReflectorConfig {
            max_distance_error: 0.5,
            max_angle_error: 0.1,
            ..Default::default()
        };

        let matches = match_by_triangle(&detected, &map, &config);
        assert_eq!(
            ids_by_detected(&matches, 3),
            vec![Some(3), Some(2), Some(1)]
        );
    }

    #[test]
    fn a_pair_off_by_more_than_one_bucket_but_within_tolerance_is_a_candidate() {
        let map = ReflectorMap::new(vec![
            make_landmark(1, 0.0, 0.0),
            make_landmark(2, 3.0, 0.0),
            make_landmark(3, 0.0, 4.0),
        ]);
        let config = ReflectorConfig::default();
        assert!((config.max_distance_error - 0.3).abs() < 1e-12);
        assert!((config.distance_bucket_size - 0.1).abs() < 1e-12);
        let hash = distance_hash(&map, config.distance_bucket_size);

        // 3.2 m against the 3 m side: two buckets away, inside the 0.3 m tolerance.
        let found = candidate_pairs(&hash, &map, 3.2, &config);
        assert!(found.contains(&(0, 1)), "{found:?}");
        assert!(found.contains(&(1, 0)), "{found:?}");
        // Outside the tolerance it is not a candidate.
        assert!(candidate_pairs(&hash, &map, 3.4, &config).is_empty());
    }

    #[test]
    fn position_matching_basic() {
        let map = ReflectorMap::new(vec![
            make_landmark(1, 5.0, 0.0),
            make_landmark(2, 0.0, 5.0),
            make_landmark(3, -5.0, 0.0),
        ]);

        // Scanner at (0, 0, 0) — landmarks in scanner frame equal map frame
        let detected = vec![
            make_detected(5.0, 0.0),
            make_detected(0.0, 5.0),
            make_detected(-5.0, 0.0),
        ];

        let config = ReflectorConfig {
            match_radius: 1.0,
            n_closest: 10,
            ..Default::default()
        };

        let matches = match_by_position(&detected, &map, 0.0, 0.0, 0.0, &config);
        assert_eq!(matches.len(), 3);
    }

    #[test]
    fn position_matching_with_offset() {
        let map = ReflectorMap::new(vec![
            make_landmark(1, 10.0, 5.0),
            make_landmark(2, 15.0, 5.0),
        ]);

        // Scanner at (10, 5, 0) — landmarks at (0,0) and (5,0) in scanner frame
        let detected = vec![
            make_detected(0.0, 0.1),  // close to landmark 1 in scanner frame
            make_detected(5.0, -0.1), // close to landmark 2 in scanner frame
        ];

        let config = ReflectorConfig {
            match_radius: 0.5,
            n_closest: 10,
            ..Default::default()
        };

        let matches = match_by_position(&detected, &map, 10.0, 5.0, 0.0, &config);
        assert_eq!(matches.len(), 2);
    }

    #[test]
    fn position_matching_no_match() {
        let map = ReflectorMap::new(vec![make_landmark(1, 100.0, 100.0)]);

        let detected = vec![make_detected(1.0, 0.0)];
        let config = ReflectorConfig {
            match_radius: 0.5,
            ..Default::default()
        };

        let matches = match_by_position(&detected, &map, 0.0, 0.0, 0.0, &config);
        assert!(matches.is_empty());
    }

    #[test]
    fn interior_angle_right_angle() {
        let a = (1.0, 0.0);
        let v = (0.0, 0.0);
        let b = (0.0, 1.0);
        let angle = interior_angle(a, v, b);
        assert!((angle - std::f64::consts::FRAC_PI_2).abs() < 1e-10);
    }

    #[test]
    fn cross_2d_ccw_positive() {
        let c = cross_2d((0.0, 0.0), (1.0, 0.0), (0.0, 1.0));
        assert!(c > 0.0);
    }

    #[test]
    fn cross_2d_cw_negative() {
        let c = cross_2d((0.0, 0.0), (0.0, 1.0), (1.0, 0.0));
        assert!(c < 0.0);
    }
}
