//! Raster background sources — PNG decode (ADR-028 §7 D2, #108).
//!
//! Some sites hand over a floor plan as an image rather than a drawing: a scan,
//! an export, a screenshot of a plan nobody has the CAD for any more. Those go
//! through the same pipeline as a DXF — server-side decode, server-derived
//! extent, the same sparse tile pyramid, the same content hash — and differ in
//! exactly two ways:
//!
//! - **There are no layers.** A raster is one opaque surface, so layer
//!   semantics (structure / drawing / excluded) have nothing to classify. The
//!   published `layer_mapping` is empty, and the wizard skips its mapping step.
//! - **The source unit is the pixel.** A DXF declares millimetres or metres in
//!   its header; an image declares nothing. The operator supplies the scale
//!   (metres per pixel) in the CRS step, which is exactly the parameter the CRS
//!   already carries — so nothing new is invented for the raster case.
//!
//! PDF is deliberately *not* here. Rust has no native PDF rasterizer, so it
//! would mean shipping a native library (pdfium and friends) with the server —
//! a deployment decision, not an import feature.
//!
//! Pure module (ADR-026): bytes in, pixels out.

use tiny_skia::Pixmap;

use super::{CrsParams, Extent};

/// The PNG magic number. Format is decided by the bytes, never by the file
/// name — an operator who renames `plan.png` to `plan.dxf` should still get the
/// import they meant, and the reverse must not reach the DXF parser.
const PNG_MAGIC: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

/// Whether these bytes are a PNG.
#[must_use]
pub fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(&PNG_MAGIC)
}

/// A decoded raster background.
#[derive(Debug, Clone)]
pub struct RasterImage {
    pub pixmap: Pixmap,
}

impl RasterImage {
    #[must_use]
    pub fn width(&self) -> u32 {
        self.pixmap.width()
    }

    #[must_use]
    pub fn height(&self) -> u32 {
        self.pixmap.height()
    }

    /// Image bounds in **source units (pixels)**, the raster counterpart of a
    /// drawing's bounding box.
    ///
    /// Y runs down in image space while the site plane runs up, so the wizard's
    /// `y_axis_down` is the natural choice here — but that stays the operator's
    /// call, exactly as it is for a DXF drawn screen-side-up.
    #[must_use]
    pub fn source_bounds(&self) -> Extent {
        Extent {
            min_x: 0.0,
            min_y: 0.0,
            max_x: f64::from(self.width()),
            max_y: f64::from(self.height()),
        }
    }

    /// Site extent in metres: the image corners through the CRS.
    ///
    /// Derived, never client-supplied (ADR-028 §6) — the same rule the DXF path
    /// follows, so a published version's extent means the same thing whichever
    /// source it came from.
    #[must_use]
    pub fn extent_for(&self, crs: &CrsParams) -> Extent {
        // All four corners: under rotation (ADR-064) the two diagonal corners
        // no longer span the picture's bounding box.
        let (w, h) = (f64::from(self.width()), f64::from(self.height()));
        let corners = [
            crs.apply(0.0, 0.0),
            crs.apply(w, 0.0),
            crs.apply(0.0, h),
            crs.apply(w, h),
        ];
        let mut extent = Extent {
            min_x: f64::INFINITY,
            min_y: f64::INFINITY,
            max_x: f64::NEG_INFINITY,
            max_y: f64::NEG_INFINITY,
        };
        for (x, y) in corners {
            extent.min_x = extent.min_x.min(x);
            extent.min_y = extent.min_y.min(y);
            extent.max_x = extent.max_x.max(x);
            extent.max_y = extent.max_y.max(y);
        }
        extent
    }
}

/// Decode a PNG background.
///
/// # Errors
///
/// Returns [`RasterError`] when the bytes are not a decodable PNG or the image
/// has no area to place on the plane.
pub fn decode_png(bytes: &[u8]) -> Result<RasterImage, RasterError> {
    let pixmap = Pixmap::decode_png(bytes).map_err(|err| RasterError::Decode(err.to_string()))?;
    if pixmap.width() == 0 || pixmap.height() == 0 {
        return Err(RasterError::Empty);
    }
    Ok(RasterImage { pixmap })
}

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum RasterError {
    #[error("PNG decode failed: {0}")]
    Decode(String),
    #[error("image has no pixels")]
    Empty,
}

#[cfg(test)]
mod tests {
    use super::{decode_png, is_png};
    use crate::cad::CrsParams;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut pixmap = tiny_skia::Pixmap::new(width, height).expect("pixmap");
        pixmap.fill(tiny_skia::Color::from_rgba8(0x20, 0x30, 0x40, 0xff));
        pixmap.encode_png().expect("encode")
    }

    #[test]
    fn format_is_decided_by_the_bytes_not_the_name() {
        assert!(is_png(&png(2, 2)));
        assert!(!is_png(b"0\nSECTION\n"));
        assert!(!is_png(&[]));
    }

    #[test]
    fn a_non_png_is_rejected_rather_than_decoded_into_noise() {
        assert!(decode_png(b"not an image at all").is_err());
    }

    #[test]
    fn extent_comes_from_the_scale_the_operator_supplied() {
        // 800 x 600 px at 5 cm/px = 40 m x 30 m. The image itself says nothing
        // about size — the CRS is the only source of scale for a raster.
        let image = decode_png(&png(800, 600)).expect("decode");
        let extent = image.extent_for(&CrsParams {
            unit_scale: 0.05,
            origin_x: 0.0,
            origin_y: 0.0,
            y_axis_down: true,
            rotation_deg: 0.0,
        });
        assert!((extent.width() - 40.0).abs() < 1e-9);
        assert!((extent.height() - 30.0).abs() < 1e-9);
        assert!((image.source_bounds().max_x - 800.0).abs() < 1e-9);
    }

    #[test]
    fn a_rotated_raster_extent_is_the_bounding_box_of_the_turned_picture() {
        // 90°: the 40 m x 30 m picture stands on its side — 30 m wide, 40 m tall.
        let image = decode_png(&png(800, 600)).expect("decode");
        let extent = image.extent_for(&CrsParams {
            unit_scale: 0.05,
            origin_x: 0.0,
            origin_y: 0.0,
            y_axis_down: true,
            rotation_deg: 90.0,
        });
        assert!((extent.width() - 30.0).abs() < 1e-9, "{extent:?}");
        assert!((extent.height() - 40.0).abs() < 1e-9, "{extent:?}");
    }
}
