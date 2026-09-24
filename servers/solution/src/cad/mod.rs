//! Background import geometry — DXF parsing, CRS application, tile-pyramid
//! rasterization (ADR-028).
//!
//! Everything here is **pure**: bytes in, geometry/PNG bytes out. No database,
//! no filesystem, no clock, no randomness (ADR-026 sans-IO) — the HTTP layer in
//! [`crate::entities::map_versions`] owns all I/O. That is what makes the
//! published content hash reproducible: the same source + mapping + CRS always
//! produces the same tiles and the same hash, on any server.
//!
//! ADR-028 places parsing and rasterization on the **server**: the background
//! content hash must have a single producer, or ADR-020's content-addressed
//! pinning loses its meaning.

pub mod parse;
pub mod raster;
pub mod tiles;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// How a DXF layer is brought into the background (ADR-028 §5).
///
/// `Drawing` is the deliberate default for unmapped layers: a layer nobody
/// classified should still be *visible* but must never silently become
/// non-drivable geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum LayerSemantic {
    /// Walls / fixed structure — non-drivable.
    Structure,
    /// Visual-only reference linework.
    Drawing,
    /// Not imported at all.
    Excluded,
}

impl LayerSemantic {
    /// Default for a layer the operator did not classify (ADR-028 §5).
    #[must_use]
    pub const fn default_for_unmapped() -> Self {
        Self::Drawing
    }

    /// Whether this semantic contributes geometry to the extent and the tiles.
    #[must_use]
    pub const fn is_rendered(self) -> bool {
        matches!(self, Self::Structure | Self::Drawing)
    }
}

/// Coordinate-reference parameters chosen in the import wizard, fixed to the
/// published background version (ADR-028 §6).
///
/// Application order is `scale, then flip, then rotate, then offset`
/// (ADR-064): the drawing is brought to metres, its Y axis oriented, turned by
/// `rotation_deg` about the drawing origin (counter-clockwise positive, in the
/// site plane), and finally shifted by the origin offset. With
/// `rotation_deg = 0` this is the transform of versions published without a
/// rotation.
///
/// The offset is expressed in **metres** (post-scale) because that is what the
/// operator reads off the site plan; the wizard labels it as the origin offset
/// in metres.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct CrsParams {
    /// Drawing unit → metre factor (e.g. `0.001` for a millimetre drawing).
    pub unit_scale: f64,
    /// Eastward shift applied after scaling, in metres.
    pub origin_x: f64,
    /// Northward shift applied after scaling, in metres.
    pub origin_y: f64,
    /// `true` when the source drawing's Y axis points down (screen convention).
    pub y_axis_down: bool,
    /// Rotation applied after scale and flip, degrees counter-clockwise.
    /// Absent on versions published before ADR-064 — read as `0`.
    #[serde(default)]
    pub rotation_deg: f64,
}

impl CrsParams {
    /// Transform one source point into site metres.
    #[must_use]
    pub fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        let sx = x * self.unit_scale;
        let sy = if self.y_axis_down { -y } else { y } * self.unit_scale;
        let (sin, cos) = self.rotation_deg.to_radians().sin_cos();
        (
            sx.mul_add(cos, -sy * sin) + self.origin_x,
            sx.mul_add(sin, sy * cos) + self.origin_y,
        )
    }

    /// Whether the scale/flip/rotate part of the transform preserves axis
    /// alignment (multiples of 90°). A raster's extent is exact then; otherwise
    /// it is the bounding box of the rotated picture.
    #[must_use]
    pub fn is_axis_aligned(&self) -> bool {
        (self.rotation_deg % 90.0).abs() < 1e-9
    }

    /// Reject parameters that would produce a degenerate or non-finite plane.
    ///
    /// # Errors
    ///
    /// Returns a human-readable reason when the scale is not a positive finite
    /// number, or an offset or the rotation is not finite.
    pub fn validate(&self) -> Result<(), String> {
        if !self.unit_scale.is_finite() || self.unit_scale <= 0.0 {
            return Err("unit_scale must be a positive finite number".to_owned());
        }
        if !self.origin_x.is_finite() || !self.origin_y.is_finite() {
            return Err("origin_x / origin_y must be finite numbers".to_owned());
        }
        if !self.rotation_deg.is_finite() {
            return Err("rotation_deg must be a finite number".to_owned());
        }
        Ok(())
    }
}

