import { common } from '@mui/material/colors';

/**
 * How a robot's map marker shows its kind. The disc says the status (`statusMark`) and a dashed edge
 * says out of service, so the kind is said by shape alone: AMR and AGV by the arrow (an AGV's carries a bar
 * under it), the rest by a glyph in the disc.
 *
 * `arrow` is also the mark of a robot whose kind is not known (not in master data).
 */
export type RobotMark = 'arrow' | 'arrowBar' | 'fork' | 'figure' | 'paw' | 'arm';

/** The mark for a master data `robot_kind`; anything unknown draws as the plain arrow. */
export function robotMarkOf(kind: string | null | undefined): RobotMark {
  switch (kind) {
    case 'agv':
      return 'arrowBar';
    case 'forklift':
      return 'fork';
    case 'humanoid':
      return 'figure';
    case 'quadruped':
      return 'paw';
    case 'cobot':
    case 'manipulator':
      return 'arm';
    default:
      return 'arrow';
  }
}

/**
 * Disc size in px below which the kind glyph and the AGV bar are left out. In a 13 px disc a glyph
 * reads as a smudge; zoomed out, status and heading come first.
 */
export const KIND_DETAIL_MIN_PX = 16;

/** What a marker draws on its disc at a given disc size. */
export interface RobotMarkParts {
  /** The white heading arrow, with the AGV bar or without; `null` when the heading is a notch. */
  arrow: 'plain' | 'bar' | null;
  /** The kind glyph upright in the disc. */
  glyph: boolean;
  /** A notch outside the rim pointing the heading: for moving kinds whose glyph must not turn. */
  notch: boolean;
}

export function robotMarkParts(mark: RobotMark, discPx: number): RobotMarkParts {
  const detail = discPx >= KIND_DETAIL_MIN_PX;
  switch (mark) {
    case 'arrow':
      return { arrow: 'plain', glyph: false, notch: false };
    case 'arrowBar':
      return { arrow: detail ? 'bar' : 'plain', glyph: false, notch: false };
    case 'arm':
      // A fixed arm does not travel, so its heading means nothing on the map.
      return { arrow: null, glyph: detail, notch: false };
    default:
      // A side-view or standing glyph turned with the heading would lie on its side or upside down.
      return { arrow: null, glyph: detail, notch: true };
  }
}

/** The heading arrow (the mockup's `navArrow`), on a 24 grid pointing north. */
export const ROBOT_ARROW_PATH =
  'M12 3.4 19.6 20.6a.6.6 0 0 1-.83.75L12 17.9l-6.77 3.45a.6.6 0 0 1-.83-.75z';

/** Raster size of the 24-grid arrow and glyph icons; scaled down to the drawn size. */
export const ROBOT_ICON_INTRINSIC = 48;

/**
 * A 24-grid SVG as a data URI for an OL `Icon`.
 *
 * SVG because `RegularShape` cannot draw a concave polygon. A data URI rather than a canvas because
 * OL's `IconImage` cache keys on the `src` string, and a canvas would create a new image per robot
 * per frame. Width and height are explicit because without an intrinsic size the browser rasterises
 * at 300×150.
 */
const svgSrc = (inner: string) =>
  `data:image/svg+xml;charset=utf-8,${encodeURIComponent(
    `<svg xmlns="http://www.w3.org/2000/svg" width="${ROBOT_ICON_INTRINSIC}" height="${ROBOT_ICON_INTRINSIC}" ` +
      `viewBox="0 0 24 24">${inner}</svg>`,
  )}`;

const arrowSrcs = new Map<string, string>();

/**
 * The heading arrow in `ink`: white on a filled disc. An AGV's (`bar`) is a little smaller and higher,
 * with a short bar under it that turns with it.
 */
export function robotArrowSrc(kind: 'plain' | 'bar', ink: string = common.white): string {
  const key = `${kind}|${ink}`;
  let src = arrowSrcs.get(key);
  if (!src) {
    const arrow = `<path d="${ROBOT_ARROW_PATH}" fill="${ink}"/>`;
    src = svgSrc(
      kind === 'plain'
        ? arrow
        : `<g transform="translate(12 10.4) scale(0.85) translate(-12 -12)">${arrow}</g>` +
            `<rect x="7.6" y="20.2" width="8.8" height="2.4" rx="1.2" fill="${ink}"/>`,
    );
    arrowSrcs.set(key, src);
  }
  return src;
}

/**
 * Glyph paths: the filled MUI icons `Forklift`, `Pets` and `PrecisionManufacturing`, and a robot
 * figure of our own for the humanoid. The figure is a whole body (antenna, head with a visor, torso,
 * arms) because a robot face alone (`SmartToy`) reads as a loaf at the 13 px it is drawn at.
 */
