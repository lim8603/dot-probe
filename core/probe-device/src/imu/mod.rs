//! IMU Port — trait + types + stub.
//!
//! TASK-034 (MS-004 Phase 4) defined the read-only interface; TASK-081C
//! (MS-010 Phase 1) split it out of the monolithic `sensor.rs` into the
//! four-file slot layout used by BMS / Contactor / Brake, and absorbed
//! the `DeviceInfo` supertrait.
//!
//! # Quick start
//!
//! ```ignore
//! use probe_device::imu::{ImuPort, ImuCapability, StubImu};
//!
//! let imu = StubImu::new_6dof("imu_main", 200.0);
//! assert!(imu.capabilities().contains(ImuCapability::GYROSCOPE));
//! ```

pub mod port;
pub mod stub;
pub mod types;

pub use port::ImuPort;
pub use stub::StubImu;
pub use types::{ImuCapability, ImuData};

// ── Tests ─────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_info::DeviceInfo;
    use crate::error::ValidationError;
    use crate::types::{SensorHealth, SensorStatus};

    // ── Helpers ───────────────────────────────────────────────────────

    fn sample_imu_reading() -> ImuData {
        ImuData {
            angular_velocity: Some([0.01, -0.02, 0.1]),
            linear_acceleration: Some([0.0, 0.0, 9.81]),
            magnetic_field: None,
            orientation: None,
            timestamp_ms: 500,
        }
    }

    // ── StubImu ───────────────────────────────────────────────────────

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
    fn imu_trait_object_safe() {
        let imu: Box<dyn ImuPort> = Box::new(StubImu::new_6dof("dyn_imu", 200.0));
        assert!(imu.capabilities().contains(ImuCapability::GYROSCOPE));
    }

    // ── ImuCapability ─────────────────────────────────────────────────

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

    // ── Sensor Health round-trip ──────────────────────────────────────

    #[test]
    fn stub_imu_health_override() {
        let mut imu = StubImu::new_6dof("imu", 200.0);
        let error_health = SensorHealth {
            status: SensorStatus::Error,
            last_update_ms: 0,
            error_count: 5,
        };
        imu.set_health(error_health);
        assert_eq!(imu.health().status, SensorStatus::Error);
        assert_eq!(imu.health().error_count, 5);
    }

    // ── Capability contract ───────────────────────────────────────────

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
}
