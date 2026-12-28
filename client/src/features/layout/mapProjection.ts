/**
 * Coordinate system of the layout editor (ADR-023).
 *
 * The background is a non-geographic metric plane: metres from the site origin, not latitude and
 * longitude. A CAD drawing is on the order of 80,000×60,000 px at 1 px = 1 cm, i.e. 800×600 m, and
 * OpenLayers supports such a plane natively with `Projection{ units: 'm' }` (no reprojection, no
 * distortion). That native support is why ADR-023 chose OpenLayers; code that detours through
 * latitude and longitude here breaks its premise.
 *
 * Zoom levels use the same resolution steps as the background raster tile pyramid (z0 to z9,
 * 256 px tiles), so the view never lands between the steps the tiles were rendered at.
 */
import { Projection } from 'ol/proj';
import TileGrid from 'ol/tilegrid/TileGrid';
import { getCenter } from 'ol/extent';
import type { Extent } from 'ol/extent';

/** Tile edge, in px. */
const TILE_SIZE = 256;

/** Pyramid depth. z0 = the whole site in one tile; z9 ≈ 6 mm/px, finer than CAD at 1 cm/px. */
const ZOOM_LEVELS = 10;

/**
 * Site extent (m) used when no published background version supplies one: the reference scale
 * of ADR-023.
 */
export const DEFAULT_SITE_EXTENT: Extent = [0, 0, 800, 600];

/**
 * Non-geographic metre projection. `global: false` keeps OL from wrapping coordinates around the
 * globe.
 */
export function createMapProjection(extent: Extent): Projection {
  return new Projection({ code: 'probe:site', units: 'm', extent, global: false });
}

/**
 * Resolution steps: at z0 the whole site fits one tile, and each level halves the resolution. The
 * longer side sets the base so z0 holds everything.
 */
export function pyramidResolutions(extent: Extent): number[] {
  const width = extent[2] - extent[0];
  const height = extent[3] - extent[1];
  const base = Math.max(width, height) / TILE_SIZE;
  return Array.from({ length: ZOOM_LEVELS }, (_, z) => base / 2 ** z);
}

/**
 * Site extent with a margin, for constraining view pan and zoom.
 *
 * Constraining exactly to the site boundary leaves anything on it (a charger on the wall, a robot
 * at the origin) half visible at every zoom. The constraint is there to keep the view from drifting
 * into emptiness, not to crop the edges.
 */
export function paddedExtent(extent: Extent, ratio = 0.05): Extent {
  const pad = Math.max(extent[2] - extent[0], extent[3] - extent[1]) * ratio;
  return [extent[0] - pad, extent[1] - pad, extent[2] + pad, extent[3] + pad];
}

/**
 * What "fit" frames: the padded site, widened to take in every robot with the same margin.
 *
 * A robot can stand outside the drawing (lost localisation, a floor larger than its drawing), and
 * that robot is the one an operator most needs to find; fitting only the drawing cuts it at the
 * screen edge. A robot reporting a wild coordinate cannot shrink the site to a dot: the view clamps
 * the resolution at the coarsest pyramid step, where the site still spans one tile.
 */
export function framedExtent(
  extent: Extent,
  points: Iterable<readonly [number, number]>,
  ratio = 0.05,
): Extent {
  const pad = Math.max(extent[2] - extent[0], extent[3] - extent[1]) * ratio;
  const out = paddedExtent(extent, ratio);
  for (const [x, y] of points) {
    if (!Number.isFinite(x) || !Number.isFinite(y)) continue;
    out[0] = Math.min(out[0], x - pad);
    out[1] = Math.min(out[1], y - pad);
    out[2] = Math.max(out[2], x + pad);
    out[3] = Math.max(out[3], y + pad);
  }
  return out;
}

/** Screen rectangle in px, relative to the map's top-left corner. */
export interface ScreenRect {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

/**
 * Resolution and centre that fit `framed` into `area`, keeping every point clear of `cover`.
 *
 * `cover` is a fixed control drawn over the map (the minimap). The site under it is still visible
 * in the minimap itself, but a robot under it is hidden. When a point would land under the cover
 * (grown by `clearance` for the marker and its label), the fit moves the site either beside or above
 * the cover, whichever leaves it larger. Otherwise the plain fit is returned.
 *
 * The returned centre is for a view whose padding leaves exactly `area`: it lands the centre of
 * `framed` at the centre of the area the fit chose.
 */
export function planFit(
  framed: Extent,
  points: readonly (readonly [number, number])[],
  area: ScreenRect,
  cover: ScreenRect | null,
  clearance: number,
): { resolution: number; center: [number, number] } {
  const resolutionIn = (r: ScreenRect) =>
    Math.max(
      (framed[2] - framed[0]) / Math.max(1, r.right - r.left),
      (framed[3] - framed[1]) / Math.max(1, r.bottom - r.top),
    );
  const [cx, cy] = getCenter(framed);
  const midX = (r: ScreenRect) => (r.left + r.right) / 2;
  const midY = (r: ScreenRect) => (r.top + r.bottom) / 2;

  let chosen = area;
  if (cover) {
    const resolution = resolutionIn(area);
    const hidden = points.some(([x, y]) => {
      const px = midX(area) + (x - cx) / resolution;
      const py = midY(area) - (y - cy) / resolution;
      return (
        px > cover.left - clearance &&
        px < cover.right + clearance &&
        py > cover.top - clearance &&
        py < cover.bottom + clearance
      );
    });
    if (hidden) {
      const beside = { ...area, left: Math.max(area.left, cover.right + clearance) };
      const above = { ...area, bottom: Math.min(area.bottom, cover.top - clearance) };
      chosen = resolutionIn(beside) <= resolutionIn(above) ? beside : above;
    }
  }
  const resolution = resolutionIn(chosen);
  return {
    resolution,
    center: [
      cx - (midX(chosen) - midX(area)) * resolution,
      cy + (midY(chosen) - midY(area)) * resolution,
    ],
  };
}

/**
 * Tile grid for background raster tiles. It derives from the same resolution array as the view, so
 * the two cannot drift apart.
 *
 * With `maxZoom` the grid stops at that level: pass the depth the server actually rendered
 * (`map_versions.tile_max_zoom`, ADR-028) and OL upscales the last level at deeper zooms instead of
 * requesting levels that do not exist.
 */
export function createMapTileGrid(extent: Extent, maxZoom?: number): TileGrid {
  const resolutions = pyramidResolutions(extent);
  return new TileGrid({
    extent,
    origin: [extent[0], extent[3]],
    resolutions: maxZoom === undefined ? resolutions : resolutions.slice(0, maxZoom + 1),
    tileSize: TILE_SIZE,
  });
}

export function extentCenter(extent: Extent): number[] {
  return getCenter(extent);
}

/** Status bar coordinate text; the background is a metre plane, so coordinates read as is. */
export function formatCoordinate(coordinate: number[] | undefined): string {
  if (!coordinate) return '—';
  const [x, y] = coordinate;
  return `x: ${x.toFixed(2)}, y: ${y.toFixed(2)} (m)`;
}

/** Status bar scale as 1:N, converting metres per screen pixel (assumes 96 dpi). */
export function formatScale(resolution: number | undefined): string {
  if (!resolution) return '—';
  const metersPerPixel = resolution;
  const screenMetersPerPixel = 0.0254 / 96;
  return `1:${Math.round(metersPerPixel / screenMetersPerPixel)}`;
}
