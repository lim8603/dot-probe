import type { components } from '../../api/types';
import { counterAmount, type CounterAmount } from './counterFormat';

type Counters = components['schemas']['RobotCountersView'];

/** Why a robot that waits for its counters to be restored cannot be restored just now. */
export type RestoreBlocked = 'not_connected' | 'needs_update';

/**
 * How much one counter lost when a restore went ahead before the earlier one's result was known:
 * what the earlier controller counted past the copy its restore was sent. `value` is `null` when it
 * cannot be confirmed; `at_least` when the earlier controller's last rows may not all be in.
 */
export interface OverlapMissing {
  /** The earlier restore request the amount was lost to. */
  request_id: string;
  /** The part the counter belongs to, or `null` for the robot's own counters. */
  part: string | null;
  item: string;
  unit: string;
  value: number | null;
  at_least: boolean;
}

/** What the counters view tells about restoring beyond whether it can be done. */
export interface RestoreFacts {
  blocked: RestoreBlocked | null;
  /** An earlier restore's result is not known: a restore now goes from the last copy the server holds. */
  previousUnknown: boolean;
  /** How many earlier restore requests of this robot still have no known result. */
  unknownRestores: number;
  missing: OverlapMissing[];
}

const BLOCKED = new Set<string>(['not_connected', 'needs_update']);

/**
 * Reads the restore facts off the counters view. Read loosely: a view that does not carry one reads
 * as nothing to tell, and a reason this console does not know is not shown as one it does.
 */
export function restoreFacts(counters: Counters): RestoreFacts {
  const view = counters as Counters & {
    restore_blocked?: unknown;
    previous_restore_unknown?: unknown;
    unknown_restores?: unknown;
    overlap_missing?: unknown;
  };
  const unknownRestores =
    typeof view.unknown_restores === 'number' && view.unknown_restores > 0 ? view.unknown_restores : 0;
  const blocked =
    typeof view.restore_blocked === 'string' && BLOCKED.has(view.restore_blocked)
      ? (view.restore_blocked as RestoreBlocked)
      : null;
  return {
    blocked,
    previousUnknown: view.previous_restore_unknown === true || unknownRestores > 0,
    unknownRestores,
    missing: Array.isArray(view.overlap_missing) ? (view.overlap_missing as OverlapMissing[]) : [],
  };
}

/** The missing amounts of one earlier restore request. */
export interface MissingFrom {
  requestId: string;
  rows: OverlapMissing[];
}

/**
 * The missing amounts grouped by the earlier restore they were lost to, in the order the server
 * lists them: each restore's share is its own, and they are not added up across restores.
 */
export function missingByRequest(missing: OverlapMissing[]): MissingFrom[] {
  const groups = new Map<string, OverlapMissing[]>();
  for (const m of missing) {
    const rows = groups.get(m.request_id);
    if (rows) rows.push(m);
    else groups.set(m.request_id, [m]);
  }
  return [...groups].map(([requestId, rows]) => ({ requestId, rows }));
}

/** How a missing amount is worded: exact, a floor, or not to be confirmed. */
export type MissingAmount = { key: 'unknown' } | { key: 'exact' | 'atLeast'; amount: CounterAmount };

/** The missing amount in the unit a person reads it in. */
export function missingAmount(missing: OverlapMissing, locale: string): MissingAmount {
  if (missing.value === null) return { key: 'unknown' };
  const amount = counterAmount({ item: missing.item, unit: missing.unit, value: missing.value, source: '' }, locale);
  return { key: missing.at_least ? 'atLeast' : 'exact', amount };
}
