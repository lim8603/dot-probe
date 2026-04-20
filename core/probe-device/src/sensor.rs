//! Sensor Port Traits — minimal interfaces for localization and perception.
//!
//! TASK-034 scope: read-only sensor interfaces consumed by algorithm ports.
//! Full device lifecycle (`Connectable`, `DeviceDriver`) is MS-010 scope.
//!
//! # Design
//!
//! ```text
//! ┌─────────────────┐     watch channel     ┌──────────────────────┐
//! │  Sensor Driver   │ ──────────────────▶  │  Algorithm Port       │
//! │  (MS-010 scope)  │                      │  (Localization, etc.) │
//! │  writes ScanData │                      │  reads via trait       │
//! └─────────────────┘                      └──────────────────────┘
//! ```
//!
//! Traits define **what data** algorithms can consume, not **how** the
//! sensor connects or refreshes. Connection management comes in MS-010.

use crate::types::{ImuCapability, ImuData, ScanData, ScannerType, SensorHealth};

// ── Scanner Port ──────────────────────────────────────────────────────

/// Read-only interface to a laser scanner / depth sensor.
///
/// Implementations: device-specific drivers (MS-010), virtual sensors
/// (MS-006), test stubs.
///
/// # Contract
///
/// Implementations MUST publish only scans that pass [`ScanData::validate`].
/// Timestamps returned from consecutive `latest_scan()` calls MUST be
/// monotonically non-decreasing — drivers enforce this by dropping or
/// correcting out-of-order samples before publish.
pub trait ScannerPort: Send + Sync {
    /// Unique device identifier (e.g., "`lidar_front`", "`safety_rear`").
    fn device_id(&self) -> &str;

    /// Hardware category of this scanner.
    fn scanner_type(&self) -> ScannerType;

    /// Nominal scan update rate in Hz.
    fn update_rate_hz(&self) -> f64;

    /// Latest scan data. `None` if no data has been received yet.
    ///
    /// Implementations guarantee the returned scan has already passed
    /// [`ScanData::validate`].
    fn latest_scan(&self) -> Option<&ScanData>;

    /// Current health/freshness status.
    fn health(&self) -> SensorHealth;
}

// ── IMU Port ──────────────────────────────────────────────────────────

/// Read-only interface to an IMU sensor.
///
/// Implementations: device-specific drivers (MS-010), virtual IMU
/// (MS-006), test stubs.
///
/// # Contract
///
/// Every field declared in [`capabilities`](Self::capabilities) MUST be
/// populated (`Some(_)`) on every reading returned by
/// [`latest_reading`](Self::latest_reading). Use
/// [`ImuData::validate_for_capabilities`] on the driver side before publish.
pub trait ImuPort: Send + Sync {
    /// Unique device identifier (e.g., "`imu_main`", "`imu_backup`").
    fn device_id(&self) -> &str;

    /// Capability flags — what data fields this IMU provides.
    /// Algorithms check this once at initialization.
    fn capabilities(&self) -> ImuCapability;

    /// Nominal update rate in Hz.
    fn update_rate_hz(&self) -> f64;

    /// Latest IMU reading. `None` if no data has been received yet.
    ///
    /// Implementations guarantee every field declared by
    /// [`capabilities`](Self::capabilities) is `Some(_)`.
    fn latest_reading(&self) -> Option<&ImuData>;

    /// Current health/freshness status.
    fn health(&self) -> SensorHealth;
}

// ── Stub Implementations ──────────────────────────────────────────────

/// Stub 2D scanner — returns a configurable static scan.
///
/// Used for unit tests and simulation until real drivers (MS-010).
#[derive(Debug)]
pub struct StubScanner {
    id: String,
    scanner_type: ScannerType,
    rate_hz: f64,
    scan: Option<ScanData>,
    health: SensorHealth,
}

impl StubScanner {
    /// Create a stub with no initial scan data.
    #[must_use]
    pub fn new(id: impl Into<String>, scanner_type: ScannerType, rate_hz: f64) -> Self {
        Self {
            id: id.into(),
            scanner_type,
            rate_hz,
            scan: None,
            health: SensorHealth::ok(0),
        }
    }

