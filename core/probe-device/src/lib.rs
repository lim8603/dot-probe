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
pub mod imu;
pub mod scanner;
pub mod types;

pub use device_info::DeviceInfo;
pub use error::ValidationError;

pub use types::{MountingPosition, SensorHealth, SensorStatus};

pub use imu::{ImuCapability, ImuData, ImuPort, StubImu};
pub use scanner::{
    CameraIntrinsics, DepthImage, LaserScan2D, Point3D, PointCloud3D, SafetyFieldStatus, ScanData,
    ScannerPort, ScannerType, StubScanner,
};
