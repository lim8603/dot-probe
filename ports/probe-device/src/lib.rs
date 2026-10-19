//! Device port traits and sensor data types.
//!
//! This crate defines the hardware abstraction layer for AGV/AMR devices:
//! sensors, actuators, and peripherals. It lives separate from `probe-robot`
//! so that device drivers don't need to depend on domain logic (kinematics,
//! navigation, etc.).
//!
//! Each device category is a slot module (`bms`, `brake`, `contactor`, ...)
//! holding its port trait, data types, and test stub. See ADR-013.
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
pub mod driver;
pub mod error;
pub mod fieldbus;
pub mod identification;
pub mod imu;
pub mod indicator;
pub mod iomap;
pub mod joystick;
pub mod operating_switch;
pub mod payload_sensor;
pub mod pio;
pub mod position_feedback;
pub mod power_state;
pub mod protective_stop;
pub mod scanner;
pub mod system_panel;
pub mod types;
pub mod vision;

pub use device_info::{DEFAULT_FIRST_ANSWER_DEADLINE, DeviceInfo, MaintenanceCounters};
pub use driver::{Connectable, DeviceDriver, DeviceError};
pub use error::ValidationError;
pub use fieldbus::{BusSlave, FieldbusPort, StubFieldbus, StubFieldbusHandle};

pub use types::{CameraIntrinsics, MountingPosition, Point3D, SensorHealth, SensorStatus};

pub use imu::{ImuCapability, ImuData, ImuPort, StubImu};
pub use iomap::{IoMap, IoMapCapability, IoMapPort, IoSignalValue, StubIoMap};
pub use scanner::{
    DepthImage, LaserScan2D, PointCloud3D, SafetyFieldStatus, ScanData, ScannerPort, ScannerType,
    StubScanner,
};
pub use vision::{
    PixelFormat, RgbFrame, StereoFrame, StubVision, VisionCapability, VisionFrame, VisionPort,
};

pub use identification::{
    EntityId, IdSource, IdentificationCapability, IdentificationPort, StubIdentification,
    StubIdentificationNone,
};
pub use indicator::{
    IndicatorCapability, IndicatorMode, IndicatorPort, StubIndicator, StubIndicatorNone,
};
pub use joystick::{
    JoyButtons, JoyStick, JoyTriggers, JoystickCapability, JoystickPort, JoystickState,
    StubJoystick, StubJoystickNone, button,
};
pub use operating_switch::{OperatingSwitchPort, StubOperatingSwitch, SwitchPosition};
pub use payload_sensor::{PayloadSensorPort, StubPayloadSensor};
pub use pio::{
    PioAddress, PioCapability, PioCommandError, PioCommands, PioLink, PioMedium, PioPeer, PioPort,
    PioSample, StubPio,
};
pub use position_feedback::{
    PositionFeedbackCapability, PositionFeedbackPort, StubPositionFeedback,
    StubPositionFeedbackNone,
};
pub use power_state::{PowerStateCapability, PowerStatePort, StubPowerState, StubPowerStateNone};
pub use protective_stop::{
    DEFAULT_SELF_TEST_DEADLINE, ProtectiveStopCapability, ProtectiveStopPort, SafetyZone,
    StubProtectiveStop, StubProtectiveStopNone,
};
pub use system_panel::{StubSystemPanel, SystemPanelPort};
