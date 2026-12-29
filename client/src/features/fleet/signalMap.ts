import type { components } from '../../api/generatedFleet';
import type { OverlayDocument } from '../layout/overlayTypes';
import type { SignalGrade } from '../layout/signalLayer';
import { fleetRequest } from './fleetRest';

export type SignalCells = components['schemas']['SignalCells'];
export type SignalZones = components['schemas']['SignalZones'];
export type SignalDrops = components['schemas']['SignalDrops'];
export type SignalZone = components['schemas']['SignalZone'];
export type SignalMedium = components['schemas']['SignalMedium'];

/** Best first, as the legend reads; `unknown` stands apart from them. */
export const SIGNAL_GRADES = ['good', 'weak', 'bad', 'dead', 'unknown'] as const satisfies readonly SignalGrade[];

/** The periods a person may pick, in days; the fleet keeps 90. */
export const SIGNAL_PERIODS = [1, 7, 30] as const;
export type SignalPeriod = (typeof SIGNAL_PERIODS)[number];

/** The media in the order they are offered; one that robots do not name comes last. */
const MEDIA = ['wifi', 'cellular', 'unknown'] as const satisfies readonly SignalMedium[];

async function read<T>(path: string, token: string, signal: AbortSignal): Promise<T> {
  return (await (await fleetRequest(path, token, { signal })).json()) as T;
}

/** The cells and the dead zones of the last `days`, of every medium: which one is shown is picked here. */
export async function fetchSignalMap(
  days: SignalPeriod,
  token: string,
  signal: AbortSignal,
): Promise<{ cells: SignalCells; zones: SignalZones }> {
  const [cells, zones] = await Promise.all([
    read<SignalCells>(`/signal/cells?days=${days}`, token, signal),
    read<SignalZones>(`/signal/zones?days=${days}`, token, signal),
  ]);
  return { cells, zones };
}

/** The newest gaps in the robots' reports of the last `days`. */
export function fetchSignalDrops(days: SignalPeriod, token: string, signal: AbortSignal): Promise<SignalDrops> {
  return read<SignalDrops>(`/signal/drops?days=${days}`, token, signal);
}

/**
 * The media the map has cells of. They are never drawn together: each has thresholds of its own, and
 * a place has a cell for each.
 */
export function mediaOf(cells: SignalCells | null): SignalMedium[] {
  const seen = new Set(cells?.cells.map((cell) => cell.medium));
  return MEDIA.filter((medium) => seen.has(medium));
}

/** The medium shown: the one picked while the map has it, else the first it has. */
export function mediumShown(media: readonly SignalMedium[], picked: SignalMedium | null): SignalMedium | null {
  return picked && media.includes(picked) ? picked : (media[0] ?? null);
}

/** What two zones are told apart by: their box, one medium being shown at a time. */
export const zoneKey = (zone: SignalZone) => `${zone.min_x}:${zone.min_y}:${zone.max_x}:${zone.max_y}`;

/** The name of the node nearest a point, by which people know the place; null on a floor without nodes. */
export function nodeNear(doc: Pick<OverlayDocument, 'nodes'> | null | undefined, x: number, y: number): string | null {
  let best: { name: string; distance: number } | null = null;
  for (const node of doc?.nodes ?? []) {
    const distance = Math.hypot(node.position.x - x, node.position.y - y);
    if (!best || distance < best.distance) best = { name: node.label || node.id, distance };
  }
  return best?.name ?? null;
}

/** A rate as people say it: one decimal, and none past ten. A rate too low to show is not shown as none. */
export function rateText(perHour: number): string {
  if (perHour > 0 && perHour < 0.1) return '< 0.1';
  return perHour < 10 ? String(Math.round(perHour * 10) / 10) : String(Math.round(perHour));
}
