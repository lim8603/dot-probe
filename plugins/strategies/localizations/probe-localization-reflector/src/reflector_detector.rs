//! Reflector detection from 2D laser scans.
//!
//! Pipeline: `LaserScan2D` → range low-pass filter → grouping of consecutive
//! high-intensity beams → hit-count filter → intensity-weighted center →
//! overlap merge → `Vec<DetectedReflector>`.
//!
//! Scanner-agnostic throughout — one implementation in meters/radians rather
//! than one per scanner model.

use std::borrow::Cow;

use probe_device::LaserScan2D;

use crate::reflector_types::{DetectedReflector, ReflectorConfig};

/// Detects reflectors in a 2D laser scan, in the scanner frame.
///
/// Returns an empty list when the scan carries no intensities or has a
/// non-positive angle increment.
#[must_use]
// `hit_count` is a group of consecutive beams, bounded by the scan length
// (typically under 10^4), so it fits in u32.
#[allow(clippy::cast_possible_truncation)]
pub fn detect_reflectors(scan: &LaserScan2D, config: &ReflectorConfig) -> Vec<DetectedReflector> {
    let ranges: Cow<'_, [f64]> = if config.low_pass_filter {
        Cow::Owned(low_pass_filter(&scan.ranges))
    } else {
        Cow::Borrowed(&scan.ranges)
    };

    let intensities = scan.intensities.as_deref().unwrap_or(&[]);
    if intensities.is_empty() {
        return Vec::new();
    }

    let n = ranges.len().min(intensities.len());
    let angle_increment = scan.angle_increment;
    if !(angle_increment.is_finite() && angle_increment > 0.0) || n < 2 {
        return Vec::new();
    }

    // Group consecutive high-intensity points
    let groups = group_by_intensity(intensities, n, config.min_intensity);

    let mut reflectors = Vec::new();
    for (start, end) in &groups {
        let hit_count = (end - start + 1) as u32;
        if hit_count < config.min_hit_count {
            continue;
        }

        // Compute center using intensity-weighted average angle
        let (cx, cy, center_angle, avg_intensity) = compute_center(
            &ranges,
            intensities,
            scan.angle_min,
            angle_increment,
            *start,
            *end,
        );

        let distance = (cx * cx + cy * cy).sqrt();
        if distance < 1e-6 {
            continue;
        }

        reflectors.push(DetectedReflector {
            x: cx,
            y: cy,
            distance,
            angle: center_angle,
            intensity: avg_intensity,
            hit_count,
        });
    }

    merge_overlaps(&mut reflectors, config.min_reflector_gap);
    reflectors
}

/// 1/4-1/2-1/4 weighted moving average with edge-clamped boundary handling.
fn low_pass_filter(ranges: &[f64]) -> Vec<f64> {
    let n = ranges.len();
    if n < 3 {
        return ranges.to_vec();
    }

    let mut out = vec![0.0; n];
    out[0] = ranges[0] * 0.75 + ranges[1] * 0.25;
    out[n - 1] = ranges[n - 1] * 0.75 + ranges[n - 2] * 0.25;

    for i in 1..(n - 1) {
        out[i] = ranges[i - 1] * 0.25 + ranges[i] * 0.5 + ranges[i + 1] * 0.25;
    }

    out
}

/// Finds runs of consecutive scan indices whose intensity is at least `threshold`.
/// Returns inclusive `(start_index, end_index)` pairs.
fn group_by_intensity(intensities: &[f64], n: usize, threshold: f64) -> Vec<(usize, usize)> {
    let mut groups = Vec::new();
    let mut in_group = false;
    let mut start = 0;

    for (i, &intensity) in intensities.iter().enumerate().take(n) {
        if intensity >= threshold {
            if !in_group {
                start = i;
                in_group = true;
            }
        } else if in_group {
            groups.push((start, i - 1));
            in_group = false;
        }
    }
    if in_group {
        groups.push((start, n - 1));
    }

    groups
}

