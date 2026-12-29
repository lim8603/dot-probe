import type { Extent } from 'ol/extent';
import ImageLayer from 'ol/layer/Image';
import ImageCanvasSource from 'ol/source/ImageCanvas';

/** How good the wireless is in a cell; `unknown` = robots were there and none said. */
export type SignalGrade = 'good' | 'weak' | 'bad' | 'dead' | 'unknown';

/** What the signal layer draws, in map metres. */
export interface SignalMarks {
  /** The side of a cell. */
  cellM: number;
  /** By the middle of each cell. A cell no robot was in is not among them, and stays bare. */
  cells: readonly { x: number; y: number; grade: SignalGrade }[];
  /** Where reports broke off (`from`) and where the robot was heard again (`to`). */
  drops: readonly { from: [number, number]; to: [number, number] }[];
  /** A dead zone picked from the list. */
  picked: { min_x: number; min_y: number; max_x: number; max_y: number } | null;
}

/**
 * How a grade is marked: a square in the middle of its cell, the larger the worse, so the grades are
 * told apart without a colour and a dead area closes into one block. One neutral ink for all: the
 * colours of the map are the robots', the routes' and the zones'. The larger a square the thinner its
 * ink, or a dead area would stand out over the routes across it. `unknown` is a ring, no square, so
 * that it does not read as a weak signal.
 */
export const GRADE_MARK: Readonly<Record<SignalGrade, { side: number; alpha: number }>> = {
  good: { side: 0.18, alpha: 0.45 },
  weak: { side: 0.42, alpha: 0.34 },
  bad: { side: 0.68, alpha: 0.26 },
  dead: { side: 0.96, alpha: 0.2 },
  unknown: { side: 0.42, alpha: 0.4 },
};

/** What drawing needs of a 2D context. */
type Pen = Pick<
  CanvasRenderingContext2D,
  | 'arc'
  | 'beginPath'
  | 'fillRect'
  | 'globalAlpha'
  | 'fillStyle'
  | 'lineTo'
  | 'lineWidth'
  | 'moveTo'
  | 'setLineDash'
  | 'stroke'
  | 'strokeRect'
  | 'strokeStyle'
>;

/** Draws one grade's mark in a cell of `cell` px around `x`, `y`; a dead one is crossed out. */
export function drawGrade(pen: Pen, grade: SignalGrade, x: number, y: number, cell: number, ink: string) {
  const { side, alpha } = GRADE_MARK[grade];
  const size = Math.max(1, cell * side);
  pen.globalAlpha = alpha;
  if (grade === 'unknown') {
    pen.strokeStyle = ink;
    pen.lineWidth = Math.max(1, cell * 0.06);
    pen.beginPath();
    pen.arc(x, y, size / 2, 0, Math.PI * 2);
    pen.stroke();
    return;
  }
  pen.fillStyle = ink;
  pen.fillRect(x - size / 2, y - size / 2, size, size);
  if (grade !== 'dead' || cell < 8) return;
  const arm = size * 0.28;
  pen.globalAlpha = 0.5;
  pen.strokeStyle = ink;
  pen.lineWidth = Math.max(1, cell * 0.05);
  pen.beginPath();
  pen.moveTo(x - arm, y - arm);
  pen.lineTo(x + arm, y + arm);
  pen.moveTo(x - arm, y + arm);
  pen.lineTo(x + arm, y - arm);
  pen.stroke();
}

interface Inks {
  ink: string;
  paper: string;
  /** The outline of the picked zone. */
  pick: string;
}

/** Draws `marks` where they fall within `extent`, `pxPerM` device px to the metre; `dpr` = device px to the CSS px. */
export function paintSignal(pen: Pen, marks: SignalMarks, extent: Extent, pxPerM: number, dpr: number, inks: Inks) {
  const at = (x: number, y: number): [number, number] => [(x - extent[0]) * pxPerM, (extent[3] - y) * pxPerM];
  const half = marks.cellM / 2;
  for (const { x, y, grade } of marks.cells) {
    if (x + half < extent[0] || x - half > extent[2] || y + half < extent[1] || y - half > extent[3]) continue;
    drawGrade(pen, grade, ...at(x, y), marks.cellM * pxPerM, inks.ink);
  }
  pen.globalAlpha = 1;
  // Over a rim of the paper's colour, or a gap in a dead area is dark on dark.
  for (const [colour, width] of [[inks.paper, 4], [inks.ink, 1.5]] as const) {
    pen.strokeStyle = colour;
    pen.lineWidth = width * dpr;
    for (const drop of marks.drops) {
      const from = at(...drop.from);
      pen.setLineDash(colour === inks.ink ? [4 * dpr, 3 * dpr] : []);
      pen.beginPath();
      pen.moveTo(...from);
      pen.lineTo(...at(...drop.to));
      pen.stroke();
      pen.setLineDash([]);
      const arm = 4 * dpr;
      pen.beginPath();
      pen.moveTo(from[0] - arm, from[1] - arm);
      pen.lineTo(from[0] + arm, from[1] + arm);
      pen.moveTo(from[0] - arm, from[1] + arm);
      pen.lineTo(from[0] + arm, from[1] - arm);
      pen.stroke();
    }
  }
  if (marks.picked) {
    const { min_x, min_y, max_x, max_y } = marks.picked;
    const [left, top] = at(min_x, max_y);
    const gap = 3 * dpr;
    pen.globalAlpha = 1;
    pen.strokeStyle = inks.pick;
    pen.lineWidth = 2 * dpr;
    pen.strokeRect(left - gap, top - gap, (max_x - min_x) * pxPerM + gap * 2, (max_y - min_y) * pxPerM + gap * 2);
  }
}

/**
 * The map of the robots' wireless, drawn straight to one image rather than as features: a site has up
 * to 20,000 cells, and the image is kept while the view follows a robot.
 */
export default class SignalLayer extends ImageLayer<ImageCanvasSource> {
  private marks: SignalMarks | null = null;
  private inks: Inks = { ink: '', paper: '', pick: '' };

  constructor() {
    super({ visible: false });
    this.setSource(
      new ImageCanvasSource({
        canvasFunction: (extent, resolution, pixelRatio, size) => {
          const canvas = document.createElement('canvas');
          [canvas.width, canvas.height] = [Math.ceil(size[0]), Math.ceil(size[1])];
          const pen = canvas.getContext('2d');
          if (pen && this.marks) paintSignal(pen, this.marks, extent, pixelRatio / resolution, pixelRatio, this.inks);
          return canvas;
        },
      }),
    );
  }

  /** Shows `marks`, or nothing. */
  show(marks: SignalMarks | null, inks: Inks) {
    this.marks = marks;
    this.inks = inks;
    this.setVisible(marks !== null);
    if (marks) this.getSource()?.changed();
  }
}
