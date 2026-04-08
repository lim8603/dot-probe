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

use crate::types::{
    ImuCapability, ImuData, ScanData, ScannerType, SensorHealth,
};

// ── Scanner Port ──────────────────────────────────────────────────────

/// Read-only interface to a laser scanner / depth sensor.
///
/// Implementations: device-specific drivers (MS-010), virtual sensors
/// (MS-006), test stubs.
pub trait ScannerPort: Send + Sync {
    /// Unique device identifier (e.g., "lidar_front", "safety_rear").
    fn device_id(&self) -> &str;

    /// Hardware category of this scanner.
    fn scanner_type(&self) -> ScannerType;

    /// Nominal scan update rate in Hz.
    fn update_rate_hz(&self) -> f64;

    /// Latest scan data. `None` if no data has been received yet.
    fn latest_scan(&self) -> Option<&ScanData>;

    /// Current health/freshness status.
    fn health(&self) -> SensorHealth;
}

// ── IMU Port ──────────────────────────────────────────────────────────

/// Read-only interface to an IMU sensor.
///
/// Implementations: device-specific drivers (MS-010), virtual IMU
/// (MS-006), test stubs.
pub trait ImuPort: Send + Sync {
    /// Unique device identifier (e.g., "imu_main", "imu_backup").
    fn device_id(&self) -> &str;

    /// Capability flags — what data fields this IMU provides.
    /// Algorithms check this once at initialization.
    fn capabilities(&self) -> ImuCapability;

    /// Nominal update rate in Hz.
    fn update_rate_hz(&self) -> f64;

    /// Latest IMU reading. `None` if no data has been received yet.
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

    /// Inject scan data (for test setup).
    pub fn set_scan(&mut self, scan: ScanData) {
        let ts = scan.timestamp_ms();
        self.scan = Some(scan);
        self.health = SensorHealth::ok(ts);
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
    fn device_id(&self) -> &str { &self.id }
    fn scanner_type(&self) -> ScannerType { self.scanner_type }
    fn update_rate_hz(&self) -> f64 { self.rate_hz }
    fn latest_scan(&self) -> Option<&ScanData> { self.scan.as_ref() }
    fn health(&self) -> SensorHealth { self.health }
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
    pub fn set_reading(&mut self, reading: ImuData) {
        self.health = SensorHealth::ok(reading.timestamp_ms);
        self.reading = Some(reading);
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
    fn device_id(&self) -> &str { &self.id }
    fn capabilities(&self) -> ImuCapability { self.capabilities }
    fn update_rate_hz(&self) -> f64 { self.rate_hz }
    fn latest_reading(&self) -> Option<&ImuData> { self.reading.as_ref() }
    fn health(&self) -> SensorHealth { self.health }
}

// ── Tests ─────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{
        CameraIntrinsics, DepthImage, LaserScan2D, Point3D, PointCloud3D,
        SafetyFieldStatus, SensorStatus,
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
            ScannerType::Lidar2D, ScannerType::Lidar3D, ScannerType::SolidState3D,
            ScannerType::SafetyScanner, ScannerType::ToFCamera,
        ] {
            let s = StubScanner::new("test", st, 10.0);
            assert_eq!(s.scanner_type(), st);
        }
    }

    #[test]
    fn stub_imu_6dof() {
        let imu = StubImu::new_6dof("imu_main", 200.0);
        assert_eq!(imu.device_id(), "imu_main");
        assert!(imu.capabilities().contains(ImuCapability::GYROSCOPE | ImuCapability::ACCELEROMETER));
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
        let scanner: Box<dyn ScannerPort> = Box::new(
            StubScanner::new("dyn_test", ScannerType::Lidar2D, 15.0),
        );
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
        let h = SensorHealth { status: SensorStatus::Stale, last_update_ms: 100, error_count: 0 };
        assert!(h.is_usable());
    }

    #[test]
    fn sensor_health_error_not_usable() {
        let h = SensorHealth { status: SensorStatus::Error, last_update_ms: 0, error_count: 3 };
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
    fn imu_capability_empty_and_all() {
        assert!(!ImuCapability::empty().contains(ImuCapability::GYROSCOPE));
        assert!(ImuCapability::all().contains(ImuCapability::ORIENTATION));
    }

    #[test]
    fn imu_capability_bits() {
        assert_eq!((ImuCapability::GYROSCOPE | ImuCapability::ACCELEROMETER).bits(), 3);
    }

    #[test]
    fn scan_data_timestamp() {
        assert_eq!(sample_scan_2d().timestamp_ms(), 1000);
    }

    #[test]
    fn laser_scan_2d_no_return() {
        let scan = LaserScan2D {
            ranges: vec![1.5, f64::INFINITY, 2.0], intensities: None,
            angle_min: 0.0, angle_max: std::f64::consts::PI,
            angle_increment: std::f64::consts::FRAC_PI_2,
            range_min: 0.05, range_max: 30.0, scan_time_ms: 66.7,
            timestamp_ms: 100, safety_status: None,
        };
        assert!(scan.ranges[1].is_infinite());
    }

    #[test]
    fn safety_field_status() {
        let s = SafetyFieldStatus { protective_violated: true, warning_violated: false, contamination_level: 1 };
        assert!(s.protective_violated);
    }

    #[test]
    fn point_cloud_3d_basic() {
        let cloud = PointCloud3D {
            points: vec![
                Point3D { x: 1.0, y: 0.0, z: 0.5, intensity: Some(0.9), ring_id: Some(0) },
                Point3D { x: 2.0, y: 1.0, z: 0.3, intensity: None, ring_id: None },
            ],
            is_dense: true, scan_time_ms: 100.0, timestamp_ms: 2000,
        };
        assert_eq!(ScanData::Cloud3D(cloud).timestamp_ms(), 2000);
    }

    #[test]
    fn depth_image_basic() {
        let img = DepthImage {
            width: 2, height: 2, depths: vec![1.0, 1.5, 2.0, f64::NAN],
            intrinsics: CameraIntrinsics { fx: 500.0, fy: 500.0, cx: 320.0, cy: 240.0 },
            intensity: None, timestamp_ms: 3000,
        };
        assert_eq!(ScanData::Depth(img).timestamp_ms(), 3000);
    }

    #[test]
    fn mounting_position_origin() {
        use crate::types::MountingPosition;
        let m = MountingPosition::ORIGIN;
        assert_eq!(m.x, 0.0);
        assert_eq!(m.yaw, 0.0);
    }
}