    /// Inject scan data AND reset health to `Ok` (for test setup).
    ///
    /// This is the appropriate call when simulating a fresh, successful
    /// sensor read: the scan is published and the health state is
    /// unconditionally re-initialised to `SensorHealth::ok(timestamp)`.
    ///
    /// If the test needs to preserve a previously injected degraded
    /// health state (e.g., to verify a `Stale` annotation survives a
    /// subsequent scan arrival), use [`update_scan`](Self::update_scan)
    /// instead — that variant only bumps the `last_update_ms` field.
    pub fn set_scan(&mut self, scan: ScanData) {
        let ts = scan.timestamp_ms();
        self.scan = Some(scan);
        self.health = SensorHealth::ok(ts);
    }

    /// Inject scan data while preserving the current `SensorStatus`.
    ///
    /// Only `last_update_ms` is refreshed from the incoming scan; the
    /// `status` and `error_count` fields are left intact. Use this when
    /// modelling a sensor that is still publishing data but whose health
    /// state was marked degraded by an out-of-band check (staleness
    /// monitor, self-test failure, etc.).
    pub fn update_scan(&mut self, scan: ScanData) {
        let ts = scan.timestamp_ms();
        self.scan = Some(scan);
        self.health.last_update_ms = ts;
    }

    /// Update health status (for test setup).
    pub fn set_health(&mut self, health: SensorHealth) {
        self.health = health;
    }

    /// Clear scan data (simulate sensor disconnection).
    pub fn clear(&mut self) {
        self.scan = None;
    }
}

impl ScannerPort for StubScanner {
    fn device_id(&self) -> &str {
        &self.id
    }
    fn scanner_type(&self) -> ScannerType {
        self.scanner_type
    }
    fn update_rate_hz(&self) -> f64 {
        self.rate_hz
    }
    fn latest_scan(&self) -> Option<&ScanData> {
        self.scan.as_ref()
    }
    fn health(&self) -> SensorHealth {
        self.health
    }
}

/// Stub IMU — returns configurable static readings.
///
/// Used for unit tests and simulation until real drivers (MS-010).
#[derive(Debug)]
pub struct StubImu {
    id: String,
    capabilities: ImuCapability,
    rate_hz: f64,
    reading: Option<ImuData>,
    health: SensorHealth,
}

impl StubImu {
    /// Create a 6-DOF stub (gyro + accel) with no initial data.
    #[must_use]
    pub fn new_6dof(id: impl Into<String>, rate_hz: f64) -> Self {
        Self {
            id: id.into(),
            capabilities: ImuCapability::GYROSCOPE | ImuCapability::ACCELEROMETER,
            rate_hz,
            reading: None,
            health: SensorHealth::ok(0),
        }
    }

    /// Create an AHRS stub (gyro + accel + orientation) with no initial data.
    #[must_use]
    pub fn new_ahrs(id: impl Into<String>, rate_hz: f64) -> Self {
        Self {
            id: id.into(),
            capabilities: ImuCapability::GYROSCOPE
                | ImuCapability::ACCELEROMETER
                | ImuCapability::ORIENTATION,
            rate_hz,
            reading: None,
            health: SensorHealth::ok(0),
        }
    }

    /// Create a 9-DOF stub (gyro + accel + magnetometer) with no initial data.
    #[must_use]
    pub fn new_9dof(id: impl Into<String>, rate_hz: f64) -> Self {
        Self {
            id: id.into(),
            capabilities: ImuCapability::GYROSCOPE
                | ImuCapability::ACCELEROMETER
                | ImuCapability::MAGNETOMETER,
            rate_hz,
            reading: None,
            health: SensorHealth::ok(0),
        }
    }

    /// Create a stub with custom capabilities.
    #[must_use]
    pub fn with_capabilities(
        id: impl Into<String>,
        capabilities: ImuCapability,
        rate_hz: f64,
    ) -> Self {
        Self {
            id: id.into(),
            capabilities,
            rate_hz,
            reading: None,
            health: SensorHealth::ok(0),
        }
    }

    /// Inject IMU reading (for test setup).
    ///
    /// # Panics
    ///
    /// Panics in debug builds if `reading` omits any field declared by the
    /// stub's configured capabilities. In release builds, the reading is
    /// stored as-is — callers that want the check in release should call
    /// [`try_set_reading`](Self::try_set_reading) instead.
    pub fn set_reading(&mut self, reading: ImuData) {
        debug_assert!(
            reading.validate_for_capabilities(self.capabilities).is_ok(),
            "StubImu `{}`: reading violates capability contract: {:?}",
            self.id,
            reading.validate_for_capabilities(self.capabilities),
        );
        self.health = SensorHealth::ok(reading.timestamp_ms);
        self.reading = Some(reading);
    }

