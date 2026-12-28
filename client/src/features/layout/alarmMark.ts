import { alpha } from '@mui/material/styles';

/**
 * How a robot's map marker shows its highest standing alarm.
 *
 * The disc's colour says the status, and a robot keeps `Working` or `Charging` while most alarms
 * stand on it, so an alarm needs a mark of its own or the map shows nothing of it.
 */
export interface AlarmMark {
  /** Draw order and label precedence: a higher grade covers a lower one, and any alarm covers none. */
  rank: number;
  /** MUI palette key, as on the alarm list. */
  tone: 'warning' | 'error';
  /** Rings with cut corners rather than round ones: the red grades, whose tag shows an octagon. */
  cornered: boolean;
  /**
   * Filled or outlined tag and ring, which keeps grades of one tone apart without colour. The fill is solid:
   * a tint between ring and disc is lost at the size the map draws.
   */
  filled: boolean;
  /** A second ring outside the first, for the highest grade alone, as on the alarm list's chip. */
  doubled: boolean;
  /**
   * The robot's name stands in a tag above it. A caution is ringed only: it asks for nobody to go, and a
   * name for each would bury the ones that do.
   */
  named: boolean;
}

/**
 * The mark of an alarm grade; `null` when there is none, or a grade this console does not know.
 *
 * The rings alone tell all five grades apart without colour: where robots crowd, the tag has no room.
 */
export function alarmMarkOf(grade: string | null | undefined): AlarmMark | null {
  switch (grade) {
    case 'Critical':
      return { rank: 5, tone: 'error', cornered: true, filled: true, doubled: true, named: true };
    case 'Emergency':
      return { rank: 4, tone: 'error', cornered: true, filled: true, doubled: false, named: true };
    case 'Danger':
      return { rank: 3, tone: 'error', cornered: true, filled: false, doubled: false, named: true };
    case 'Warning':
      return { rank: 2, tone: 'warning', cornered: false, filled: true, doubled: false, named: true };
    case 'Caution':
      return { rank: 1, tone: 'warning', cornered: false, filled: false, doubled: false, named: false };
    default:
      return null;
  }
}

/** Steps outward from a robot's disc to its alarm ring, and to the second one, at full size, px. */
export const ALARM_RING_GAP = 3.5;
/** Line of an alarm ring at full size, px. It still reads on the smallest marker. */
export const ALARM_RING_LINE = 2.5;
/**
 * How much of its half side a cornered ring loses at each corner. A regular octagon loses 0.59 and at this
 * size strays from a circle by about 1 px, which nobody sees.
 */
const CORNER_CUT = 0.3;

export interface AlarmRings extends Pick<AlarmMark, 'cornered' | 'filled' | 'doubled'> {
  /** Colour of the rings. */
  tone: string;
  /** Radius of the inner ring, or half the side of a cornered one. */
  radius: number;
}

/** The rings as SVG elements around `(c, c)`, to go under the robot's disc in its icon. */
export function alarmRingsSvg({ tone, radius, cornered, filled, doubled }: AlarmRings, c: number): string {
  const ring = (r: number, fill: string, stroke: string) => {
    const paint = `fill="${fill}" stroke="${stroke}" stroke-width="${ALARM_RING_LINE}"`;
    if (!cornered) return `<circle cx="${c}" cy="${c}" r="${r}" ${paint}/>`;
    const near = r * (1 - CORNER_CUT);
    const corners = [[-near, -r], [near, -r], [r, -near], [r, near], [near, r], [-near, r], [-r, near], [-r, -near]];
    return `<path d="M${corners.map(([x, y]) => `${c + x} ${c + y}`).join('L')}Z" ${paint}/>`;
  };
  return (
    ring(radius, filled ? tone : 'none', tone) +
    (doubled ? ring(radius + ALARM_RING_GAP, 'none', alpha(tone, 0.55)) : '')
  );
}

/** The 16 px grid the tag's glyphs are drawn on. */
const GLYPH_GRID = 16;

/** A triangle for yellow grades and an octagon for red ones, so the tone reads without colour. */
export const ALARM_GLYPHS: Record<AlarmMark['tone'], string> = {
  warning: 'M8 2.6 14 13H2Z',
  error: 'M5.7 2.5h4.6l3.2 3.2v4.6l-3.2 3.2H5.7L2.5 10.3V5.7Z',
};

