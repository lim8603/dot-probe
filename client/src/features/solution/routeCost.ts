import type { components } from '../../api/generatedFleet';

export type RouteCostBody = components['schemas']['RouteCostBody'];
type DriveTimesBody = components['schemas']['DriveTimesBody'];
type BusyWeightsBody = components['schemas']['BusyWeightsBody'];

/** The two drive grades a route is timed for, in the order the policy tab lists them. */
export const DRIVE_GRADES = ['pivots', 'steers'] as const;
export type DriveGrade = (typeof DRIVE_GRADES)[number];

/** What each thing in a route's way adds, in the order the policy tab lists them; the reading period last. */
export const BUSY_KEYS = [
  'standing_ms',
  'following_ms',
  'opposing_ms',
  'bound_ms',
  'zone_turn_ms',
  'cap_ms',
  'every_ms',
] as const satisfies readonly (keyof BusyWeightsBody)[];
export type BusyKey = (typeof BUSY_KEYS)[number];

export type RouteCostRow =
  | { key: 'by'; by: 'time' | 'metres' }
  | { key: DriveGrade; drive: DriveTimesBody }
  | { key: BusyKey; ms: number };

/**
 * The rows the policy tab shows for the deployment's route cost.
 *
 * The drive grades show in both modes: costed by metres, a route's expected time is still its
 * length over the cruise speed. The congestion weights apply only to a route costed by time, so
 * they show only then.
 */
export function routeCostRows(cost: RouteCostBody): RouteCostRow[] {
  const rows: RouteCostRow[] = [
    { key: 'by', by: cost.by_time ? 'time' : 'metres' },
    ...DRIVE_GRADES.map((grade) => ({ key: grade, drive: cost[grade] })),
  ];
  if (cost.by_time) rows.push(...BUSY_KEYS.map((key) => ({ key, ms: cost.busy[key] })));
  return rows;
}

/**
 * A milli-unit value in its whole unit, exactly: 2680 ms → `2.68` s, 107 ms → `0.107` s, 1500 mm/s →
 * `1.5` m/s. Rounding would show a steering robot's 107 ms turn as 110.
 */
export function fromMilli(value: number): string {
  return String(value / 1000);
}