/// Computes the reflector center as the intensity-weighted average of its hit
/// points. Returns `(x, y, center_angle, average_intensity)`.
///
/// Beams with a non-finite range are skipped in both the weighted sums and the
/// average intensity.
// `wx_sum` / `wy_sum` are the weighted x / y accumulators; `count` and `i` are
// bounded by the scan length (under 10^4), exact in f64.
#[allow(clippy::similar_names, clippy::cast_precision_loss)]
fn compute_center(
    ranges: &[f64],
    intensities: &[f64],
    angle_min: f64,
    angle_increment: f64,
    start: usize,
    end: usize,
) -> (f64, f64, f64, f64) {
    let mut wx_sum = 0.0;
    let mut wy_sum = 0.0;
    let mut weight_sum = 0.0;
    let mut intensity_sum = 0.0;
    let mut count = 0usize;

    for i in start..=end {
        let r = ranges[i];
        if !r.is_finite() {
            continue;
        }
        let angle = angle_min + i as f64 * angle_increment;
        let w = intensities[i];

        wx_sum += r * angle.cos() * w;
        wy_sum += r * angle.sin() * w;
        weight_sum += w;
        intensity_sum += intensities[i];
        count += 1;
    }

    if weight_sum < 1e-12 {
        return (0.0, 0.0, 0.0, 0.0);
    }

    let cx = wx_sum / weight_sum;
    let cy = wy_sum / weight_sum;
    let center_angle = cy.atan2(cx);
    let avg_intensity = intensity_sum / count as f64;

    (cx, cy, center_angle, avg_intensity)
}

