import type { TFunction } from 'i18next';

import type { components } from '../../api/types';

type PayloadInstance = components['schemas']['PayloadInstance'];
export type CorrectPayloadTracking = components['schemas']['CorrectPayloadTracking'];

/** What a place id names; `unknown` may carry the words a person gave for a place outside the site. */
export const PLACE_KINDS = ['port', 'node', 'robot', 'unknown'] as const;
export type PlaceKind = (typeof PLACE_KINDS)[number];

/** Whether places of `kind` belong to the site of one solution. */
export function isOnSite(kind: string): boolean {
  return kind === 'port' || kind === 'node';
}

/** Where a unit is, in words; null where nobody knows. A robot goes by its serial number. */
export function placeWord(
  t: TFunction<'solution'>,
  row: Pick<PayloadInstance, 'place_kind' | 'place_id'>,
  robotName: (id: string) => string | null,
): string | null {
  const id = row.place_id;
  if (!id) return null;
  switch (row.place_kind) {
    case 'port':
    case 'node':
      return t(`payloads.instances.place.at.${row.place_kind}`, { id });
    case 'robot':
      return t('payloads.instances.place.at.robot', { id: robotName(id) ?? id.slice(0, 8) });
    default:
      return id;
  }
}

/** What the correction form holds: a place and a count, both filled with what is recorded now. */
export interface TrackingValues {
  kind: string;
  solutionId: string;
  id: string;
  usage: string;
}

export function trackingValues(row: PayloadInstance): TrackingValues {
  return {
    kind: row.place_kind,
    solutionId: row.place_solution_id ?? '',
    id: row.place_id ?? '',
    usage: String(row.usage_count),
  };
}

/** Whether the place in `values` can be sent: only an unknown one may go without an id. */
export function isPlaceGiven(values: TrackingValues): boolean {
  if (values.kind === 'unknown') return true;
  return values.id.trim() !== '' && (!isOnSite(values.kind) || values.solutionId !== '');
}

/**
 * What `values` change of `row`, or null where nothing does. Each part goes only if it was changed:
 * the fleets may have moved or used the unit since `row` was read, and a part sent back as it was would
 * undo that. With each goes what the person saw, by which the server refuses to write over newer news.
 * The time seen goes back as the very text it came in: a `Date` would cut its microseconds.
 */
export function trackingChange(row: PayloadInstance, values: TrackingValues): CorrectPayloadTracking | null {
  const was = trackingValues(row);
  const id = values.id.trim();
  const moved =
    values.kind !== was.kind || id !== was.id || (isOnSite(values.kind) && values.solutionId !== was.solutionId);
  const counted = Number(values.usage) !== row.usage_count;
  if (!moved && !counted) return null;
  return {
    ...(moved && {
      place: { kind: values.kind, id: id || null, solution_id: isOnSite(values.kind) ? values.solutionId : null },
      seen_last_tracked_at: row.last_tracked_at ?? null,
    }),
    ...(counted && { usage_count: Number(values.usage), seen_usage_count: row.usage_count }),
  };
}