    /// Fallible variant of [`set_reading`](Self::set_reading).
    ///
    /// Returns the capability contract violation as an error instead of
    /// panicking. Useful when driving the stub from external JSON fixtures.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError::MissingCapabilityField`] if `reading` omits
    /// any field declared by the stub's capabilities.
    pub fn try_set_reading(
        &mut self,
        reading: ImuData,
    ) -> Result<(), crate::error::ValidationError> {
        reading.validate_for_capabilities(self.capabilities)?;
        self.health = SensorHealth::ok(reading.timestamp_ms);
        self.reading = Some(reading);
        Ok(())
    }

    /// Update health status (for test setup).
    pub fn set_health(&mut self, health: SensorHealth) {
        self.health = health;
    }

    /// Clear reading (simulate sensor disconnection).
    pub fn clear(&mut self) {
        self.reading = None;
    }
}

impl ImuPort for StubImu {
    fn device_id(&self) -> &str {
        &self.id
    }
    fn capabilities(&self) -> ImuCapability {
        self.capabilities
    }
    fn update_rate_hz(&self) -> f64 {
        self.rate_hz
    }
    fn latest_reading(&self) -> Option<&ImuData> {
        self.reading.as_ref()
    }
    fn health(&self) -> SensorHealth {
        self.health
    }
}