/// Merges reflectors closer than `min_gap`, keeping the one with higher intensity.
fn merge_overlaps(reflectors: &mut Vec<DetectedReflector>, min_gap: f64) {
    if reflectors.len() < 2 {
        return;
    }

    // Sorting is not needed for correctness (all pairs are compared) but makes
    // the output order deterministic.
    reflectors.sort_by(|a, b| {
        a.angle
            .partial_cmp(&b.angle)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let gap2 = min_gap * min_gap;
    let mut i = 0;
    while i < reflectors.len() {
        let mut j = i + 1;
        while j < reflectors.len() {
            let dx = reflectors[i].x - reflectors[j].x;
            let dy = reflectors[i].y - reflectors[j].y;
            if dx * dx + dy * dy < gap2 {
                // Keep higher intensity
                if reflectors[j].intensity > reflectors[i].intensity {
                    reflectors.swap(i, j);
                }
                reflectors.remove(j);
            } else {
                j += 1;
            }
        }
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    // Test fixture: `n = ranges.len()` is a small constant.
    #[allow(clippy::cast_precision_loss)]
    fn make_scan(ranges: Vec<f64>, intensities: Vec<f64>) -> LaserScan2D {
        let n = ranges.len();
        let angle_inc = if n > 1 {
            2.0 * PI / (n - 1) as f64
        } else {
            0.0
        };
        LaserScan2D {
            angle_min: -PI,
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
    fn lpf_preserves_length() {
        let data = vec![1.0, 2.0, 3.0, 4.0, 5.0];
        let filtered = low_pass_filter(&data);
        assert_eq!(filtered.len(), data.len());
    }

    #[test]
    fn lpf_smooths_spike() {
        let data = vec![1.0, 1.0, 10.0, 1.0, 1.0];
        let filtered = low_pass_filter(&data);
        // Center value should be damped: 0.25*1 + 0.5*10 + 0.25*1 = 5.5
        assert!((filtered[2] - 5.5).abs() < 1e-10);
    }

    #[test]
    fn lpf_short_input() {
        let data = vec![1.0, 2.0];
        let filtered = low_pass_filter(&data);
        assert_eq!(filtered.len(), 2);
    }

    #[test]
    fn group_single_reflector() {
        let intensities = [0.0, 0.0, 600.0, 700.0, 800.0, 0.0, 0.0];
        let groups = group_by_intensity(&intensities, 7, 500.0);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0], (2, 4));
    }

    #[test]
    fn group_two_reflectors() {
        let intensities = [600.0, 700.0, 0.0, 0.0, 800.0, 900.0];
        let groups = group_by_intensity(&intensities, 6, 500.0);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0], (0, 1));
        assert_eq!(groups[1], (4, 5));
    }

    #[test]
    fn group_no_reflectors() {
        let intensities = [100.0, 200.0, 300.0];
        let groups = group_by_intensity(&intensities, 3, 500.0);
        assert!(groups.is_empty());
    }

    #[test]
    fn detect_no_intensity_data() {
        let scan = LaserScan2D {
            angle_min: -PI,
            angle_max: PI,
            angle_increment: 2.0 * PI / 359.0,
            range_min: 0.05,
            range_max: 30.0,
            scan_time_ms: 50.0,
            timestamp_ms: 0,
            safety_status: None,
            ranges: vec![1.0; 360],
            intensities: None,
        };
        let config = ReflectorConfig::default();
        let result = detect_reflectors(&scan, &config);
        assert!(result.is_empty());
    }

    #[test]
    fn detect_single_reflector() {
        let n = 360;
        let mut ranges = vec![5.0; n];
        let mut intensities = vec![0.0; n];

        // Reflector at indices 180-185 (around 0° for angle_min = -PI).
        for i in 180..186 {
            ranges[i] = 3.0;
            intensities[i] = 1000.0;
        }

        let scan = make_scan(ranges, intensities);
        let config = ReflectorConfig {
            min_hit_count: 3,
            min_intensity: 500.0,
            ..Default::default()
        };
        let result = detect_reflectors(&scan, &config);
        assert_eq!(result.len(), 1);
        assert!((result[0].distance - 3.0).abs() < 0.5);
        assert_eq!(result[0].hit_count, 6);
    }

    #[test]
    fn a_beam_without_a_range_does_not_dilute_the_average_intensity() {
        let ranges = [3.0, f64::NAN, 3.0, 3.0];
        let intensities = [800.0, 900.0, 800.0, 800.0];
        let (_, _, _, avg) = compute_center(&ranges, &intensities, 0.0, 0.01, 0, 3);
        assert!((avg - 800.0).abs() < 1e-10, "{avg}");
    }

    #[test]
    fn detect_filters_below_min_hit() {
        let n = 360;
        let mut intensities = vec![0.0; n];
        intensities[100] = 1000.0; // Only 1 hit
        let scan = make_scan(vec![3.0; n], intensities);
        let config = ReflectorConfig {
            min_hit_count: 3,
            ..Default::default()
        };
        let result = detect_reflectors(&scan, &config);
        assert!(result.is_empty());
    }

    #[test]
    fn merge_close_reflectors() {
        let mut refs = vec![
            DetectedReflector {
                x: 1.0,
                y: 0.0,
                distance: 1.0,
                angle: 0.0,
                intensity: 500.0,
                hit_count: 5,
            },
            DetectedReflector {
                x: 1.05,
                y: 0.0,
                distance: 1.05,
                angle: 0.01,
                intensity: 800.0,
                hit_count: 7,
            },
        ];
        merge_overlaps(&mut refs, 0.1);
        assert_eq!(refs.len(), 1);
        // Should keep higher intensity
        assert!((refs[0].intensity - 800.0).abs() < 1e-10);
    }

    #[test]
    fn merge_distant_reflectors_unchanged() {
        let mut refs = vec![
            DetectedReflector {
                x: 1.0,
                y: 0.0,
                distance: 1.0,
                angle: 0.0,
                intensity: 500.0,
                hit_count: 5,
            },
            DetectedReflector {
                x: 5.0,
                y: 0.0,
                distance: 5.0,
                angle: 0.0,
                intensity: 800.0,
                hit_count: 7,
            },
        ];
        merge_overlaps(&mut refs, 0.1);
        assert_eq!(refs.len(), 2);
    }
}
