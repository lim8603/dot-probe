//! Device port traits and sensor data types.
//!
//! This crate defines the hardware abstraction layer for AGV/AMR devices:
//! sensors, actuators, and peripherals. It lives separate from `probe-robot`
//! so that device drivers don't need to depend on domain logic (kinematics,
//! navigation, etc.).
//!
//! # Architecture
//!
//! ```text
//! probe-device  (this crate — types + port traits)
//!      ↑
//! probe-robot   (uses device types in algorithm port inputs)
//!      ↑
//! probe-runtime (wires device ports to algorithm threads)
//! ```

pub mod bms;
pub mod brake;
pub mod contactor;
pub mod device_info;
pub mod error;
pub mod sensor;
pub mod types;

pub use device_info::DeviceInfo;
pub use error::ValidationError;

pub use types::{
    CameraIntrinsics,
    DepthImage,
    // IMU
    ImuCapability,
    ImuData,
    LaserScan2D,
    // Mounting
    MountingPosition,
    Point3D,
    PointCloud3D,
    SafetyFieldStatus,
    ScanData,
    // Scanner
    ScannerType,
    SensorHealth,
    // Health
    SensorStatus,
};

pub use sensor::{ImuPort, ScannerPort, StubImu, StubScanner};