/** Side padding of the tag's name plate, px. */
const TAG_PAD = 4;
/** Tags kept before all are dropped: every robot of a large site in both themes. */
const TAGS_KEPT = 1_000;

export interface AlarmTagLook {
  name: string;
  tone: AlarmMark['tone'];
  /** Colour of the glyph and the name. */
  ink: string;
  ground: string;
  edge: string;
  font: string;
  /** Size of the name in `font`, px. */
  textWidth: number;
  textHeight: number;
  /** Canvas pixels to a CSS px, the map's own, so that the tag is drawn dot for dot. */
  pixelRatio: number;
}

export interface AlarmTag {
  image: HTMLCanvasElement;
  /** Height in CSS px. */
  height: number;
  /** How far right of the robot the image's middle stands, CSS px. */
  shift: number;
}

const tags = new Map<string, AlarmTag>();

/** Drops every kept tag, for when a font has arrived and the names measure and look otherwise. */
export function forgetAlarmTags(): void {
  tags.clear();
}

/**
 * Name tag of a robot with an alarm: a glyph tile and the name on a plate, as one picture, kept.
 *
 * As text on the map a tag is laid out anew for every robot on every frame, even one that then finds no
 * room, and most find none where every robot has an alarm.
 */
export function alarmTagOf(look: AlarmTagLook): AlarmTag {
  const key = Object.values(look).join('|');
  const kept = tags.get(key);
  if (kept) return kept;
  if (tags.size >= TAGS_KEPT) tags.clear();

  const { name, tone, ink, ground, edge, font, textWidth, textHeight, pixelRatio } = look;
  // As tall as the plate: the line, a pixel of padding above and below, and the outline.
  const tile = Math.round(textHeight) + 3;
  const plate = { width: textWidth + 2 * TAG_PAD, height: textHeight + 2 };
  const image = document.createElement('canvas');
  // Half an outline more on every side.
  image.width = Math.ceil((tile + plate.width + 1) * pixelRatio);
  image.height = Math.ceil((tile + 1) * pixelRatio);
  // What a test reads the name from: it is no text of the map's any more.
  image.dataset.name = name;
  const context = image.getContext('2d')!;
  context.scale(pixelRatio, pixelRatio);
  context.translate(0.5, 0.5);

  context.save();
  context.scale(tile / GLYPH_GRID, tile / GLYPH_GRID);
  context.fillStyle = ground;
  context.strokeStyle = edge;
  context.fillRect(0.5, 0.5, GLYPH_GRID - 1, GLYPH_GRID - 1);
  context.strokeRect(0.5, 0.5, GLYPH_GRID - 1, GLYPH_GRID - 1);
  context.fillStyle = ink;
  context.fill(new Path2D(ALARM_GLYPHS[tone]));
  // The exclamation mark is cut out of the glyph in the tile's colour.
  const [top, bottom, dot] = tone === 'warning' ? [6, 9.4, 11.3] : [4.8, 8.8, 11];
  context.strokeStyle = ground;
  context.lineWidth = 1.5;
  context.stroke(new Path2D(`M8 ${top}V${bottom}`));
  context.fillStyle = ground;
  context.beginPath();
  context.arc(8, dot, 0.85, 0, 2 * Math.PI);
  context.fill();
  context.restore();

  const plateTop = (tile - plate.height) / 2;
  context.fillStyle = ground;
  context.strokeStyle = edge;
  context.lineWidth = 1;
  context.fillRect(tile, plateTop, plate.width, plate.height);
  context.strokeRect(tile, plateTop, plate.width, plate.height);
  context.font = font;
  context.fillStyle = ink;
  context.textAlign = 'center';
  context.textBaseline = 'middle';
  context.fillText(name, tile + plate.width / 2, tile / 2);

  // Tile and plate stand centred on the robot; rounding up to whole pixels adds a little on the right.
  const shift = (image.width / pixelRatio - (tile + plate.width + 1)) / 2;
  const tag = { image, height: tile, shift };
  tags.set(key, tag);
  return tag;
}
