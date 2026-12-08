import type { components } from '../../api/types';

type CounterValue = components['schemas']['CounterValue'];

/** A robot's own counters by group, each group in the order it is read. */
const GROUPS = {
  running: ['pc_on_s', 'server_run_s', 'automatic_s', 'task_s'],
  work: ['odometer_m', 'tasks_done', 'transfers', 'estop_entries'],
  charge: ['charges', 'charge_s', 'charge_ah'],
  boot: ['os_boots', 'server_starts'],
} as const;

/** Bookkeeping the robot keeps for its own arithmetic, not a fact about the robot. */
const INTERNAL = new Set(['pc_on_boot_base_s']);

export type CounterGroup = keyof typeof GROUPS | 'other';

export interface GroupedCounters {
  group: CounterGroup;
  rows: CounterValue[];
}

/**
 * Sorts a robot's counters into their groups. A counter a newer robot sends and this console does
 * not know goes to `other` instead of being dropped; one the robot did not send has no row, which
 * is not the same as zero.
 */
export function groupCounters(values: CounterValue[]): GroupedCounters[] {
  const byItem = new Map(values.map((v) => [v.item, v]));
  const known = new Set<string>(Object.values(GROUPS).flat());
  const grouped: GroupedCounters[] = Object.entries(GROUPS).map(([group, items]) => ({
    group: group as CounterGroup,
    rows: items.flatMap((item) => byItem.get(item) ?? []),
  }));
  grouped.push({ group: 'other', rows: values.filter((v) => !known.has(v.item) && !INTERNAL.has(v.item)) });
  return grouped.filter((g) => g.rows.length > 0);
}

/** How an amount is worded: the key under `counters.amount` and what fills it. */
export interface CounterAmount {
  key: 'hoursMinutes' | 'minutes' | 'seconds' | 'km' | 'm' | 'ah' | 'times' | 'tasks' | 'raw';
  values: Record<string, string>;
}

/** The value in the unit a person reads it in. */
export function counterAmount({ item, unit, value }: CounterValue, locale: string): CounterAmount {
  const number = (n: number, digits = 0) =>
    new Intl.NumberFormat(locale, { maximumFractionDigits: digits }).format(n);
  switch (unit) {
    case 's': {
      // Rounded down: a counter never reads more than was counted.
      const seconds = Math.floor(value);
      if (seconds < 60) return { key: 'seconds', values: { s: number(seconds) } };
      const minutes = Math.floor(seconds / 60);
      if (minutes < 60) return { key: 'minutes', values: { m: number(minutes) } };
      return { key: 'hoursMinutes', values: { h: number(Math.floor(minutes / 60)), m: number(minutes % 60) } };
    }
    case 'm':
      return value < 1000
        ? { key: 'm', values: { n: number(Math.floor(value)) } }
        : { key: 'km', values: { n: number(Math.floor(value / 100) / 10, 1) } };
    case 'Ah':
      return { key: 'ah', values: { n: number(value, 1) } };
    case 'count':
      return { key: item === 'tasks_done' ? 'tasks' : 'times', values: { n: number(value) } };
    default:
      return { key: 'raw', values: { n: number(value, 3), unit } };
  }
}
