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

/** What the fleet has of one medium over the days asked for. */
export interface MediumMap {
  medium: SignalMedium;
  cells: SignalCells;
  zones: SignalZones;
  /** The newest gaps in the robots' reports; null while they are not to be shown. */
  drops: SignalDrops | null;
}

export interface SignalMap {
  /** How often the fleet adds to the map, in seconds. */
  everySecs: number;
  /** The media heard, in the order they are offered. */
  media: MediumMap[];
}

async function read<T>(path: string, token: string, signal: AbortSignal): Promise<T> {
  return (await (await fleetRequest(path, token, { signal })).json()) as T;
}

/**
 * The map of the last `days`, each medium asked for on its own. They are never drawn together: each has
 * thresholds of its own, and a place has a cell for each. An answer over all of them tells since when
 * any was heard, and its limits leave out the cells and drops of one for those of another.
 */
export async function fetchSignalMap(
  days: SignalPeriod,
  withDrops: boolean,
  token: string,
  signal: AbortSignal,
): Promise<SignalMap> {
  const ask = <T>(kind: string, medium: SignalMedium) =>
    read<T>(`/signal/${kind}?days=${days}&medium=${medium}`, token, signal);
  const answers = await Promise.all(
    MEDIA.map(async (medium) => ({ medium, cells: await ask<SignalCells>('cells', medium) })),
  );
  const media = await Promise.all(
    answers
      .filter(({ cells }) => cells.total_cells > 0)
      .map(async ({ medium, cells }) => {
        const [zones, drops] = await Promise.all([
          ask<SignalZones>('zones', medium),
          withDrops ? ask<SignalDrops>('drops', medium) : null,
        ]);
        return { medium, cells, zones, drops };
      }),
  );
  return { everySecs: answers[0].cells.window.every_secs, media };
}

/** The medium shown: the one picked while the map has it, else the first it has. */
export function mediumShown(media: readonly MediumMap[], picked: SignalMedium | null): MediumMap | null {
  return media.find(({ medium }) => medium === picked) ?? media[0] ?? null;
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
