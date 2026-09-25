//! Vision (RGB / RGB-D / Stereo camera) Port — trait + types + stub.
//!
//! Layer 1 behavioural contract per ADR-012. The Scanner slot
//! (`crate::scanner`) owns distance measurement for SLAM and obstacle
//! avoidance; the Vision slot covers recognition / visual servoing / stereo
//! reconstruction. RGB-D sensors (`RealSense`, Azure `Kinect`) typically
//! implement both ports.
//!
//! # Quick start
//!
//! ```ignore
//! use probe_device::vision::{StubVision, VisionCapability, VisionPort};
//!
//! let caps = VisionCapability::RGB | VisionCapability::DEPTH;
//! let vision = StubVision::new("realsense_front", caps, 30.0);
//! assert_eq!(vision.device_id(), "realsense_front");
//! ```

pub mod port;
pub mod stub;
pub mod types;

pub use port::VisionPort;
pub use stub::StubVision;
pub use types::{PixelFormat, RgbFrame, StereoFrame, VisionCapability, VisionFrame};

// ── Tests ─────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_info::DeviceInfo;
    use crate::error::ValidationError;
    use crate::scanner::DepthImage;
    use crate::types::{CameraIntrinsics, SensorHealth, SensorStatus};

    // ── Helpers ───────────────────────────────────────────────────────

    fn sample_intrinsics() -> CameraIntrinsics {
        CameraIntrinsics {
            fx: 500.0,
            fy: 500.0,
            cx: 320.0,
            cy: 240.0,
        }
    }

    fn sample_rgb_frame() -> RgbFrame {
        RgbFrame {
            width: 4,
            height: 2,
            format: PixelFormat::Rgb8,
            data: vec![0; 4 * 2 * 3],
            intrinsics: Some(sample_intrinsics()),
            timestamp_ms: 1_000,
        }
    }

    fn sample_mono_frame() -> RgbFrame {
        RgbFrame {
            width: 4,
            height: 3,
            format: PixelFormat::Mono8,
            data: vec![0; 12],
            intrinsics: None,
            timestamp_ms: 500,
        }
    }

    fn sample_depth_image() -> DepthImage {
        DepthImage {
            width: 4,
            height: 2,
            depths: vec![1.0; 8],
            intrinsics: sample_intrinsics(),
            intensity: None,
            timestamp_ms: 1_000,
        }
    }

    // ── PixelFormat ───────────────────────────────────────────────────

    #[test]
    fn pixel_format_bytes_per_pixel_packed() {
        assert_eq!(PixelFormat::Rgb8.bytes_per_pixel(), Some(3));
        assert_eq!(PixelFormat::Bgr8.bytes_per_pixel(), Some(3));
        assert_eq!(PixelFormat::Mono8.bytes_per_pixel(), Some(1));
        assert_eq!(PixelFormat::MonoIR.bytes_per_pixel(), Some(1));
    }

    #[test]
    fn pixel_format_bytes_per_pixel_planar_returns_none() {
        assert_eq!(PixelFormat::Yuv420.bytes_per_pixel(), None);
    }

    // ── RgbFrame validation ───────────────────────────────────────────

    #[test]
    fn rgb_frame_validate_rgb8_ok() {
        assert_eq!(sample_rgb_frame().validate(), Ok(()));
    }

    #[test]
    fn rgb_frame_validate_mono_ok() {
        assert_eq!(sample_mono_frame().validate(), Ok(()));
    }

    #[test]
    fn rgb_frame_validate_yuv420_ok() {
        let frame = RgbFrame {
            width: 4,
            height: 2,
            format: PixelFormat::Yuv420,
            // 4 * 2 * 3 / 2 = 12 bytes.
            data: vec![0; 12],
            intrinsics: None,
            timestamp_ms: 0,
        };
        assert_eq!(frame.validate(), Ok(()));
    }

    #[test]
    fn rgb_frame_validate_rejects_zero_dimension() {
        let mut frame = sample_rgb_frame();
        frame.width = 0;
        assert!(matches!(
            frame.validate(),
            Err(ValidationError::ZeroImageDimension { .. })
        ));
    }

    #[test]
    fn rgb_frame_validate_rejects_buffer_length_mismatch() {
        let mut frame = sample_rgb_frame();
        frame.data.pop();
        assert!(matches!(
            frame.validate(),
            Err(ValidationError::VisionBufferLengthMismatch {
                expected: 24,
                actual: 23,
                ..
            })
        ));
    }

    #[test]
    fn rgb_frame_validate_rejects_invalid_intrinsics() {
        let mut frame = sample_rgb_frame();
        frame.intrinsics = Some(CameraIntrinsics {
            fx: 0.0,
            fy: 500.0,
            cx: 320.0,
            cy: 240.0,
        });
        assert!(matches!(
            frame.validate(),
            Err(ValidationError::InvalidIntrinsics { .. })
        ));
    }

    #[test]
    fn rgb_frame_validate_accepts_no_intrinsics() {
        let mut frame = sample_rgb_frame();
        frame.intrinsics = None;
        assert_eq!(frame.validate(), Ok(()));
    }

    // ── VisionFrame ───────────────────────────────────────────────────

    #[test]
    fn vision_frame_rgb_timestamp() {
        let v = VisionFrame::Rgb(sample_rgb_frame());
        assert_eq!(v.timestamp_ms(), 1_000);
    }

    #[test]
    fn vision_frame_rgb_depth_uses_rgb_timestamp() {
        let v = VisionFrame::RgbDepth {
            rgb: sample_rgb_frame(),
            depth: sample_depth_image(),
        };
        assert_eq!(v.timestamp_ms(), 1_000);
    }

    #[test]
    fn vision_frame_stereo_uses_left_timestamp() {
        let mut left = sample_rgb_frame();
        left.timestamp_ms = 2_500;
        let mut right = sample_rgb_frame();
        right.timestamp_ms = 2_501;
        let v = VisionFrame::Stereo(StereoFrame {
            left,
            right,
            baseline_m: 0.06,
        });
        assert_eq!(v.timestamp_ms(), 2_500);
    }

    #[test]
    fn vision_frame_validate_rgb_ok() {
        assert_eq!(VisionFrame::Rgb(sample_rgb_frame()).validate(), Ok(()));
    }

    #[test]
    fn vision_frame_validate_rgb_depth_ok() {
        let v = VisionFrame::RgbDepth {
            rgb: sample_rgb_frame(),
            depth: sample_depth_image(),
        };
        assert_eq!(v.validate(), Ok(()));
    }

    #[test]
    fn vision_frame_validate_stereo_ok() {
        let v = VisionFrame::Stereo(StereoFrame {
            left: sample_rgb_frame(),
            right: sample_rgb_frame(),
            baseline_m: 0.06,
        });
        assert_eq!(v.validate(), Ok(()));
    }

    #[test]
    fn vision_frame_validate_stereo_rejects_non_positive_baseline() {
        let v = VisionFrame::Stereo(StereoFrame {
            left: sample_rgb_frame(),
            right: sample_rgb_frame(),
            baseline_m: 0.0,
        });
        assert!(matches!(
            v.validate(),
            Err(ValidationError::StereoBaselineInvalid(_))
        ));
    }

    #[test]
    fn vision_frame_validate_stereo_rejects_nan_baseline() {
        let v = VisionFrame::Stereo(StereoFrame {
            left: sample_rgb_frame(),
            right: sample_rgb_frame(),
            baseline_m: f64::NAN,
        });
        assert!(matches!(
            v.validate(),
            Err(ValidationError::StereoBaselineInvalid(_))
        ));
    }

    #[test]
    fn vision_frame_validate_surfaces_rgb_error() {
        let mut bad_rgb = sample_rgb_frame();
        bad_rgb.data.pop();
        let v = VisionFrame::Rgb(bad_rgb);
        assert!(matches!(
            v.validate(),
            Err(ValidationError::VisionBufferLengthMismatch { .. })
        ));
    }

    // ── VisionCapability bitwise ops ──────────────────────────────────

    #[test]
    fn vision_capability_empty_and_all() {
        assert!(!VisionCapability::empty().contains(VisionCapability::RGB));
        assert!(VisionCapability::all().contains(VisionCapability::STEREO));
        assert_eq!(
            VisionCapability::all().bits().count_ones(),
            5,
            "5 declared flags (RGB / DEPTH / INFRARED / STEREO / HW_TIMESTAMP)",
        );
    }

    #[test]
    fn vision_capability_bitwise_ops() {
        let rgbd = VisionCapability::RGB | VisionCapability::DEPTH;
        assert!(rgbd.contains(VisionCapability::RGB));
        assert!(rgbd.contains(VisionCapability::DEPTH));
        assert!(!rgbd.contains(VisionCapability::STEREO));
        assert!(rgbd.intersects(VisionCapability::RGB));
        assert_eq!(
            rgbd & VisionCapability::DEPTH,
            VisionCapability::DEPTH,
            "intersection yields the shared flag",
        );
    }

    #[test]
    fn vision_capability_not_masks_to_declared_bits() {
        let none = !VisionCapability::all();
        assert_eq!(none.bits(), 0);
        let without_rgb = !VisionCapability::RGB;
        let expected = VisionCapability::DEPTH
            | VisionCapability::INFRARED
            | VisionCapability::STEREO
            | VisionCapability::HW_TIMESTAMP;
        assert_eq!(without_rgb, expected);
    }

    #[test]
    fn vision_capability_subtraction() {
        let all = VisionCapability::all();
        let without_stereo = all - VisionCapability::STEREO;
        assert!(without_stereo.contains(VisionCapability::RGB));
        assert!(!without_stereo.contains(VisionCapability::STEREO));
    }

    #[test]
    fn vision_capability_no_overlap_in_bits() {
        let flags = [
            VisionCapability::RGB,
            VisionCapability::DEPTH,
            VisionCapability::INFRARED,
            VisionCapability::STEREO,
            VisionCapability::HW_TIMESTAMP,
        ];
        for (i, &a) in flags.iter().enumerate() {
            assert_eq!(a.bits().count_ones(), 1, "flag {i} is not a single bit");
            for &b in &flags[i + 1..] {
                assert_eq!((a & b).bits(), 0, "flags overlap");
            }
        }
    }

    // ── StubVision ────────────────────────────────────────────────────

    #[test]
    fn stub_vision_initial_state() {
        let caps = VisionCapability::RGB | VisionCapability::DEPTH;
        let vision = StubVision::new("realsense_front", caps, 30.0);
        assert_eq!(vision.device_id(), "realsense_front");
        assert!(vision.capabilities().contains(VisionCapability::DEPTH));
        assert!((vision.update_rate_hz() - 30.0).abs() < f64::EPSILON);
        assert!(vision.latest_frame().is_none());
        assert_eq!(vision.health().status, SensorStatus::Ok);
    }

    #[test]
    fn stub_vision_try_set_accepts_well_formed() {
        let mut vision = StubVision::new("cam", VisionCapability::RGB, 30.0);
        assert!(
            vision
                .try_set_frame(VisionFrame::Rgb(sample_rgb_frame()))
                .is_ok()
        );
        assert!(vision.latest_frame().is_some());
        assert_eq!(vision.health().last_update_ms, 1_000);
    }

    #[test]
    fn stub_vision_try_set_rejects_invalid() {
        let mut vision = StubVision::new("cam", VisionCapability::RGB, 30.0);
        let mut bad = sample_rgb_frame();
        bad.data.pop();
        assert!(vision.try_set_frame(VisionFrame::Rgb(bad)).is_err());
        assert!(vision.latest_frame().is_none());
    }

    #[test]
    fn stub_vision_try_set_rejects_timestamp_regression() {
        let mut vision = StubVision::new("cam", VisionCapability::RGB, 30.0);
        vision
            .try_set_frame(VisionFrame::Rgb(sample_rgb_frame()))
            .unwrap();
        let mut older = sample_rgb_frame();
        older.timestamp_ms = 500;
        assert_eq!(
            vision.try_set_frame(VisionFrame::Rgb(older)),
            Err(ValidationError::TimestampRegression {
                published_ms: 1_000,
                incoming_ms: 500
            })
        );
        assert_eq!(vision.latest_frame().unwrap().timestamp_ms(), 1_000);
        assert_eq!(vision.health().last_update_ms, 1_000);
        // Equal timestamps are non-decreasing.
        assert!(
            vision
                .try_set_frame(VisionFrame::Rgb(sample_rgb_frame()))
                .is_ok()
        );
    }

    #[test]
    fn stub_vision_try_set_rejects_frame_kind_not_matching_capabilities() {
        // RGB | DEPTH obliges RgbDepth frames.
        let mut rgbd = StubVision::new(
            "rgbd",
            VisionCapability::RGB | VisionCapability::DEPTH,
            30.0,
        );
        assert_eq!(
            rgbd.try_set_frame(VisionFrame::Rgb(sample_rgb_frame())),
            Err(ValidationError::VisionFrameKindMismatch { kind: "Rgb" })
        );
        assert!(rgbd.latest_frame().is_none());
        let rgb_depth = VisionFrame::RgbDepth {
            rgb: sample_rgb_frame(),
            depth: sample_depth_image(),
        };
        assert!(rgbd.try_set_frame(rgb_depth.clone()).is_ok());

        // A plain RGB camera cannot publish depth or stereo frames.
        let mut rgb = StubVision::new("rgb", VisionCapability::RGB, 30.0);
        assert_eq!(
            rgb.try_set_frame(rgb_depth),
            Err(ValidationError::VisionFrameKindMismatch { kind: "RgbDepth" })
        );
        let stereo = VisionFrame::Stereo(StereoFrame {
            left: sample_rgb_frame(),
            right: sample_rgb_frame(),
            baseline_m: 0.05,
        });
        assert_eq!(
            rgb.try_set_frame(stereo.clone()),
            Err(ValidationError::VisionFrameKindMismatch { kind: "Stereo" })
        );
        assert!(rgb.latest_frame().is_none());

        // STEREO obliges Stereo frames.
        let mut rig = StubVision::new(
            "rig",
            VisionCapability::RGB | VisionCapability::STEREO,
            30.0,
        );
        assert_eq!(
            rig.try_set_frame(VisionFrame::Rgb(sample_rgb_frame())),
            Err(ValidationError::VisionFrameKindMismatch { kind: "Rgb" })
        );
        assert!(rig.try_set_frame(stereo).is_ok());
    }

    #[test]
    #[should_panic(expected = "capabilities")]
    fn stub_vision_set_frame_panics_on_kind_mismatch_in_debug() {
        let mut vision = StubVision::new(
            "rgbd",
            VisionCapability::RGB | VisionCapability::DEPTH,
            30.0,
        );
        vision.set_frame(VisionFrame::Rgb(sample_rgb_frame()));
    }

    #[test]
    fn stub_vision_clear_drops_frame() {
        let mut vision = StubVision::new("cam", VisionCapability::RGB, 30.0);
        vision.set_frame(VisionFrame::Rgb(sample_rgb_frame()));
        vision.clear();
        assert!(vision.latest_frame().is_none());
    }

    #[test]
    fn stub_vision_health_override() {
        let mut vision = StubVision::new("cam", VisionCapability::RGB, 30.0);
        let err = SensorHealth {
            status: SensorStatus::Error,
            last_update_ms: 0,
            error_count: 7,
        };
        vision.set_health(err);
        assert_eq!(vision.health().status, SensorStatus::Error);
        assert_eq!(vision.health().error_count, 7);
    }

    #[test]
    #[should_panic(expected = "failed validation")]
    fn stub_vision_set_frame_panics_on_invalid_in_debug() {
        let mut vision = StubVision::new("cam", VisionCapability::RGB, 30.0);
        let mut bad = sample_rgb_frame();
        bad.data.pop();
        vision.set_frame(VisionFrame::Rgb(bad));
    }

    #[test]
    fn vision_port_trait_object_safe() {
        let caps = VisionCapability::RGB | VisionCapability::DEPTH;
        let vision: Box<dyn VisionPort> = Box::new(StubVision::new("dyn", caps, 30.0));
        assert_eq!(vision.device_id(), "dyn");
        assert!(vision.capabilities().contains(VisionCapability::RGB));
    }
}
