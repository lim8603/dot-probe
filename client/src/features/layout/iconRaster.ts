/** Pictures kept before all are dropped: the looks of a site's robots at the few sizes a session zooms to. */
const RASTERS_KEPT = 600;

/** An SVG and who waits for it to be read; `null` once it has been. */
interface Drawing {
  image: HTMLImageElement;
  waiting: Set<() => void> | null;
}

const drawings = new Map<string, Drawing>();
const rasters = new Map<string, HTMLCanvasElement>();

/** Reads an SVG once, whatever sizes it is asked for in. */
function drawingOf(src: string): Drawing {
  const kept = drawings.get(src);
  if (kept) return kept;
  const image = new Image();
  const drawing: Drawing = { image, waiting: new Set() };
  drawings.set(src, drawing);
  image.onload = () => {
    const waiting = drawing.waiting;
    drawing.waiting = null;
    waiting?.forEach((ready) => ready());
  };
  image.src = src;
  return drawing;
}

/**
 * An SVG icon painted once at the size it is drawn, `px` canvas pixels a side.
 *
 * A browser keeps no pixels of an SVG image: it paints the vectors and their shadow again for every robot on
 * every frame, which with 300 robots took longer than all the map's own script.
 *
 * Only a look never seen before is blank at first, until its SVG has been read, and `onReady` is called then.
 * A new size of a known look is painted at once, or every robot would blink with each step of the zoom.
 */
export function rasterOf(src: string, px: number, onReady: () => void): HTMLCanvasElement {
  const drawing = drawingOf(src);
  const key = `${px}|${src}`;
  let canvas = rasters.get(key);
  if (!canvas) {
    if (rasters.size >= RASTERS_KEPT) rasters.clear();
    const made = document.createElement('canvas');
    made.width = px;
    made.height = px;
    // What a test reads the drawing from.
    made.dataset.src = src;
    const paint = () => made.getContext('2d')!.drawImage(drawing.image, 0, 0, px, px);
    // Before any `onReady`, which only then finds it painted.
    if (drawing.waiting) drawing.waiting.add(paint);
    else paint();
    rasters.set(key, made);
    canvas = made;
  }
  drawing.waiting?.add(onReady);
  return canvas;
}
