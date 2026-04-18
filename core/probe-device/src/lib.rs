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
pub mod error;
pub mod sensor;
pub mod types;

pub use error::ValidationError;

pub use types::{
    // Scanner
    ScannerType, LaserScan2D, SafetyFieldStatus, Point3D, PointCloud3D,
    CameraIntrinsics, DepthImage, ScanData,
    // IMU
    ImuCapability, ImuData,
    // Health
    SensorStatus, SensorHealth,
    // Mounting
    MountingPosition,
};

pub use sensor::{
    ScannerPort, ImuPort,
    StubScanner, StubImu,
};
