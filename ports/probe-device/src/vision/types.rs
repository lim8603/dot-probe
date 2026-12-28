//! Vision data types — RGB / RGB-D / Stereo frames + capability flags.
//!
//! Layer 1 (ADR-012) read-only behavioural contract for depth/RGB cameras
//! (`RealSense`, stereo rigs).
//!
//! Scope boundary: distance measurement for SLAM / obstacle avoidance
//! stays on `scanner::` (`ScannerPort` + `ScanData::Depth`). The Vision
//! slot covers recognition / visual servoing / stereo reconstruction.
//! RGB-D devices (`RealSense` D435, Azure `Kinect`) are expected to
//! implement both ports when exposing both data kinds.

use crate::error::ValidationError;
use crate::scanner::DepthImage;
use crate::types::CameraIntrinsics;

/// Pixel encoding of an [`RgbFrame`] byte buffer.
///
/// Drivers convert hardware-native Bayer / YUV streams to one of these
/// canonical formats before publish. Consumers (perception algorithms)
/// branch on the enum rather than parsing hardware-specific headers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PixelFormat {
    /// 24-bit RGB (3 bytes per pixel, row-major, R/G/B order).
    Rgb8,
    /// 24-bit BGR (`OpenCV` native order).
    Bgr8,
    /// Planar YUV 4:2:0 (Y plane followed by interleaved U/V, ½ resolution).
    Yuv420,
    /// 8-bit monochrome (1 byte per pixel).
    Mono8,
    /// 8-bit near-infrared intensity (monochrome IR projector / passive IR).
    MonoIR,
}

impl PixelFormat {
    /// Canonical bytes-per-pixel for packed pixel formats.
    ///
    /// Returns `None` for planar formats ([`PixelFormat::Yuv420`]) where
    /// the answer is not a single scalar.
    #[must_use]
    pub const fn bytes_per_pixel(self) -> Option<u32> {
        match self {
            Self::Rgb8 | Self::Bgr8 => Some(3),
            Self::Mono8 | Self::MonoIR => Some(1),
            Self::Yuv420 => None,
        }
    }
}

/// Single-sensor RGB or monochrome frame.
///
/// # Layout
///
/// `data` is row-major (C-style). Row length = `width * bytes_per_pixel`
/// for packed formats ([`PixelFormat::Rgb8`] / [`PixelFormat::Bgr8`] /
/// [`PixelFormat::Mono8`] / [`PixelFormat::MonoIR`]). [`PixelFormat::Yuv420`]
/// uses the canonical I420 planar layout.
///
/// # Validation
///
/// Drivers MUST call [`validate`](Self::validate) before publishing.
/// Catches mismatched buffer length, zero dimensions, and
/// non-positive / non-finite intrinsic parameters. Actual pixel values
/// are never inspected.
#[derive(Debug, Clone, PartialEq)]
pub struct RgbFrame {
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// Pixel encoding.
    pub format: PixelFormat,
    /// Row-major packed pixel data.
    pub data: Vec<u8>,
    /// Optional camera intrinsics for 3D-aware downstream use
    /// (visual servoing, stereo reconstruction).
    pub intrinsics: Option<CameraIntrinsics>,
    /// Monotonic timestamp when this frame was captured.
    pub timestamp_ms: u64,
}

impl RgbFrame {
    /// Validate structural consistency.
    ///
    /// Verifies buffer length matches `width * height * bytes_per_pixel`
    /// for packed formats, or `width * height * 3 / 2` for
    /// [`PixelFormat::Yuv420`]. Intrinsics (if present) must be finite
    /// and have positive focal lengths.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError::ZeroImageDimension`] when `width` or
    /// `height` is zero, [`ValidationError::VisionBufferLengthMismatch`]
    /// when `data.len()` disagrees with the expected row-major size, or
    /// [`ValidationError::InvalidIntrinsics`] when provided intrinsics
    /// have non-positive focal lengths or non-finite principal points.
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.width == 0 || self.height == 0 {
            return Err(ValidationError::ZeroImageDimension {
                width: self.width,
                height: self.height,
            });
        }

        let pixel_count = (self.width as usize).saturating_mul(self.height as usize);
        let expected = match self.format {
            PixelFormat::Yuv420 => pixel_count.saturating_mul(3) / 2,
            fmt => {
                let bpp = fmt.bytes_per_pixel().unwrap_or(0) as usize;
                pixel_count.saturating_mul(bpp)
            }
        };
        if self.data.len() != expected {
            return Err(ValidationError::VisionBufferLengthMismatch {
                expected,
                actual: self.data.len(),
                format: format_name(self.format),
            });
        }

        if let Some(CameraIntrinsics { fx, fy, cx, cy }) = self.intrinsics
            && (!fx.is_finite()
                || fx <= 0.0
                || !fy.is_finite()
                || fy <= 0.0
                || !cx.is_finite()
                || !cy.is_finite())
        {
            return Err(ValidationError::InvalidIntrinsics { fx, fy, cx, cy });
        }

        Ok(())
    }
}

/// Stereo frame pair (left + right eye) with baseline metadata.
///
/// Baseline is the physical separation between optical centres; required
/// for triangulation. Algorithms use `left.intrinsics` + `right.intrinsics`
/// + `baseline_m` to reconstruct 3D points.
#[derive(Debug, Clone, PartialEq)]
pub struct StereoFrame {
    /// Left-eye frame.
    pub left: RgbFrame,
    /// Right-eye frame.
    pub right: RgbFrame,
    /// Physical baseline between optical centres, in meters.
    pub baseline_m: f64,
}

