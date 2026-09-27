import { describe, expect, it } from 'vitest';
import {
  countdown,
  editableRowAt,
  inFlight,
  inflowByDestination,
  isWithdrawable,
  nextDueWallMs,
  ordersPerHour,
  rejectionBars,
  resultKey,
  resultTone,
  tallyCells,
  REJECTION_REASONS,
  type OrderOutcome,
  type OrderProgress,
  type ScheduleView,
  type Tally,
} from './orderSimTypes';

function schedule(over: Partial<ScheduleView> = {}): ScheduleView {
  return {
    name: '북측 창고',
    origin: 'N-WH-N',
    destination: 'N-SHIP',
    payload_type: 'tote',
    period_secs: 150,
    jitter_secs: 0,
    priority: 0,
    limit: null,
    paused: false,
    published: 0,
    next_due_in_ms: 90_000,
    ...over,
  };
}

function tally(over: Partial<Tally> = {}): Tally {
  return {
    published: 0,
    accepted: 0,
    refused: 0,
    unreachable: 0,
    completed: 0,
    partially_completed: 0,
    failed: 0,
    deadline_exceeded: 0,
    rejected: 0,
    cancelled: 0,
    orphaned: 0,
    by_reason: {
      fleet_not_ready: 0,
      external_id_conflict: 0,
      queue_overflow: 0,
      destination_unavailable: 0,
      no_route: 0,
      no_capable_robot: 0,
      position_unknown: 0,
    },
    ...over,
  };
}

describe('tally', () => {
  it('in flight = accepted minus terminal', () => {
    expect(inFlight(tally({ accepted: 12, completed: 3, failed: 1 }))).toBe(8);
  });

  /**
   * All seven cells are real counters and no `*` (contract pending) placeholder remains, so
   * a zero is a real zero.
   */
  it('all seven cells carry real data with no contract-pending marker', () => {
    const cells = tallyCells(
      tally({
        published: 12,
        accepted: 12,
        completed: 1,
        rejected: 2,
        cancelled: 1,
        deadline_exceeded: 3,
      }),
    );
    expect(cells).toHaveLength(7);
    expect(cells.every((c) => !('pending' in c))).toBe(true);
    expect(cells.find((c) => c.key === 'rejected')?.value).toBe(2);
    expect(cells.find((c) => c.key === 'cancelled')?.value).toBe(1);
    expect(cells.find((c) => c.key === 'deadline_exceeded')?.value).toBe(3);
    expect(cells.find((c) => c.key === 'published')?.value).toBe(12);
  });

  /** An orphan is not a standing cell: it is a line shown only when non-zero, like `unreachable`. */
  it('orphans have no tally cell; the view draws a conditional line', () => {
    const cells = tallyCells(tally({ orphaned: 4 }));
    expect(cells.find((c) => c.key === 'orphaned' as never)).toBeUndefined();
  });

  /** Rejection and cancel are terminal too; left in the in-flight count they would look endless. */
  it('rejected and cancelled leave the in-flight count', () => {
    expect(
      inFlight(tally({ accepted: 12, completed: 3, rejected: 2, cancelled: 1 })),
    ).toBe(6);
  });

  /**
   * A missed deadline and an orphan are terminal too. Unless they are subtracted as in the
   * server's `Tally::in_flight`, lost or expired orders stay in progress forever.
   */
  it('deadline exceeded and orphaned leave the in-flight count', () => {
    expect(
      inFlight(tally({ accepted: 10, completed: 2, deadline_exceeded: 3, orphaned: 4 })),
    ).toBe(1);
  });
});

describe('rejection distribution by reason', () => {
  /** Zero reasons are not drawn: six empty bars would bury the one real rejection. */
  it('only reasons that occurred, largest first', () => {
    const bars = rejectionBars(
      tally({
        rejected: 6,
        by_reason: {
          fleet_not_ready: 0,
          external_id_conflict: 1,
          queue_overflow: 0,
          destination_unavailable: 2,
          no_route: 3,
          no_capable_robot: 0,
          position_unknown: 0,
        },
      }),
    );
    expect(bars).toEqual([
      ['no_route', 3],
      ['destination_unavailable', 2],
      ['external_id_conflict', 1],
    ]);
  });

  it('no rejections means no bars', () => {
    expect(rejectionBars(tally())).toEqual([]);
  });

  /**
   * The reason vocabulary is a contract matching the server's `RejectionTally` fields; this
   * checks there are seven distinct reasons.
   */
  it('lists all seven reasons', () => {
    expect(REJECTION_REASONS).toHaveLength(7);
    expect(new Set(REJECTION_REASONS).size).toBe(7);
  });
});

describe('outcome tone', () => {
  const accepted = (state: OrderProgress): OrderOutcome => ({
    kind: 'accepted',
    order_id: 'o1',
    state,
  });

  /** A cancel is not a fault but something we asked for; red would read as something to investigate. */
  it('rejected is error, cancelled is warning', () => {
    expect(resultTone(accepted('rejected'))).toBe('error');
    expect(resultTone(accepted('cancelled'))).toBe('warning');
    expect(resultKey(accepted('rejected'))).toBe('rejected');
  });

  /**
   * A missed deadline means an over-exposed payload, so it is in the failure family (error,
   * Danger in ADR-050). An orphan was lost to a restart, not a fault, so it is warning like a
   * cancel.
   */
  it('deadline exceeded is error, orphaned is warning', () => {
    expect(resultTone(accepted('deadline_exceeded'))).toBe('error');
    expect(resultTone(accepted('orphaned'))).toBe('warning');
    expect(resultKey(accepted('deadline_exceeded'))).toBe('deadline_exceeded');
    expect(resultKey(accepted('orphaned'))).toBe('orphaned');
  });
});

