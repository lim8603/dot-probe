//! Vision Port trait — read-only interface consumed by perception
//! (recognition, visual servoing) and stereo-reconstruction algorithms.
//!
//! The driver lifecycle belongs to [`DeviceDriver`](crate::DeviceDriver) /
//! [`Connectable`](crate::Connectable).

use crate::device_info::DeviceInfo;

use super::types::{VisionCapability, VisionFrame};

/// Read-only interface to a vision camera (RGB / RGB-D / Stereo).
///
/// Implementations: device-specific drivers, virtual cameras for
/// simulation, and test stubs.
///
/// # Contract
///
/// Implementations MUST publish only frames that pass
/// [`VisionFrame::validate`]. Every capability advertised by
/// [`capabilities`](Self::capabilities) MUST correspond to a frame kind
/// that can appear from [`latest_frame`](Self::latest_frame) — e.g.,
/// advertising `RGB | DEPTH` obliges the driver to publish `RgbDepth`
/// frames (not bare `Rgb`).
///
/// Timestamps returned from consecutive `latest_frame()` calls MUST be
/// monotonically non-decreasing; drivers enforce this by dropping or
/// correcting out-of-order samples before publish.
///
/// # Relationship to `ScannerPort`
///
/// `ScannerPort` covers distance measurement for SLAM / obstacle
/// avoidance (2D/3D `LiDAR`, depth-only `ToF`). `VisionPort` covers
/// recognition / visual servoing / stereo reconstruction. RGB-D devices
/// such as `RealSense` D435 typically implement **both** ports, exposing
/// the depth stream through `ScannerPort` and the RGB / aligned-depth
/// stream through `VisionPort`.
pub trait VisionPort: DeviceInfo {
    /// Capability flags — what this vision sensor provides.
    /// Algorithms check this once at initialization.
    fn capabilities(&self) -> VisionCapability;

    /// Latest vision frame. `None` if no data has been received yet.
    ///
    /// Implementations guarantee the returned frame has already passed
    /// [`VisionFrame::validate`] and matches the kinds implied by
    /// [`capabilities`](Self::capabilities).
    fn latest_frame(&self) -> Option<&VisionFrame>;
}