const GLYPH_INNER: Record<Exclude<RobotMark, 'arrow' | 'arrowBar'>, string> = {
  fork:
    '<path d="M23 17v2h-5V3h2v14zm-6.27-1.85c.17.42.27.87.27 1.35 0 1.93-1.57 3.5-3.5 3.5-1.4 0-2.6-.82-3.16-2H6.83A2.99 2.99 0 0 1 4 20c-1.66 0-3-1.34-3-3 0-.89.39-1.69 1-2.24V10h2V4h8zM5 17c0-.55-.45-1-1-1s-1 .45-1 1 .45 1 1 1 1-.45 1-1m8.65-4-2.97-7H6v4l2.92 3zM15 16.5c0-.83-.67-1.5-1.5-1.5s-1.5.67-1.5 1.5.67 1.5 1.5 1.5 1.5-.67 1.5-1.5"/>',
  figure:
    '<circle cx="12" cy="2.6" r="1.6"/><rect x="11.2" y="3.6" width="1.6" height="2.4"/>' +
    '<path fill-rule="evenodd" d="M9.5 5.5h5a4 4 0 0 1 4 4v.5a4 4 0 0 1-4 4h-5a4 4 0 0 1-4-4v-.5a4 4 0 0 1 4-4m0 2.3a1.8 1.8 0 0 0-1.8 1.8v.3a1.8 1.8 0 0 0 1.8 1.8h5a1.8 1.8 0 0 0 1.8-1.8v-.3a1.8 1.8 0 0 0-1.8-1.8z"/>' +
    '<circle cx="10.3" cy="9.75" r=".9"/><circle cx="13.7" cy="9.75" r=".9"/>' +
    '<rect x="8" y="15.5" width="8" height="6.5" rx="2.2"/>' +
    '<rect x="5" y="16" width="2.2" height="5" rx="1.1"/><rect x="16.8" y="16" width="2.2" height="5" rx="1.1"/>',
  paw:
    '<circle cx="4.5" cy="9.5" r="2.5"/><circle cx="9" cy="5.5" r="2.5"/><circle cx="15" cy="5.5" r="2.5"/>' +
    '<circle cx="19.5" cy="9.5" r="2.5"/>' +
    '<path d="M17.34 14.86c-.87-1.02-1.6-1.89-2.48-2.91-.46-.54-1.05-1.08-1.75-1.32q-.165-.06-.33-.09c-.25-.04-.52-.04-.78-.04s-.53 0-.79.05q-.165.03-.33.09c-.7.24-1.28.78-1.75 1.32-.87 1.02-1.6 1.89-2.48 2.91-1.31 1.31-2.92 2.76-2.62 4.79.29 1.02 1.02 2.03 2.33 2.32.73.15 3.06-.44 5.54-.44h.18c2.48 0 4.81.58 5.54.44 1.31-.29 2.04-1.31 2.33-2.32.31-2.04-1.3-3.49-2.61-4.8"/>',
  arm:
    '<path d="m19.93 8.21-3.6 1.68L14 7.7V6.3l2.33-2.19 3.6 1.68c.38.18.82.01 1-.36.18-.38.01-.82-.36-1L16.65 2.6c-.38-.18-.83-.1-1.13.2l-1.74 1.6c-.18-.24-.46-.4-.78-.4-.55 0-1 .45-1 1v1H8.82C8.34 4.65 6.98 3.73 5.4 4.07c-1.16.25-2.15 1.25-2.36 2.43-.22 1.32.46 2.47 1.48 3.08L7.08 18H4v3h13v-3h-3.62L8.41 8.77c.17-.24.31-.49.41-.77H12v1c0 .55.45 1 1 1 .32 0 .6-.16.78-.4l1.74 1.6c.3.3.75.38 1.13.2l3.92-1.83c.38-.18.54-.62.36-1-.18-.37-.62-.54-1-.36M6 8c-.55 0-1-.45-1-1s.45-1 1-1 1 .45 1 1-.45 1-1 1"/>',
};

const glyphSrcs = new Map<string, string>();

/** The kind glyph in `ink` on a 24 grid, white on a filled disc; `null` for the arrow marks. */
export function robotGlyphSrc(mark: RobotMark, ink: string = common.white): string | null {
  if (mark === 'arrow' || mark === 'arrowBar') return null;
  const key = `${mark}|${ink}`;
  let src = glyphSrcs.get(key);
  if (!src) {
    src = svgSrc(`<g fill="${ink}">${GLYPH_INNER[mark]}</g>`);
    glyphSrcs.set(key, src);
  }
  return src;
}

const notchSrcs = new Map<string, string>();

/**
 * The heading notch: a triangle in the status colour just outside the rim, pointing north, on the
 * disc's own grid (`grid` units, rasterised at 2×) so it shares the disc's anchor and scale.
 */
export function robotNotchSrc(fill: string, edge: string, radius: number, grid: number): string {
  const key = `${fill}|${edge}|${radius}|${grid}`;
  const cached = notchSrcs.get(key);
  if (cached) return cached;
  const c = grid / 2;
  const tip = c - radius - 7;
  const base = c - radius + 0.5;
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" width="${grid * 2}" height="${grid * 2}" viewBox="0 0 ${grid} ${grid}">` +
    `<path d="M${c} ${tip} L${c + 4.5} ${base} L${c - 4.5} ${base} Z" fill="${fill}" stroke="${edge}" ` +
    `stroke-width="1.2" stroke-linejoin="round"/></svg>`;
  const src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
  notchSrcs.set(key, src);
  return src;
}
