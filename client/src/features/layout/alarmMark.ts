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
  /** Filled or outlined tag, which keeps grades of one tone apart without colour. */
  filled: boolean;
  /** A second ring outside the first, for the highest grade alone, as on the alarm list's chip. */
  doubled: boolean;
  /**
   * The robot's name stands in a tag above it. A caution is ringed only: it asks for nobody to go, and a
   * name for each would bury the ones that do.
   */
  named: boolean;
}

/** The mark of an alarm grade; `null` when there is none, or a grade this console does not know. */
export function alarmMarkOf(grade: string | null | undefined): AlarmMark | null {
  switch (grade) {
    case 'Critical':
      return { rank: 5, tone: 'error', filled: true, doubled: true, named: true };
    case 'Emergency':
      return { rank: 4, tone: 'error', filled: true, doubled: false, named: true };
    case 'Danger':
      return { rank: 3, tone: 'error', filled: false, doubled: false, named: true };
    case 'Warning':
      return { rank: 2, tone: 'warning', filled: true, doubled: false, named: true };
    case 'Caution':
      return { rank: 1, tone: 'warning', filled: false, doubled: false, named: false };
    default:
      return null;
  }
}

/** Side of the square tile that carries the tag's glyph, px. */
export const ALARM_TILE_PX = 16;

/** A triangle for yellow grades and an octagon for red ones, on a 16 grid, so the tone reads without colour. */
const TILE_GLYPHS: Record<AlarmMark['tone'], string> = {
  warning: 'M8 2.6 14 13H2Z',
  error: 'M5.7 2.5h4.6l3.2 3.2v4.6l-3.2 3.2H5.7L2.5 10.3V5.7Z',
};

const tileSrcs = new Map<string, string>();

/**
 * The tag's glyph tile, rasterised at 2×. `ink` draws the glyph and `ground` the tile, and the
 * exclamation mark is cut out of the glyph in the tile's colour.
 */
export function alarmTileSrc(tone: AlarmMark['tone'], ink: string, ground: string, edge: string): string {
  const key = `${tone}|${ink}|${ground}|${edge}`;
  const cached = tileSrcs.get(key);
  if (cached) return cached;
  const px = ALARM_TILE_PX;
  const [top, bottom, dot] = tone === 'warning' ? [6, 9.4, 11.3] : [4.8, 8.8, 11];
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" width="${px * 2}" height="${px * 2}" viewBox="0 0 ${px} ${px}">` +
    `<rect x="0.5" y="0.5" width="${px - 1}" height="${px - 1}" fill="${ground}" stroke="${edge}"/>` +
    `<path d="${TILE_GLYPHS[tone]}" fill="${ink}"/>` +
    `<path d="M8 ${top}V${bottom}" stroke="${ground}" stroke-width="1.5"/>` +
    `<circle cx="8" cy="${dot}" r="0.85" fill="${ground}"/></svg>`;
  const src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
  tileSrcs.set(key, src);
  return src;
}