/// Vision sensor frame — polymorphic over camera kinds.
///
/// Algorithms use `match` to select the variants they support.
#[derive(Debug, Clone, PartialEq)]
pub enum VisionFrame {
    /// Single-sensor RGB / IR / monochrome frame.
    Rgb(RgbFrame),
    /// RGB + aligned depth (`RealSense`, Azure `Kinect`).
    RgbDepth {
        /// Colour channel.
        rgb: RgbFrame,
        /// Aligned depth — reuses Scanner's `DepthImage` for consistency.
        depth: DepthImage,
    },
    /// Stereo rig (left + right + baseline).
    Stereo(StereoFrame),
}

impl VisionFrame {
    /// Monotonic timestamp of the contained frame.
    ///
    /// For `RgbDepth`, returns the RGB timestamp (the driver's
    /// responsibility to keep depth aligned to it).
    /// For `Stereo`, returns the left-eye timestamp.
    #[must_use]
    pub fn timestamp_ms(&self) -> u64 {
        match self {
            Self::Rgb(f) => f.timestamp_ms,
            Self::RgbDepth { rgb, .. } => rgb.timestamp_ms,
            Self::Stereo(s) => s.left.timestamp_ms,
        }
    }

    /// Validate the contained frame's structural integrity.
    ///
    /// Delegates to the variant-specific `validate()` methods. Drivers
    /// MUST call this before forwarding data through a [`VisionPort`].
    ///
    /// [`VisionPort`]: crate::vision::VisionPort
    ///
    /// # Errors
    ///
    /// Forwards any [`ValidationError`] raised by the inner variant —
    /// see [`RgbFrame::validate`] and
    /// [`DepthImage::validate`](crate::scanner::DepthImage::validate).
    /// For `Stereo`, additionally returns
    /// [`ValidationError::StereoBaselineInvalid`] when `baseline_m` is
    /// non-finite or non-positive.
    pub fn validate(&self) -> Result<(), ValidationError> {
        match self {
            Self::Rgb(f) => f.validate(),
            Self::RgbDepth { rgb, depth } => {
                rgb.validate()?;
                depth.validate()
            }
            Self::Stereo(s) => {
                s.left.validate()?;
                s.right.validate()?;
                if !s.baseline_m.is_finite() || s.baseline_m <= 0.0 {
                    return Err(ValidationError::StereoBaselineInvalid(s.baseline_m));
                }
                Ok(())
            }
        }
    }

    /// Check that this frame's kind is the one `capabilities` obliges a
    /// [`VisionPort`] to publish: `STEREO` → `Stereo`, `DEPTH` →
    /// `RgbDepth`, otherwise `Rgb`.
    ///
    /// [`VisionPort`]: crate::vision::VisionPort
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError::VisionFrameKindMismatch`] when the kind
    /// is not implied by `capabilities`.
    pub fn validate_for_capabilities(
        &self,
        capabilities: VisionCapability,
    ) -> Result<(), ValidationError> {
        let (kind, matches) = match self {
            Self::Rgb(_) => (
                "Rgb",
                !capabilities.intersects(VisionCapability::DEPTH | VisionCapability::STEREO),
            ),
            Self::RgbDepth { .. } => ("RgbDepth", capabilities.contains(VisionCapability::DEPTH)),
            Self::Stereo(_) => ("Stereo", capabilities.contains(VisionCapability::STEREO)),
        };
        if matches {
            Ok(())
        } else {
            Err(ValidationError::VisionFrameKindMismatch { kind })
        }
    }
}

fn format_name(fmt: PixelFormat) -> &'static str {
    match fmt {
        PixelFormat::Rgb8 => "Rgb8",
        PixelFormat::Bgr8 => "Bgr8",
        PixelFormat::Yuv420 => "Yuv420",
        PixelFormat::Mono8 => "Mono8",
        PixelFormat::MonoIR => "MonoIR",
    }
}

/// Vision hardware capability flags.
///
/// Algorithms check capabilities at initialization to verify required
/// data is available. Use bitwise OR to combine:
/// `RGB | DEPTH` for RGB-D, `RGB | STEREO` for stereo rigs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VisionCapability(u8);

impl VisionCapability {
    /// RGB frames available (`PixelFormat::Rgb8` / `Bgr8` / `Yuv420`).
    pub const RGB: Self = Self(0b0000_0001);
    /// Aligned depth frames available (same resolution as RGB).
    pub const DEPTH: Self = Self(0b0000_0010);
    /// Near-infrared frames available (`PixelFormat::MonoIR`).
    pub const INFRARED: Self = Self(0b0000_0100);
    /// Stereo rig (left + right frames with baseline).
    pub const STEREO: Self = Self(0b0000_1000);
    /// Hardware timestamp on capture (PTP / trigger-synced).
    pub const HW_TIMESTAMP: Self = Self(0b0001_0000);

    /// No capabilities.
    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }

    /// All capabilities.
    #[must_use]
    pub const fn all() -> Self {
        Self(0b0001_1111)
    }

    /// Combine two capability sets.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Check if all bits in `other` are present in `self`.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    /// Check if any bits in `other` are present in `self`.
    #[must_use]
    pub const fn intersects(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }

    /// Raw bits value.
    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }
}

impl std::ops::BitOr for VisionCapability {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        self.union(rhs)
    }
}

impl std::ops::BitAnd for VisionCapability {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

impl std::ops::Not for VisionCapability {
    type Output = Self;
    /// Bitwise complement masked to the declared capability bits.
    fn not(self) -> Self {
        Self((!self.0) & Self::all().0)
    }
}

impl std::ops::Sub for VisionCapability {
    type Output = Self;
    /// Set difference: `self − rhs = self ∩ ¬rhs`.
    fn sub(self, rhs: Self) -> Self {
        Self(self.0 & !rhs.0)
    }
}
