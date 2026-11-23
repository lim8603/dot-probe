import { describe, expect, it } from 'vitest';

import { actRows, changeText, endingTotals, type OrderEndingTally, unfinishedRows } from './orderEndings';

const tally = (partial: Partial<OrderEndingTally>): OrderEndingTally => ({ days: 7, held_since_ms: 0, acts: [], endings: [], ...partial });

describe('actRows', () => {
  it('groups acts by what held the order, most first, with the period before from the doubled window', () => {
    const current = tally({
      acts: [
        { act: 'resumed', cause: 'emergency_stop', count: 7 },
        { act: 'settled', cause: 'task_failed', count: 5 },
        { act: 'resumed', cause: 'task_failed', count: 4 },
        { act: 'redirected', cause: 'task_failed', count: 1 },
      ],
    });
    const wide = tally({
      days: 14,
      acts: [
        { act: 'resumed', cause: 'emergency_stop', count: 9 },
        { act: 'settled', cause: 'task_failed', count: 12 },
        { act: 'resumed', cause: 'task_failed', count: 4 },
        { act: 'redirected', cause: 'task_failed', count: 1 },
        { act: 'settled', cause: 'circuit_breaker', count: 3 },
      ],
    });
    expect(actRows(current, wide)).toEqual([
      { key: 'task_failed', counts: { resumed: 4, settled: 5, redirected: 1 }, total: 10, previous: 7 },
      { key: 'emergency_stop', counts: { resumed: 7, settled: 0, redirected: 0 }, total: 7, previous: 2 },
      // Seen only in the period before: kept, so a cause that went away shows it.
      { key: 'circuit_breaker', counts: { resumed: 0, settled: 0, redirected: 0 }, total: 0, previous: 3 },
    ]);
  });

  it('keeps acts recorded before their cause as a row of its own, and counts an act it does not know in the total', () => {
    const rows = actRows(
      tally({
        acts: [
          { act: 'resumed', cause: null, count: 2 },
          { act: 'released', cause: null, count: 1 },
        ],
      }),
      null,
    );
    expect(rows).toEqual([{ key: null, counts: { resumed: 2, settled: 0, redirected: 0 }, total: 3, previous: null }]);
  });
});

describe('unfinishedRows', () => {
  it('leaves completed orders out and groups the rest by why they ended', () => {
    const current = tally({
      endings: [
        { state: 'completed', orders: 120 },
        { state: 'failed', end_reason: 'task_failed', orders: 11 },
        { state: 'partially_completed', end_reason: 'task_failed', orders: 3 },
        { state: 'cancelled', end_reason: 'operator_cancel', cancel_kind: 'in_flight', orders: 4 },
        { state: 'cancelled', end_reason: 'operator_cancel', cancel_kind: 'before_start', orders: 1 },
      ],
    });
    expect(unfinishedRows(current, null)).toEqual([
      {
        key: 'task_failed',
        counts: { failed: 11, partially_completed: 3, cancelled: 0, deadline_exceeded: 0 },
        total: 14,
        previous: null,
      },
      {
        key: 'operator_cancel',
        counts: { failed: 0, partially_completed: 0, cancelled: 5, deadline_exceeded: 0 },
        total: 5,
        previous: null,
      },
    ]);
    expect(endingTotals(current)).toEqual({ completed: 120, unfinished: 19 });
  });
});

describe('changeText', () => {
  it('signs the change in words a reader sees without colour', () => {
    expect(changeText(68, 41)).toBe('+27');
    expect(changeText(16, 18)).toBe('−2');
    expect(changeText(3, 3)).toBe('0');
    expect(changeText(3, null)).toBeNull();
  });
});
