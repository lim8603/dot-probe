//! Scanner (`LiDAR` / depth-camera) Port — trait + types + stub.
//!
//! # Quick start
//!
//! ```ignore
//! use probe_device::scanner::{ScannerPort, ScannerType, StubScanner};
//!
//! let mut scanner = StubScanner::new("lidar_front", ScannerType::Lidar2D, 15.0);
//! assert_eq!(scanner.device_id(), "lidar_front");
//! ```

pub mod port;
pub mod stub;
pub mod types;

pub use port::ScannerPort;
pub use stub::StubScanner;
pub use types::{DepthImage, LaserScan2D, PointCloud3D, SafetyFieldStatus, ScanData, ScannerType};

// ── Tests ─────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_info::DeviceInfo;
    use crate::error::ValidationError;
    use crate::types::{CameraIntrinsics, MountingPosition, Point3D, SensorHealth, SensorStatus};

    // ── Helpers ───────────────────────────────────────────────────────

    fn sample_scan_2d() -> ScanData {
        ScanData::Scan2D(LaserScan2D {
            ranges: vec![1.0, 2.0, 3.0, f64::INFINITY],
            intensities: Some(vec![0.8, 0.9, 0.7, 0.0]),
            angle_min: -std::f64::consts::FRAC_PI_2,
            angle_max: std::f64::consts::FRAC_PI_2,
            angle_increment: std::f64::consts::PI / 3.0,
            range_min: 0.05,
            range_max: 30.0,
            scan_time_ms: 66.7,
            timestamp_ms: 1000,
            safety_status: None,
        })
    }

    fn well_formed_laser_scan() -> LaserScan2D {
        LaserScan2D {
            ranges: vec![1.0, 2.0, 3.0, 4.0],
            intensities: Some(vec![0.1, 0.2, 0.3, 0.4]),
            angle_min: -std::f64::consts::FRAC_PI_2,
            angle_max: std::f64::consts::FRAC_PI_2,
            angle_increment: std::f64::consts::FRAC_PI_2 / 1.5,
            range_min: 0.05,
            range_max: 30.0,
            scan_time_ms: 66.7,
            timestamp_ms: 1000,
            safety_status: None,
        }
    }

    fn well_formed_depth_image() -> DepthImage {
        DepthImage {
            width: 4,
            height: 3,
            depths: vec![1.0; 12],
            intrinsics: CameraIntrinsics {
                fx: 500.0,
                fy: 500.0,
                cx: 2.0,
                cy: 1.5,
            },
            intensity: None,
            timestamp_ms: 1000,
        }
    }

    // ── StubScanner ───────────────────────────────────────────────────

    #[test]
    fn stub_scanner_initial_state() {
        let scanner = StubScanner::new("lidar_front", ScannerType::Lidar2D, 15.0);
        assert_eq!(scanner.device_id(), "lidar_front");
        assert_eq!(scanner.scanner_type(), ScannerType::Lidar2D);
        assert!((scanner.update_rate_hz() - 15.0).abs() < f64::EPSILON);
        assert!(scanner.latest_scan().is_none());
        assert_eq!(scanner.health().status, SensorStatus::Ok);
    }

    #[test]
    fn stub_scanner_inject_scan() {
        let mut scanner = StubScanner::new("safety_rear", ScannerType::SafetyScanner, 25.0);
        scanner.set_scan(sample_scan_2d());
        assert!(scanner.latest_scan().is_some());
        assert_eq!(scanner.health().last_update_ms, 1000);
    }

    #[test]
    fn stub_scanner_clear() {
        let mut scanner = StubScanner::new("lidar", ScannerType::Lidar2D, 15.0);
        scanner.set_scan(sample_scan_2d());
        scanner.clear();
        assert!(scanner.latest_scan().is_none());
    }

    #[test]
    fn stub_scanner_health_override() {
        let mut scanner = StubScanner::new("lidar", ScannerType::Lidar2D, 15.0);
        let error_health = SensorHealth {
            status: SensorStatus::Error,
            last_update_ms: 0,
            error_count: 5,
        };
        scanner.set_health(error_health);
        assert_eq!(scanner.health().status, SensorStatus::Error);
        assert_eq!(scanner.health().error_count, 5);
    }

    #[test]
    fn stub_scanner_types() {
        for st in [
            ScannerType::Lidar2D,
            ScannerType::Lidar3D,
            ScannerType::SolidState3D,
            ScannerType::SafetyScanner,
            ScannerType::ToFCamera,
        ] {
            let s = StubScanner::new("test", st, 10.0);
            assert_eq!(s.scanner_type(), st);
        }
    }

    #[test]
    fn scanner_trait_object_safe() {
        let scanner: Box<dyn ScannerPort> =
            Box::new(StubScanner::new("dyn_test", ScannerType::Lidar2D, 15.0));
        assert_eq!(scanner.device_id(), "dyn_test");
    }

    // ── ScanData ──────────────────────────────────────────────────────

    #[test]
    fn scan_data_timestamp() {
        assert_eq!(sample_scan_2d().timestamp_ms(), 1000);
    }

    #[test]
    fn laser_scan_2d_no_return() {
        let scan = LaserScan2D {
            ranges: vec![1.5, f64::INFINITY, 2.0],
            intensities: None,
            angle_min: 0.0,
            angle_max: std::f64::consts::PI,
            angle_increment: std::f64::consts::FRAC_PI_2,
            range_min: 0.05,
            range_max: 30.0,
            scan_time_ms: 66.7,
            timestamp_ms: 100,
            safety_status: None,
        };
        assert!(scan.ranges[1].is_infinite());
    }

    #[test]
    fn safety_field_status() {
        let s = SafetyFieldStatus {
            protective_violated: true,
            warning_violated: false,
            contamination_level: 1,
        };
        assert!(s.protective_violated);
    }

    #[test]
    fn point_cloud_3d_basic() {
        let cloud = PointCloud3D {
            points: vec![
                Point3D {
                    x: 1.0,
                    y: 0.0,
                    z: 0.5,
                    intensity: Some(0.9),
                    ring_id: Some(0),
                },
                Point3D {
                    x: 2.0,
                    y: 1.0,
                    z: 0.3,
                    intensity: None,
                    ring_id: None,
                },
            ],
            is_dense: true,
            scan_time_ms: 100.0,
            timestamp_ms: 2000,
        };
        assert_eq!(ScanData::Cloud3D(cloud).timestamp_ms(), 2000);
    }

    #[test]
    fn depth_image_basic() {
        let img = DepthImage {
            width: 2,
            height: 2,
            depths: vec![1.0, 1.5, 2.0, f64::NAN],
            intrinsics: CameraIntrinsics {
                fx: 500.0,
                fy: 500.0,
                cx: 320.0,
                cy: 240.0,
            },
            intensity: None,
            timestamp_ms: 3000,
        };
        assert_eq!(ScanData::Depth(img).timestamp_ms(), 3000);
    }

    // ── set_scan vs update_scan health interaction ───────────────────

    #[test]
    fn set_scan_resets_health_to_ok() {
        let mut scanner = StubScanner::new("lidar", ScannerType::Lidar2D, 15.0);
        let stale = SensorHealth {
            status: SensorStatus::Stale,
            last_update_ms: 0,
            error_count: 3,
        };
        scanner.set_health(stale);
        scanner.set_scan(sample_scan_2d());
        // set_scan is the "fresh successful read" path — health is fully reset.
        assert_eq!(scanner.health().status, SensorStatus::Ok);
        assert_eq!(scanner.health().error_count, 0);
    }

    #[test]
    fn update_scan_preserves_status_refreshes_timestamp() {
        let mut scanner = StubScanner::new("lidar", ScannerType::Lidar2D, 15.0);
        let stale = SensorHealth {
            status: SensorStatus::Stale,
            last_update_ms: 500,
            error_count: 3,
        };
        scanner.set_health(stale);
        scanner.update_scan(sample_scan_2d());
        // Status and error_count preserved; last_update_ms bumped to the scan's timestamp.
        assert_eq!(scanner.health().status, SensorStatus::Stale);
        assert_eq!(scanner.health().error_count, 3);
        assert_eq!(scanner.health().last_update_ms, 1000);
    }

    // ── timestamp monotonicity ────────────────────────────────────────

    #[test]
    fn laser_scan_2d_scan_time_is_positive() {
        // Validate rejects negative scan_time_ms; this ensures the
        // "time spent integrating the sweep" is a plausible positive
        // number bounded by validate().
        let bad = well_formed_laser_scan();
        let mut s = bad;
        s.scan_time_ms = 0.0;
        assert_eq!(s.validate(), Ok(())); // zero is allowed (instantaneous sweep)
        s.scan_time_ms = -0.001;
        assert!(s.validate().is_err());
    }

    #[test]
    fn consecutive_scan_timestamps_strictly_non_decreasing() {
        // ScannerPort contract requires monotonically non-decreasing
        // timestamps. Demonstrate via a sequence that StubScanner honours
        // this when the driver (us) feeds well-ordered scans.
        let mut scanner = StubScanner::new("lidar", ScannerType::Lidar2D, 15.0);
        let mut prev_ts = 0u64;
        for i in 0..5u64 {
            let mut s = well_formed_laser_scan();
            s.timestamp_ms = 1_000 + i * 67; // ~15 Hz
            scanner.set_scan(ScanData::Scan2D(s));
            let observed = scanner.latest_scan().unwrap().timestamp_ms();
            assert!(
                observed >= prev_ts,
                "timestamp regression: {observed} < {prev_ts}",
            );
            prev_ts = observed;
        }
    }

    #[test]
    fn same_scan_timestamp_is_allowed() {
        // Some drivers republish the same frame (e.g., when a downstream
        // query races a sensor tick). Non-decreasing means equal is OK.
        let mut scanner = StubScanner::new("lidar", ScannerType::Lidar2D, 15.0);
        let mut s = well_formed_laser_scan();
        s.timestamp_ms = 1_000;
        scanner.set_scan(ScanData::Scan2D(s.clone()));
        scanner.set_scan(ScanData::Scan2D(s));
        assert_eq!(scanner.latest_scan().unwrap().timestamp_ms(), 1_000);
    }

    fn scan_at(timestamp_ms: u64) -> ScanData {
        let mut s = well_formed_laser_scan();
        s.timestamp_ms = timestamp_ms;
        ScanData::Scan2D(s)
    }

    #[test]
    fn try_set_scan_rejects_timestamp_regression() {
        let mut scanner = StubScanner::new("lidar", ScannerType::Lidar2D, 15.0);
        scanner.try_set_scan(scan_at(1_000)).unwrap();
        assert_eq!(
            scanner.try_set_scan(scan_at(500)),
            Err(ValidationError::TimestampRegression {
                published_ms: 1_000,
                incoming_ms: 500
            })
        );
        assert_eq!(scanner.latest_scan().unwrap().timestamp_ms(), 1_000);
        assert_eq!(scanner.health().last_update_ms, 1_000);
        // Equal timestamps are non-decreasing.
        assert!(scanner.try_set_scan(scan_at(1_000)).is_ok());
    }

    #[test]
    fn try_set_scan_rejects_invalid_scan() {
        let mut scanner = StubScanner::new("lidar", ScannerType::Lidar2D, 15.0);
        let mut bad = well_formed_laser_scan();
        bad.angle_min = 1.0;
        bad.angle_max = -1.0;
        assert!(matches!(
            scanner.try_set_scan(ScanData::Scan2D(bad)),
            Err(ValidationError::InvalidAngleRange { .. })
        ));
        assert!(scanner.latest_scan().is_none());
    }

    #[test]
    #[should_panic(expected = "timestamp regression")]
    fn set_scan_panics_on_timestamp_regression_in_debug() {
        let mut scanner = StubScanner::new("lidar", ScannerType::Lidar2D, 15.0);
        scanner.set_scan(scan_at(1_000));
        scanner.set_scan(scan_at(500));
    }

    #[test]
    #[should_panic(expected = "timestamp regression")]
    fn update_scan_panics_on_timestamp_regression_in_debug() {
        let mut scanner = StubScanner::new("lidar", ScannerType::Lidar2D, 15.0);
        scanner.update_scan(scan_at(1_000));
        scanner.update_scan(scan_at(500));
    }

    #[test]
    #[should_panic(expected = "failed validation")]
    fn set_scan_panics_on_invalid_scan_in_debug() {
        let mut scanner = StubScanner::new("lidar", ScannerType::Lidar2D, 15.0);
        let mut bad = well_formed_laser_scan();
        bad.angle_min = 1.0;
        bad.angle_max = -1.0;
        scanner.set_scan(ScanData::Scan2D(bad));
    }

    #[test]
    #[should_panic(expected = "failed validation")]
    fn update_scan_panics_on_invalid_scan_in_debug() {
        let mut scanner = StubScanner::new("lidar", ScannerType::Lidar2D, 15.0);
        let mut bad = well_formed_laser_scan();
        bad.angle_min = 1.0;
        bad.angle_max = -1.0;
        scanner.update_scan(ScanData::Scan2D(bad));
    }

    // ── MountingPosition ──────────────────────────────────────────────

    #[test]
    fn mounting_position_origin() {
        let m = MountingPosition::ORIGIN;
        // RATIONALE: bit-exact sentinel — `MountingPosition::ORIGIN` is a
        // `const` with literal `0.0` initializers, so these reads must
        // return the exact bit pattern. Any drift would be a regression
        // in the const definition itself.
        #[allow(clippy::float_cmp)]
        {
            assert_eq!(m.x, 0.0);
            assert_eq!(m.yaw, 0.0);
        }
    }

    #[test]
    fn mounting_to_matrix_identity() {
        let m = MountingPosition::ORIGIN.to_matrix();
        for (i, row) in m.iter().enumerate() {
            for (j, &v) in row.iter().enumerate() {
                let expected = if i == j { 1.0 } else { 0.0 };
                assert!((v - expected).abs() < 1e-12, "m[{i}][{j}] = {v}");
            }
        }
    }

    #[test]
    fn mounting_to_matrix_translation_only() {
        let m = MountingPosition::new(1.0, 2.0, 3.0, 0.0).to_matrix();
        assert!((m[0][3] - 1.0).abs() < 1e-12);
        assert!((m[1][3] - 2.0).abs() < 1e-12);
        assert!((m[2][3] - 3.0).abs() < 1e-12);
    }

    #[test]
    fn mounting_to_matrix_rotation_only_quarter_turn_ccw() {
        let m = MountingPosition::new(0.0, 0.0, 0.0, std::f64::consts::FRAC_PI_2).to_matrix();
        // R_z(π/2): [[0, -1, 0, 0], [1, 0, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]]
        assert!(m[0][0].abs() < 1e-12);
        assert!((m[0][1] - (-1.0)).abs() < 1e-12);
        assert!((m[1][0] - 1.0).abs() < 1e-12);
        assert!(m[1][1].abs() < 1e-12);
    }

    #[test]
    fn mounting_transform_point_rotation_then_translation() {
        // Sensor mounted at (1, 0, 0) in base_link, rotated π/2 CCW.
        let m = MountingPosition::new(1.0, 0.0, 0.0, std::f64::consts::FRAC_PI_2);
        // Point (1, 0, 0) in the sensor frame: rotate → (0, 1, 0), then translate → (1, 1, 0).
        let p = m.transform_point([1.0, 0.0, 0.0]);
        assert!(p[0].abs() < 1e-12 + 1.0); // x ≈ 1
        assert!((p[0] - 1.0).abs() < 1e-12);
        assert!((p[1] - 1.0).abs() < 1e-12);
        assert!(p[2].abs() < 1e-12);
    }

    #[test]
    fn mounting_transform_round_trip() {
        let m = MountingPosition::new(1.5, -0.75, 0.3, 0.7);
        for p in [[1.0, 2.0, 0.0], [-3.0, 0.5, 1.2], [0.0, 0.0, 0.0]] {
            let base = m.transform_point(p);
            let back = m.inverse_transform_point(base);
            for i in 0..3 {
                assert!(
                    (back[i] - p[i]).abs() < 1e-12,
                    "round-trip mismatch at index {i}: {} vs {}",
                    back[i],
                    p[i]
                );
            }
        }
    }

    // ── Validation ────────────────────────────────────────────────────

    #[test]
    fn validate_laser_scan_ok() {
        assert_eq!(well_formed_laser_scan().validate(), Ok(()));
    }

    #[test]
    fn validate_laser_scan_allows_empty_ranges() {
        let mut s = well_formed_laser_scan();
        s.ranges.clear();
        s.intensities = None;
        assert_eq!(s.validate(), Ok(()));
    }

    #[test]
    fn validate_laser_scan_allows_nan_range_values() {
        let mut s = well_formed_laser_scan();
        s.ranges = vec![1.0, f64::NAN, f64::INFINITY, 4.0];
        s.intensities = Some(vec![0.1, 0.0, 0.0, 0.4]);
        assert_eq!(s.validate(), Ok(()));
    }

    #[test]
    fn validate_laser_scan_rejects_reversed_angles() {
        let mut s = well_formed_laser_scan();
        s.angle_min = 1.0;
        s.angle_max = -1.0;
        assert!(matches!(
            s.validate(),
            Err(ValidationError::InvalidAngleRange { .. })
        ));
    }

    #[test]
    fn validate_laser_scan_rejects_non_positive_increment() {
        let mut s = well_formed_laser_scan();
        s.angle_increment = 0.0;
        assert!(matches!(
            s.validate(),
            Err(ValidationError::InvalidAngleIncrement(_))
        ));
        s.angle_increment = -0.1;
        assert!(matches!(
            s.validate(),
            Err(ValidationError::InvalidAngleIncrement(_))
        ));
    }

    #[test]
    fn validate_laser_scan_rejects_nan_metadata() {
        let mut s = well_formed_laser_scan();
        s.angle_min = f64::NAN;
        assert!(matches!(
            s.validate(),
            Err(ValidationError::NonFiniteMetadata {
                field: "angle_min",
                ..
            })
        ));
    }

    #[test]
    fn validate_laser_scan_rejects_intensities_length_mismatch() {
        let mut s = well_formed_laser_scan();
        s.intensities = Some(vec![0.1, 0.2]);
        assert!(matches!(
            s.validate(),
            Err(ValidationError::IntensitiesLengthMismatch {
                ranges: 4,
                intensities: 2,
            })
        ));
    }

    #[test]
    fn validate_laser_scan_rejects_ranges_count_mismatch() {
        let mut s = well_formed_laser_scan();
        // Sweep spans π with increment ~1.047 → expected ~4 rays. Give 10.
        s.ranges = vec![0.0; 10];
        s.intensities = None;
        assert!(matches!(
            s.validate(),
            Err(ValidationError::RangesCountMismatch { .. })
        ));
    }

    #[test]
    fn validate_laser_scan_tolerates_one_sample_rounding() {
        let mut s = well_formed_laser_scan();
        // Nominal 4 rays; drivers that trim one boundary sample publish 3.
        s.ranges = vec![1.0, 2.0, 3.0];
        s.intensities = Some(vec![0.1, 0.2, 0.3]);
        assert_eq!(s.validate(), Ok(()));
        // And one extra sample on the other side is also accepted.
        s.ranges = vec![1.0, 2.0, 3.0, 4.0, 5.0];
        s.intensities = Some(vec![0.1, 0.2, 0.3, 0.4, 0.5]);
        assert_eq!(s.validate(), Ok(()));
    }

    #[test]
    fn validate_laser_scan_rejects_negative_range_min() {
        let mut s = well_formed_laser_scan();
        s.range_min = -0.01;
        assert!(matches!(
            s.validate(),
            Err(ValidationError::InvalidRangeBounds { .. })
        ));
    }

    #[test]
    fn validate_laser_scan_rejects_inverted_range_bounds() {
        let mut s = well_formed_laser_scan();
        s.range_min = 10.0;
        s.range_max = 5.0;
        assert!(matches!(
            s.validate(),
            Err(ValidationError::InvalidRangeBounds { .. })
        ));
    }

    #[test]
    fn validate_laser_scan_rejects_negative_scan_time() {
        let mut s = well_formed_laser_scan();
        s.scan_time_ms = -1.0;
        assert!(matches!(
            s.validate(),
            Err(ValidationError::InvalidScanTime(_))
        ));
        s.scan_time_ms = f64::NAN;
        assert!(matches!(
            s.validate(),
            Err(ValidationError::InvalidScanTime(_))
        ));
    }

    #[test]
    fn validate_point_cloud_dense_contract_ok() {
        let cloud = PointCloud3D {
            points: vec![
                Point3D {
                    x: 1.0,
                    y: 2.0,
                    z: 3.0,
                    intensity: None,
                    ring_id: None,
                },
                Point3D {
                    x: -1.0,
                    y: 0.0,
                    z: 0.5,
                    intensity: None,
                    ring_id: None,
                },
            ],
            is_dense: true,
            scan_time_ms: 100.0,
            timestamp_ms: 500,
        };
        assert_eq!(cloud.validate(), Ok(()));
    }

    #[test]
    fn validate_point_cloud_dense_contract_violated() {
        let cloud = PointCloud3D {
            points: vec![
                Point3D {
                    x: 1.0,
                    y: 2.0,
                    z: 3.0,
                    intensity: None,
                    ring_id: None,
                },
                Point3D {
                    x: f64::NAN,
                    y: 0.0,
                    z: 0.0,
                    intensity: None,
                    ring_id: None,
                },
            ],
            is_dense: true,
            scan_time_ms: 100.0,
            timestamp_ms: 500,
        };
        assert_eq!(
            cloud.validate(),
            Err(ValidationError::DenseContractViolated { index: 1 })
        );
    }

    #[test]
    fn validate_point_cloud_sparse_allows_nan() {
        let cloud = PointCloud3D {
            points: vec![Point3D {
                x: f64::NAN,
                y: f64::NAN,
                z: f64::NAN,
                intensity: None,
                ring_id: None,
            }],
            is_dense: false,
            scan_time_ms: 100.0,
            timestamp_ms: 500,
        };
        assert_eq!(cloud.validate(), Ok(()));
    }

    #[test]
    fn validate_depth_image_ok() {
        assert_eq!(well_formed_depth_image().validate(), Ok(()));
    }

    #[test]
    fn validate_depth_image_allows_nan_depths() {
        let mut img = well_formed_depth_image();
        img.depths[3] = f64::NAN;
        img.depths[7] = f64::NAN;
        assert_eq!(img.validate(), Ok(()));
    }

    #[test]
    fn validate_depth_image_rejects_zero_dimension() {
        let mut img = well_formed_depth_image();
        img.width = 0;
        assert!(matches!(
            img.validate(),
            Err(ValidationError::ZeroImageDimension { .. })
        ));
    }

    #[test]
    fn validate_depth_image_rejects_depths_length_mismatch() {
        let mut img = well_formed_depth_image();
        img.depths.push(1.0);
        assert!(matches!(
            img.validate(),
            Err(ValidationError::DepthsLengthMismatch {
                expected: 12,
                actual: 13
            })
        ));
    }

    #[test]
    fn validate_depth_image_rejects_intensity_length_mismatch() {
        let mut img = well_formed_depth_image();
        img.intensity = Some(vec![0; 10]);
        assert!(matches!(
            img.validate(),
            Err(ValidationError::IntensityLengthMismatch {
                expected: 12,
                actual: 10
            })
        ));
    }

    #[test]
    fn validate_depth_image_rejects_invalid_intrinsics() {
        let mut img = well_formed_depth_image();
        img.intrinsics.fx = 0.0;
        assert!(matches!(
            img.validate(),
            Err(ValidationError::InvalidIntrinsics { .. })
        ));
        img.intrinsics = CameraIntrinsics {
            fx: 500.0,
            fy: 500.0,
            cx: f64::NAN,
            cy: 1.5,
        };
        assert!(matches!(
            img.validate(),
            Err(ValidationError::InvalidIntrinsics { .. })
        ));
    }

    #[test]
    fn depth_image_pixel_to_point_center() {
        let img = well_formed_depth_image();
        // cx=2.0, cy=1.5, depth at (u=2, v=1) is 1.0.
        // x = (2 - 2) * 1 / 500 = 0
        // y = (1 - 1.5) * 1 / 500 = -0.001
        let p = img
            .pixel_to_point(2, 1)
            .expect("in-bounds with finite depth");
        assert!(p.x.abs() < 1e-12);
        assert!((p.y - (-0.001)).abs() < 1e-12);
        assert!((p.z - 1.0).abs() < 1e-12);
    }

    #[test]
    fn depth_image_pixel_to_point_oob_returns_none() {
        let img = well_formed_depth_image();
        assert!(img.pixel_to_point(4, 0).is_none());
        assert!(img.pixel_to_point(0, 3).is_none());
    }

    #[test]
    fn depth_image_pixel_to_point_invalid_depth_returns_none() {
        let mut img = well_formed_depth_image();
        img.depths[0] = f64::NAN;
        assert!(img.pixel_to_point(0, 0).is_none());
        img.depths[1] = 0.0;
        assert!(img.pixel_to_point(1, 0).is_none());
        img.depths[2] = -1.0;
        assert!(img.pixel_to_point(2, 0).is_none());
    }

    #[test]
    fn scan_data_validate_delegates() {
        assert_eq!(sample_scan_2d().validate(), Ok(()));
    }

    #[test]
    fn scan_data_validate_surfaces_error() {
        let bad = ScanData::Scan2D(LaserScan2D {
            ranges: vec![],
            intensities: None,
            angle_min: 1.0,
            angle_max: -1.0,
            angle_increment: 0.1,
            range_min: 0.0,
            range_max: 10.0,
            scan_time_ms: 10.0,
            timestamp_ms: 0,
            safety_status: None,
        });
        assert!(matches!(
            bad.validate(),
            Err(ValidationError::InvalidAngleRange { .. })
        ));
    }
}