describe('schedule totals', () => {
  it('expected orders per hour count active schedules only', () => {
    const schedules = [
      schedule({ period_secs: 150 }), // 24/h
      schedule({ period_secs: 180 }), // 20/h
      schedule({ period_secs: 300, next_due_in_ms: null }), // paused or exhausted
    ];
    expect(Math.round(ordersPerHour(schedules))).toBe(44);
  });

  /** Shared destinations are normal: load on a merge point is spread over the rows. */
  it('sums inflow per destination', () => {
    const schedules = [
      schedule({ destination: 'N-SHIP', period_secs: 150 }),
      schedule({ destination: 'N-SHIP', period_secs: 180 }),
      schedule({ destination: 'N-WH-N', period_secs: 300 }),
    ];
    const inflow = inflowByDestination(schedules);
    expect(inflow.map(([d]) => d)).toEqual(['N-SHIP', 'N-WH-N']);
    expect(Math.round(inflow[0][1])).toBe(44);
  });

  it('schedules that will not publish are left out of inflow', () => {
    expect(inflowByDestination([schedule({ next_due_in_ms: null })])).toEqual([]);
  });
});

describe('countdown', () => {
  /**
   * The server gives sim ms. Dividing by the rate is the screen's job, so at 10x the countdown
   * really runs ten times faster and the rate is visible, not implied.
   */
  it('next publish is wall-clock time divided by the rate', () => {
    const schedules = [schedule({ next_due_in_ms: 90_000 }), schedule({ next_due_in_ms: 30_000 })];
    expect(nextDueWallMs(schedules, 10)).toBe(3_000);
    expect(nextDueWallMs(schedules, 1)).toBe(30_000);
  });

  it('no countdown when nothing will publish', () => {
    expect(nextDueWallMs([schedule({ next_due_in_ms: null })], 1)).toBeNull();
    expect(nextDueWallMs([], 1)).toBeNull();
  });

  it('mm:ss, or h:mm:ss past an hour', () => {
    expect(countdown(0)).toBe('00:00');
    expect(countdown(65_000)).toBe('01:05');
    expect(countdown(3_725_000)).toBe('1:02:05');
  });
});

describe('result key', () => {
  /** Unreachable is not a rejection: nobody judged it. */
  it('tells unreachable from rejected', () => {
    expect(resultKey({ kind: 'unreachable', message: 'connection refused' })).toBe('unreachable');
    expect(resultTone({ kind: 'unreachable', message: '' })).toBe('warning');
    expect(resultKey({ kind: 'refused', message: 'no route' })).toBe('refused');
    expect(resultTone({ kind: 'refused', message: '' })).toBe('error');
  });

  it('an accepted order reports its last state', () => {
    const accepted = { kind: 'accepted', order_id: 'o1', state: 'completed' } as const;
    expect(resultKey(accepted)).toBe('completed');
    expect(resultTone(accepted)).toBe('success');
    expect(resultTone({ kind: 'accepted', order_id: 'o1', state: 'processing' })).toBe('info');
    expect(resultTone({ kind: 'accepted', order_id: 'o1', state: 'partially_completed' })).toBe(
      'warning',
    );
  });
});

describe('targeted cancel availability', () => {
  /** Positive control: the true case must exist for the negative cases below to mean anything. */
  it('applies only to accepted, unfinished orders', () => {
    for (const state of ['received', 'processing'] as const) {
      expect(isWithdrawable({ kind: 'accepted', order_id: 'o1', state })).toBe(true);
    }
  });

  it('does not apply to finished orders', () => {
    const terminal: OrderProgress[] = [
      'completed',
      'partially_completed',
      'failed',
      'deadline_exceeded',
      'rejected',
      'cancelled',
      'orphaned',
    ];
    for (const state of terminal) {
      expect(isWithdrawable({ kind: 'accepted', order_id: 'o1', state })).toBe(false);
    }
  });

  /** An unaccepted publication has no order on the fleet to withdraw. */
  it('does not apply to refused or unreachable publications', () => {
    expect(isWithdrawable({ kind: 'refused', message: 'no route' })).toBe(false);
    expect(isWithdrawable({ kind: 'unreachable', message: 'connection refused' })).toBe(false);
  });
});

describe('editable row matching', () => {
  const db = (name: string) => ({ name, id: `id-${name}` });

  /** Snapshot order equals DB order by contract (ADR-043), so in the normal case the index joins them. */
  it('joins by index when the order matches', () => {
    const rows = [db('1번 포트'), db('2번 포트')];
    expect(editableRowAt(schedule({ name: '2번 포트' }), rows, 1)).toBe(rows[1]);
  });

  /**
   * When the two lists drift between a push and a poll the action must be withheld;
   * otherwise clicking row A on screen would change row B in the DB.
   */
  it('does not attach at an index whose name differs', () => {
    const rows = [db('1번 포트'), db('2번 포트')];
    expect(editableRowAt(schedule({ name: '3번 포트' }), rows, 1)).toBeNull();
  });

  it('does not attach to a row missing from the DB (just deleted)', () => {
    expect(editableRowAt(schedule({ name: '1번 포트' }), [], 0)).toBeNull();
  });
});
