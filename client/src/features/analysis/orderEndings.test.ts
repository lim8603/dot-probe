import { describe, expect, it } from 'vitest';

import {
  actRows,
  changeText,
  endingTotals,
  holdsWindow,
  type OrderEndingTally,
  payloadRows,
  unfinishedRows,
} from './orderEndings';

const tally = (partial: Partial<OrderEndingTally>): OrderEndingTally => ({ days: 7, held_since_ms: 0, acts: [], endings: [], ...partial });

describe('actRows', () => {
  it('groups acts by what held the order, most first, with the period before from the doubled window', () => {
    const current = tally({
      acts: [
        { act: 'resumed', cause: 'emergency_stop', count: 7 },
        { act: 'settled', cause: 'task_failed', count: 5 },
        { act: 'resumed', cause: 'task_failed', count: 4 },
        { act: 'redirected', cause: 'task_failed', count: 1 },
        { act: 'held', cause: 'operator_cancel', count: 2 },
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
        { act: 'held', cause: 'operator_cancel', count: 2 },
      ],
    });
    expect(actRows(current, wide)).toEqual([
      { key: 'task_failed', counts: { held: 0, resumed: 4, settled: 5, redirected: 1 }, other: 0, total: 10, previous: 7 },
      { key: 'emergency_stop', counts: { held: 0, resumed: 7, settled: 0, redirected: 0 }, other: 0, total: 7, previous: 2 },
      { key: 'held_by_person', counts: { held: 2, resumed: 0, settled: 0, redirected: 0 }, other: 0, total: 2, previous: 0 },
      // Seen only in the period before: kept, so a cause that went away shows it.
      { key: 'circuit_breaker', counts: { held: 0, resumed: 0, settled: 0, redirected: 0 }, other: 0, total: 0, previous: 3 },
    ]);
  });

  it('keeps acts recorded before their cause as a row of its own, and counts an act it does not know as other', () => {
    const rows = actRows(
      tally({
        acts: [
          { act: 'resumed', cause: null, count: 2 },
          { act: 'released', cause: null, count: 1 },
        ],
      }),
      null,
    );
    expect(rows).toEqual([{ key: null, counts: { held: 0, resumed: 2, settled: 0, redirected: 0 }, other: 1, total: 3, previous: null }]);
  });
});

describe('payloadRows', () => {
  it('groups the orders that did not finish by where their payload was left, a place not recorded as its own row', () => {
    const current = tally({
      endings: [
        { state: 'completed', payload: 'destination', orders: 120 },
        { state: 'failed', end_reason: 'task_failed', payload: 'on_robot', orders: 6 },
        { state: 'cancelled', end_reason: 'upstream_cancel', payload: 'on_robot', orders: 2 },
        { state: 'failed', end_reason: 'settled_by_person', payload: 'unknown', orders: 3 },
        { state: 'deadline_exceeded', end_reason: 'deadline_exceeded', orders: 1 },
      ],
    });
    const wide = tally({
      days: 14,
      endings: [
        { state: 'failed', end_reason: 'task_failed', payload: 'on_robot', orders: 10 },
        { state: 'cancelled', end_reason: 'upstream_cancel', payload: 'on_robot', orders: 2 },
        { state: 'failed', end_reason: 'settled_by_person', payload: 'unknown', orders: 3 },
        { state: 'deadline_exceeded', end_reason: 'deadline_exceeded', orders: 1 },
      ],
    });
    expect(payloadRows(current, wide)).toEqual([
      { key: 'on_robot', counts: { failed: 6, partially_completed: 0, cancelled: 2, deadline_exceeded: 0 }, other: 0, total: 8, previous: 4 },
      { key: 'unknown', counts: { failed: 3, partially_completed: 0, cancelled: 0, deadline_exceeded: 0 }, other: 0, total: 3, previous: 0 },
      { key: null, counts: { failed: 0, partially_completed: 0, cancelled: 0, deadline_exceeded: 1 }, other: 0, total: 1, previous: 0 },
    ]);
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
        other: 0,
        total: 14,
        previous: null,
      },
      {
        key: 'operator_cancel',
        counts: { failed: 0, partially_completed: 0, cancelled: 5, deadline_exceeded: 0 },
        other: 0,
        total: 5,
        previous: null,
      },
    ]);
    expect(endingTotals(current)).toEqual({ completed: 120, unfinished: 19, rejected: 0 });
  });

  it('tells orders a person had held from cancelled ones, in a record without a word for the first too', () => {
    const current = tally({
      endings: [
        { state: 'failed', end_reason: 'held_by_person', orders: 3 },
        { state: 'failed', end_reason: 'operator_cancel', orders: 1 },
        { state: 'cancelled', end_reason: 'operator_cancel', orders: 2 },
      ],
    });
    expect(unfinishedRows(current, null).map((r) => [r.key, r.total])).toEqual([
      ['held_by_person', 4],
      ['operator_cancel', 2],
    ]);
  });

  it('counts an order refused at intake apart from the unfinished ones, in the period before too', () => {
    const current = tally({
      endings: [
        { state: 'completed', orders: 42 },
        { state: 'failed', orders: 2 },
        { state: 'rejected', orders: 1 },
      ],
    });
    const wide = tally({
      days: 14,
      endings: [
        { state: 'failed', orders: 3 },
        { state: 'rejected', orders: 9 },
      ],
    });
    const row = {
      key: null,
      counts: { failed: 2, partially_completed: 0, cancelled: 0, deadline_exceeded: 0 },
      other: 0,
      total: 2,
      previous: 1,
    };
    expect(unfinishedRows(current, wide)).toEqual([row]);
    expect(payloadRows(current, wide)).toEqual([row]);
    expect(endingTotals(current)).toEqual({ completed: 42, unfinished: 2, rejected: 1 });
  });

  it('counts a state it does not know as other, so the columns add up to the total', () => {
    const current = tally({
      endings: [
        { state: 'failed', end_reason: 'task_failed', orders: 2 },
        { state: 'superseded', end_reason: 'task_failed', orders: 3 },
      ],
    });
    expect(unfinishedRows(current, null)).toMatchObject([{ counts: { failed: 2 }, other: 3, total: 5 }]);
  });
});

describe('holdsWindow', () => {
  const DAY = 86_400_000;
  const NOW = Date.UTC(2026, 10, 23, 12, 0);

  it('holds a window the record reaches back over', () => {
    expect(holdsWindow(tally({ held_since_ms: 0 }), 14, NOW)).toBe(true);
    expect(holdsWindow(tally({ held_since_ms: NOW - 20 * DAY }), 14, NOW)).toBe(true);
  });

  it('does not hold a window the record begins inside of', () => {
    // A seven-day retention against the fourteen days that hold the week before.
    expect(holdsWindow(tally({ held_since_ms: NOW - 7 * DAY }), 14, NOW)).toBe(false);
    // No order at all: the fleet holds from now.
    expect(holdsWindow(tally({ held_since_ms: NOW }), 1, NOW)).toBe(false);
  });

  it('lets the two clocks disagree by under an hour', () => {
    const edge = NOW - 14 * DAY;
    expect(holdsWindow(tally({ held_since_ms: edge + 30 * 60_000 }), 14, NOW)).toBe(true);
    expect(holdsWindow(tally({ held_since_ms: edge + 2 * 3_600_000 }), 14, NOW)).toBe(false);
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
