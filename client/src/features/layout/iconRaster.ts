/** Pictures kept before all are dropped: the looks of a site's robots at the few sizes a session zooms to. */
const RASTERS_KEPT = 600;

interface Raster {
  canvas: HTMLCanvasElement;
  /** Who waits for the picture; `null` once it is there. */
  waiting: Set<() => void> | null;
}

const rasters = new Map<string, Raster>();

/**
 * An SVG icon painted once at the size it is drawn, `px` canvas pixels a side.
 *
 * A browser keeps no pixels of an SVG image: it paints the vectors and their shadow again for every robot on
 * every frame, which with 300 robots took longer than all the map's own script. The canvas is blank until the
 * SVG has been read, and `onReady` is called when it is not any more.
 */
export function rasterOf(src: string, px: number, onReady: () => void): HTMLCanvasElement {
  const key = `${px}|${src}`;
  const kept = rasters.get(key);
  if (kept) {
    kept.waiting?.add(onReady);
    return kept.canvas;
  }
  if (rasters.size >= RASTERS_KEPT) rasters.clear();

  const canvas = document.createElement('canvas');
  canvas.width = px;
  canvas.height = px;
  // What a test reads the drawing from.
  canvas.dataset.src = src;
  const raster: Raster = { canvas, waiting: new Set([onReady]) };
  rasters.set(key, raster);
  const image = new Image();
  image.onload = () => {
    canvas.getContext('2d')!.drawImage(image, 0, 0, px, px);
    const waiting = raster.waiting;
    raster.waiting = null;
    waiting?.forEach((ready) => ready());
  };
  image.src = src;
  return canvas;
}