/// Axis-aligned site extent in metres. Always a **derived** value (drawing
/// bounds through [`CrsParams`]), never client-supplied (ADR-028 §6).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Extent {
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

impl Extent {
    #[must_use]
    pub fn width(&self) -> f64 {
        self.max_x - self.min_x
    }

    #[must_use]
    pub fn height(&self) -> f64 {
        self.max_y - self.min_y
    }

    /// Grow a degenerate extent (a single point, or a purely horizontal /
    /// vertical drawing) into something with area, so the tile pyramid has a
    /// non-zero base resolution.
    #[must_use]
    pub fn padded_to_min_span(mut self, min_span: f64) -> Self {
        if self.width() < min_span {
            let center = f64::midpoint(self.min_x, self.max_x);
            self.min_x = center - min_span / 2.0;
            self.max_x = center + min_span / 2.0;
        }
        if self.height() < min_span {
            let center = f64::midpoint(self.min_y, self.max_y);
            self.min_y = center - min_span / 2.0;
            self.max_y = center + min_span / 2.0;
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::{CrsParams, Extent, LayerSemantic};

    #[test]
    fn unmapped_layers_default_to_visible_but_not_structure() {
        // Safety-relevant default (ADR-028 §5): an unclassified layer must not
        // become non-drivable structure by accident.
        assert_eq!(
            LayerSemantic::default_for_unmapped(),
            LayerSemantic::Drawing
        );
        assert!(!LayerSemantic::Excluded.is_rendered());
        assert!(LayerSemantic::Structure.is_rendered());
    }

    #[test]
    fn crs_applies_scale_then_flip_then_offset() {
        let crs = CrsParams {
            unit_scale: 0.001,
            origin_x: 10.0,
            origin_y: -5.0,
            y_axis_down: false,
            rotation_deg: 0.0,
        };
        assert_eq!(crs.apply(1000.0, 2000.0), (11.0, -3.0));

        let flipped = CrsParams {
            y_axis_down: true,
            ..crs
        };
        assert_eq!(flipped.apply(1000.0, 2000.0), (11.0, -7.0));
    }

    #[test]
    fn rotation_turns_the_scaled_drawing_before_the_offset() {
        // A quarter turn counter-clockwise sends +X to +Y; the offset is added
        // afterwards, so the drawing pivots about its own origin, not the site's.
        let crs = CrsParams {
            unit_scale: 0.001,
            origin_x: 10.0,
            origin_y: 5.0,
            y_axis_down: false,
            rotation_deg: 90.0,
        };
        let (x, y) = crs.apply(1000.0, 0.0);
        assert!(
            (x - 10.0).abs() < 1e-9 && (y - 6.0).abs() < 1e-9,
            "({x}, {y})"
        );
        assert!(crs.is_axis_aligned());
        assert!(
            !CrsParams {
                rotation_deg: 30.0,
                ..crs
            }
            .is_axis_aligned()
        );
        assert!(
            CrsParams {
                rotation_deg: f64::NAN,
                ..crs
            }
            .validate()
            .is_err()
        );
    }

    #[test]
    fn crs_rejects_degenerate_scale() {
        let base = CrsParams {
            unit_scale: 1.0,
            origin_x: 0.0,
            origin_y: 0.0,
            y_axis_down: false,
            rotation_deg: 0.0,
        };
        assert!(base.validate().is_ok());
        assert!(
            CrsParams {
                unit_scale: 0.0,
                ..base
            }
            .validate()
            .is_err()
        );
        assert!(
            CrsParams {
                unit_scale: f64::NAN,
                ..base
            }
            .validate()
            .is_err()
        );
        assert!(
            CrsParams {
                origin_x: f64::INFINITY,
                ..base
            }
            .validate()
            .is_err()
        );
    }

    #[test]
    fn degenerate_extent_is_padded_on_the_flat_axis_only() {
        // A drawing that is a single horizontal line has zero height; without
        // padding the pyramid base resolution would be 0 and every tile index
        // would blow up.
        let flat = Extent {
            min_x: 0.0,
            min_y: 5.0,
            max_x: 100.0,
            max_y: 5.0,
        }
        .padded_to_min_span(1.0);
        assert!((flat.width() - 100.0).abs() < 1e-9);
        assert!((flat.height() - 1.0).abs() < 1e-9);
        assert!((f64::midpoint(flat.min_y, flat.max_y) - 5.0).abs() < 1e-9);
    }
}