// ── Tests ─────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{
        CameraIntrinsics, DepthImage, LaserScan2D, Point3D, PointCloud3D, SafetyFieldStatus,
        SensorStatus,
    };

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

    fn sample_imu_reading() -> ImuData {
        ImuData {
            angular_velocity: Some([0.01, -0.02, 0.1]),
            linear_acceleration: Some([0.0, 0.0, 9.81]),
            magnetic_field: None,
            orientation: None,
            timestamp_ms: 500,
        }
    }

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
    fn stub_imu_6dof() {
        let imu = StubImu::new_6dof("imu_main", 200.0);
        assert_eq!(imu.device_id(), "imu_main");
        assert!(
            imu.capabilities()
                .contains(ImuCapability::GYROSCOPE | ImuCapability::ACCELEROMETER)
        );
        assert!(!imu.capabilities().contains(ImuCapability::MAGNETOMETER));
        assert!(!imu.capabilities().contains(ImuCapability::ORIENTATION));
    }

    #[test]
    fn stub_imu_ahrs() {
        let imu = StubImu::new_ahrs("imu_ahrs", 400.0);
        assert!(imu.capabilities().contains(ImuCapability::ORIENTATION));
        assert!(!imu.capabilities().contains(ImuCapability::MAGNETOMETER));
    }

    #[test]
    fn stub_imu_9dof() {
        let imu = StubImu::new_9dof("imu_9d", 100.0);
        assert!(imu.capabilities().contains(ImuCapability::MAGNETOMETER));
        assert!(!imu.capabilities().contains(ImuCapability::ORIENTATION));
    }

    #[test]
    fn stub_imu_inject_reading() {
        let mut imu = StubImu::new_6dof("imu", 200.0);
        imu.set_reading(sample_imu_reading());
        let r = imu.latest_reading().unwrap();
        assert_eq!(r.timestamp_ms, 500);
        assert_eq!(imu.health().last_update_ms, 500);
    }

    #[test]
    fn stub_imu_clear() {
        let mut imu = StubImu::new_6dof("imu", 200.0);
        imu.set_reading(sample_imu_reading());
        imu.clear();
        assert!(imu.latest_reading().is_none());
    }

    #[test]
    fn stub_imu_custom_capabilities() {
        let caps = ImuCapability::GYROSCOPE | ImuCapability::ORIENTATION;
        let imu = StubImu::with_capabilities("custom", caps, 100.0);
        assert!(imu.capabilities().contains(ImuCapability::GYROSCOPE));
        assert!(!imu.capabilities().contains(ImuCapability::ACCELEROMETER));
    }

    #[test]
    fn scanner_trait_object_safe() {
        let scanner: Box<dyn ScannerPort> =
            Box::new(StubScanner::new("dyn_test", ScannerType::Lidar2D, 15.0));
        assert_eq!(scanner.device_id(), "dyn_test");
    }

    #[test]
    fn imu_trait_object_safe() {
        let imu: Box<dyn ImuPort> = Box::new(StubImu::new_6dof("dyn_imu", 200.0));
        assert!(imu.capabilities().contains(ImuCapability::GYROSCOPE));
    }

    #[test]
    fn sensor_health_ok_is_usable() {
        let h = SensorHealth::ok(100);
        assert!(h.is_usable());
        assert_eq!(h.error_count, 0);
    }

    #[test]
    fn sensor_health_stale_is_usable() {
        let h = SensorHealth {
            status: SensorStatus::Stale,
            last_update_ms: 100,
            error_count: 0,
        };
        assert!(h.is_usable());
    }

    #[test]
    fn sensor_health_error_not_usable() {
        let h = SensorHealth {
            status: SensorStatus::Error,
            last_update_ms: 0,
            error_count: 3,
        };
        assert!(!h.is_usable());
    }

    #[test]
    fn imu_capability_bitwise_ops() {
        let gyro_accel = ImuCapability::GYROSCOPE | ImuCapability::ACCELEROMETER;
        assert!(gyro_accel.contains(ImuCapability::GYROSCOPE));
        assert!(!gyro_accel.contains(ImuCapability::MAGNETOMETER));
        assert!(gyro_accel.intersects(ImuCapability::GYROSCOPE));
        assert!(!gyro_accel.intersects(ImuCapability::ORIENTATION));
    }

    #[test]
    fn imu_capability_not_masks_to_declared_bits() {
        let none = !ImuCapability::all();
        assert_eq!(none.bits(), 0);
        let without_gyro = !ImuCapability::GYROSCOPE;
        // Only the three remaining declared capabilities remain set.
        let expected =
            ImuCapability::ACCELEROMETER | ImuCapability::MAGNETOMETER | ImuCapability::ORIENTATION;
        assert_eq!(without_gyro, expected);
    }

    #[test]
    fn imu_capability_subtraction() {
        let all = ImuCapability::all();
        let without_mag = all - ImuCapability::MAGNETOMETER;
        assert!(without_mag.contains(ImuCapability::GYROSCOPE));
        assert!(without_mag.contains(ImuCapability::ACCELEROMETER));
        assert!(without_mag.contains(ImuCapability::ORIENTATION));
        assert!(!without_mag.contains(ImuCapability::MAGNETOMETER));
    }

    #[test]
    fn imu_capability_sub_is_self_minus_intersection() {
        let a = ImuCapability::GYROSCOPE | ImuCapability::ACCELEROMETER;
        let b = ImuCapability::ACCELEROMETER | ImuCapability::MAGNETOMETER;
        // a − b should drop ACCELEROMETER (present in both) and leave GYROSCOPE.
        assert_eq!(a - b, ImuCapability::GYROSCOPE);
    }

    #[test]
    fn imu_capability_empty_and_all() {
        assert!(!ImuCapability::empty().contains(ImuCapability::GYROSCOPE));
        assert!(ImuCapability::all().contains(ImuCapability::ORIENTATION));
    }

    #[test]
    fn imu_capability_bits() {
        assert_eq!(
            (ImuCapability::GYROSCOPE | ImuCapability::ACCELEROMETER).bits(),
            3
        );
    }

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

    #[test]
    fn mounting_position_origin() {
        use crate::types::MountingPosition;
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

    // ── S4.1: MountingPosition transform ────────────────────────────

    #[test]
    fn mounting_to_matrix_identity() {
        use crate::types::MountingPosition;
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
        use crate::types::MountingPosition;
        let m = MountingPosition::new(1.0, 2.0, 3.0, 0.0).to_matrix();
        assert!((m[0][3] - 1.0).abs() < 1e-12);
        assert!((m[1][3] - 2.0).abs() < 1e-12);
        assert!((m[2][3] - 3.0).abs() < 1e-12);
    }

    #[test]
    fn mounting_to_matrix_rotation_only_quarter_turn_ccw() {
        use crate::types::MountingPosition;
        let m = MountingPosition::new(0.0, 0.0, 0.0, std::f64::consts::FRAC_PI_2).to_matrix();
        // R_z(π/2): [[0, -1, 0, 0], [1, 0, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]]
        assert!(m[0][0].abs() < 1e-12);
        assert!((m[0][1] - (-1.0)).abs() < 1e-12);
        assert!((m[1][0] - 1.0).abs() < 1e-12);
        assert!(m[1][1].abs() < 1e-12);
    }

    #[test]
    fn mounting_transform_point_rotation_then_translation() {
        use crate::types::MountingPosition;
        // Sensor mounted at (1, 0, 0) in base_link, rotated π/2 CCW.
        let m = MountingPosition::new(1.0, 0.0, 0.0, std::f64::consts::FRAC_PI_2);
        // Point (1, 0, 0) in the sensor frame: rotate → (0, 1, 0), then translate → (1, 1, 0).
        let p = m.transform_point([1.0, 0.0, 0.0]);
        assert!(p[0].abs() < 1e-12 + 1.0); // x ≈ 1
        assert!((p[0] - 1.0).abs() < 1e-12);
        assert!((p[1] - 1.0).abs() < 1e-12);
        assert!(p[2].abs() < 1e-12);
    }

    // ── S5.3: set_scan vs update_scan health interaction ────────────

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

    // ── S5.4: timestamp monotonicity tests ──────────────────────────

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

    #[test]
    fn mounting_transform_round_trip() {
        use crate::types::MountingPosition;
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

    // ── Validation (S1.1) ──────────────────────────────────────────

    use crate::error::ValidationError;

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

    // ── Capability contract (S1.2) ─────────────────────────────────

    #[test]
    fn imu_validate_for_capabilities_ok() {
        let reading = ImuData {
            angular_velocity: Some([0.0, 0.0, 0.0]),
            linear_acceleration: Some([0.0, 0.0, 9.81]),
            magnetic_field: None,
            orientation: None,
            timestamp_ms: 0,
        };
        let caps = ImuCapability::GYROSCOPE | ImuCapability::ACCELEROMETER;
        assert_eq!(reading.validate_for_capabilities(caps), Ok(()));
    }

    #[test]
    fn imu_validate_missing_gyroscope() {
        let reading = ImuData {
            angular_velocity: None,
            linear_acceleration: Some([0.0, 0.0, 9.81]),
            magnetic_field: None,
            orientation: None,
            timestamp_ms: 0,
        };
        let caps = ImuCapability::GYROSCOPE | ImuCapability::ACCELEROMETER;
        assert_eq!(
            reading.validate_for_capabilities(caps),
            Err(ValidationError::MissingCapabilityField {
                capability: "GYROSCOPE",
                field: "angular_velocity",
            })
        );
    }

    #[test]
    fn imu_validate_missing_magnetometer() {
        let reading = ImuData {
            angular_velocity: Some([0.0; 3]),
            linear_acceleration: Some([0.0; 3]),
            magnetic_field: None,
            orientation: Some([1.0, 0.0, 0.0, 0.0]),
            timestamp_ms: 0,
        };
        let caps = ImuCapability::all();
        assert_eq!(
            reading.validate_for_capabilities(caps),
            Err(ValidationError::MissingCapabilityField {
                capability: "MAGNETOMETER",
                field: "magnetic_field",
            })
        );
    }

    #[test]
    fn imu_validate_ignores_undeclared_fields() {
        // Extra Some(_) fields without capability declaration are not errors.
        let reading = ImuData {
            angular_velocity: Some([0.0; 3]),
            linear_acceleration: Some([0.0; 3]),
            magnetic_field: Some([0.0; 3]),
            orientation: Some([1.0, 0.0, 0.0, 0.0]),
            timestamp_ms: 0,
        };
        let caps = ImuCapability::GYROSCOPE;
        assert_eq!(reading.validate_for_capabilities(caps), Ok(()));
    }

    #[test]
    fn try_set_reading_rejects_missing_capability() {
        let mut imu = StubImu::new_ahrs("imu", 100.0);
        let bad = ImuData {
            angular_velocity: Some([0.0; 3]),
            linear_acceleration: Some([0.0; 3]),
            magnetic_field: None,
            orientation: None, // declared by AHRS but missing
            timestamp_ms: 1,
        };
        assert!(imu.try_set_reading(bad).is_err());
        assert!(imu.latest_reading().is_none());
    }

    #[test]
    fn try_set_reading_accepts_complete_reading() {
        let mut imu = StubImu::new_ahrs("imu", 100.0);
        let good = ImuData {
            angular_velocity: Some([0.0; 3]),
            linear_acceleration: Some([0.0; 3]),
            magnetic_field: None,
            orientation: Some([1.0, 0.0, 0.0, 0.0]),
            timestamp_ms: 1,
        };
        assert!(imu.try_set_reading(good).is_ok());
        assert!(imu.latest_reading().is_some());
    }

    #[test]
    #[should_panic(expected = "capability contract")]
    fn set_reading_panics_on_missing_capability_in_debug() {
        let mut imu = StubImu::new_6dof("imu", 100.0);
        // GYROSCOPE declared but missing
        let bad = ImuData {
            angular_velocity: None,
            linear_acceleration: Some([0.0; 3]),
            magnetic_field: None,
            orientation: None,
            timestamp_ms: 0,
        };
        imu.set_reading(bad);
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
