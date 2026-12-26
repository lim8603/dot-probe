import type { Theme } from '@mui/material/styles';

import type { components } from '../../api/generatedFleet';
import { ROBOT_ARROW_PATH } from './robotMark';
import { CORNER_BADGE_GRID, cornerBadgeSvg } from './stateMarks';

type RobotStatus = components['schemas']['RobotStatus'];

/** How a robot marker's disc is painted: which part takes the status colour, and its outline. */
export type DiscBody =
  /** Filled. */
  | 'solid'
  /** A ring round an empty middle. */
  | 'hollow'
  /** A ring with a gap in it. */
  | 'open'
  /** Filled, with cut corners. */
  | 'cornered';

/**
 * How a robot's map marker says its status without colour. The shape on the disc says the kind
 * (`robotMark`) and a dashed edge says out of service, so the status takes the disc's own body and one
 * mark on it.
 */
export interface StatusMark {
  body: DiscBody;
  /** `bolt` = a corner badge, `slash` = a line across the disc. */
  mark: 'bolt' | 'slash' | null;
}

const STATUS_MARKS: Record<RobotStatus, StatusMark> = {
  Ready: { body: 'hollow', mark: null },
  Working: { body: 'solid', mark: null },
  Charging: { body: 'solid', mark: 'bolt' },
  Fault: { body: 'cornered', mark: null },
  Offline: { body: 'solid', mark: 'slash' },
  Starting: { body: 'open', mark: null },
};

const PLAIN: StatusMark = { body: 'solid', mark: null };

/** The mark of a status; a plain disc for a robot with none, or one this console does not know. */
export function statusMarkOf(status: RobotStatus | null): StatusMark {
  return (status && STATUS_MARKS[status]) ?? PLAIN;
}

/** Whether the middle of the disc is left empty, so what stands on it takes the status colour. */
export function isEmptyBody(body: DiscBody): boolean {
  return body === 'hollow' || body === 'open';
}

/** The grey of a status drawn as a line, where the grey of a filled disc is too faint. */
export function statusLineGrey(theme: Theme): string {
  return theme.palette.text.secondary;
}

/**
 * Roster status → colour. Marker, route and trail share the mapping so they read as one.
 *
 * Operating mode is not on this axis: map markers do not show the mode; the list and popup do.
 */
export function statusColor(theme: Theme, status: RobotStatus | null): string {
  const map: Record<RobotStatus, string> = {
    Ready: theme.palette.success.main,
    Working: theme.palette.primary.main,
    Charging: theme.palette.warning.main,
    Fault: theme.palette.error.main,
    Offline: theme.palette.text.disabled,
    Starting: statusLineGrey(theme),
  };
  return (status && map[status]) ?? theme.palette.text.disabled;
}

/** Glyph of `bolt` (`BoltOutlined`), the charging badge. */
export const BOLT_PATHS: readonly string[] = [
  'M11 21h-1l1-7H7.5c-.88 0-.33-.75-.31-.78C8.48 10.94 10.42 7.54 13.01 3h1l-1 7h3.51c.4 0 .62.19.4.66C12.97 17.55 11 21 11 21',
];

/** Width of the coloured ring of an empty body at full size, px. */
const RING = 2.6;
/** How much of its half side a cornered disc loses at each corner. */
const CORNER_CUT = 0.45;

/** The disc as SVG elements around `(c, c)`; `attrs` go on the outermost shape. */
export function discBodySvg(
  look: { body: DiscBody; fill: string; paper: string; edge: string; radius: number },
  c: number,
  attrs: string,
): string {
  const { body, fill, paper, edge, radius: r } = look;
  const rim = `stroke="${edge}" stroke-width="2" ${attrs}`;
  if (body === 'cornered') {
    const near = r * (1 - CORNER_CUT);
    const corners = [[-near, -r], [near, -r], [r, -near], [r, near], [near, r], [-near, r], [-r, near], [-r, -near]];
    return `<path d="M${corners.map(([x, y]) => `${c + x} ${c + y}`).join('L')}Z" fill="${fill}" ${rim}/>`;
  }
  if (!isEmptyBody(body)) return `<circle cx="${c}" cy="${c}" r="${r}" fill="${fill}" ${rim}/>`;
  // Just inside the edge's own line.
  const ring = r - 1 - RING / 2;
  const round = 2 * Math.PI * ring;
  const gap = body === 'open' ? ` stroke-dasharray="${round * 0.75} ${round * 0.25}"` : '';
  return (
    `<circle cx="${c}" cy="${c}" r="${r}" fill="${paper}" ${rim}/>` +
    `<circle cx="${c}" cy="${c}" r="${ring}" fill="none" stroke="${fill}" stroke-width="${RING}"${gap}/>`
  );
}

/**
 * The line across an offline robot's disc as SVG elements around `(c, c)`. It reaches past the rim, so
 * the marker's outline changes too.
 */
export function slashSvg(ink: string, edge: string, radius: number, c: number): string {
  const reach = (radius + 3) * Math.SQRT1_2;
  const line = (stroke: string, width: number) =>
    `<path d="M${c - reach} ${c - reach}L${c + reach} ${c + reach}" stroke="${stroke}" stroke-width="${width}" stroke-linecap="round"/>`;
  return line(edge, 5) + line(ink, 2.4);
}

const slashSrcs = new Map<string, string>();

/** The slash as an icon on the disc's own grid (`grid` units, rasterised at 2×), sharing its anchor and scale. */
export function statusSlashSrc(ink: string, edge: string, radius: number, grid: number): string {
  const key = `${ink}|${edge}|${radius}|${grid}`;
  const cached = slashSrcs.get(key);
  if (cached) return cached;
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" width="${grid * 2}" height="${grid * 2}" viewBox="0 0 ${grid} ${grid}">` +
    `${slashSvg(ink, edge, radius, grid / 2)}</svg>`;
  const src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
  slashSrcs.set(key, src);
  return src;
}

/** A status as the map draws it on a plain robot at full size, for the legend. */
export function statusLegendSrc(theme: Theme, status: RobotStatus): string {
  const { body, mark } = statusMarkOf(status);
  const paper = theme.palette.background.paper;
  const edge = theme.palette.common.white;
  const fill = statusColor(theme, status);
  const radius = 10.5;
  const c = 15;
  const { main, contrastText } = theme.palette.warning;
  const badge = `<g transform="translate(${c + 2} ${c - 2.5}) scale(${15 / CORNER_BADGE_GRID})">${cornerBadgeSvg(main, paper, BOLT_PATHS, contrastText)}</g>`;
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" width="60" height="60" viewBox="0 0 30 30">` +
    discBodySvg({ body, fill, paper, edge, radius }, c, '') +
    `<path transform="translate(${c} ${c}) rotate(45) scale(0.5) translate(-12 -12)" d="${ROBOT_ARROW_PATH}" fill="${isEmptyBody(body) ? fill : edge}"/>` +
    (mark === 'slash' ? slashSvg(statusLineGrey(theme), edge, radius, c) : '') +
    (mark === 'bolt' ? badge : '') +
    `</svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}
