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
 * The pyramid step at which the whole site fits on screen.
 *
 * `view.fit()` is not used: a view that moves only on pyramid steps snaps the arbitrary resolution
 * fit computes to a more zoomed-in step, which crops the edges (a robot at the origin ends up off
 * screen). Instead this picks the most zoomed-in (smallest) step that is at least `need`, the
 * resolution at which everything fits.
 */
export function fitResolution(extent: Extent, size: number[]): number {
  const width = extent[2] - extent[0];
  const height = extent[3] - extent[1];
  const need = Math.max(width / size[0], height / size[1]);
  const usable = pyramidResolutions(extent).filter((r) => r >= need);
  // A viewport narrower than one tile has no fitting step; return `need` itself.
  return usable.length > 0 ? usable[usable.length - 1] : need;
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
