import { describe, expect, it } from 'vitest';
import {
  countdown,
  diversionCounts,
  editableRowAt,
  inFlight,
  inflowByDestination,
  isWithdrawable,
  nextDueWallMs,
  matchesQuery,
  ordersPerHour,
  periodText,
  rejectionCounts,
  resultGroup,
  resultKey,
  resultTone,
  runItems,
  storedItems,
  tallyCells,
  tallyCounts,
  logMatches,
  onRejections,
  REJECTION_REASONS,
  RESULT_GROUPS,
  type OrderOutcome,
  type OrderProgress,
  type Publication,
  type RejectionReason,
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

function publication(outcome: OrderOutcome, over: Partial<Publication> = {}): Publication {
  return {
    external_id: 'OSIM-000001',
    schedule: '북측 창고',
    origin: 'N-WH-N',
    destination: 'N-SHIP',
    payload_type: 'tote',
    sim_time_ms: 0,
    wall_time_ms: 0,
    outcome,
    ...over,
  };
}

const rejectedFor = (reason: RejectionReason): OrderOutcome => ({
  kind: 'accepted',
  order_id: 'o',
  state: 'rejected',
  reason,
});

describe('rejection reasons in the log', () => {
  /** Zero reasons get no chip: six empty chips would bury the one real rejection. */
  it('only reasons that occurred, largest first', () => {
    const log = [
      rejectedFor('no_route'),
      rejectedFor('destination_unavailable'),
      rejectedFor('no_route'),
      { kind: 'accepted', order_id: 'o', state: 'completed' } as OrderOutcome,
      { kind: 'refused', message: 'bad request' } as OrderOutcome,
    ].map((outcome) => publication(outcome));
    expect(rejectionCounts(log)).toEqual([
      ['no_route', 2],
      ['destination_unavailable', 1],
    ]);
  });

  it('no rejections means no chips', () => {
    expect(rejectionCounts([])).toEqual([]);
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
    expect(Math.round(ordersPerHour(runItems(schedules, null)))).toBe(44);
  });

  /** Shared destinations are normal: load on a merge point is spread over the rows. */
  it('sums inflow per destination', () => {
    const schedules = [
      schedule({ destination: 'N-SHIP', period_secs: 150 }),
      schedule({ destination: 'N-SHIP', period_secs: 180 }),
      schedule({ destination: 'N-WH-N', period_secs: 300 }),
    ];
    const inflow = inflowByDestination(runItems(schedules, null));
    expect(inflow.map(([d]) => d)).toEqual(['N-SHIP', 'N-WH-N']);
    expect(Math.round(inflow[0][1])).toBe(44);
  });

  it('schedules that will not publish are left out of inflow', () => {
    expect(inflowByDestination(runItems([schedule({ next_due_in_ms: null })], null))).toEqual([]);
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

describe('result filter', () => {
  const accepted = (state: OrderProgress): OrderOutcome => ({ kind: 'accepted', order_id: 'o', state });

  it('received and processing read as one in-flight group, a partial completion as completed', () => {
    expect(resultGroup(accepted('received'))).toBe('in_flight');
    expect(resultGroup(accepted('processing'))).toBe('in_flight');
    expect(resultGroup(accepted('partially_completed'))).toBe('completed');
  });

  /** Both read "rejected" in the log, so one chip finds both. */
  it('a refusal at send time sits with the fleet rejections', () => {
    expect(resultGroup({ kind: 'refused', message: 'x' })).toBe('rejected');
    expect(resultGroup(accepted('rejected'))).toBe('rejected');
  });

  it('every outcome lands in a listed group', () => {
    const states: OrderProgress[] = [
      'received',
      'processing',
      'exception',
      'completed',
      'partially_completed',
      'failed',
      'rejected',
      'cancelled',
      'deadline_exceeded',
      'orphaned',
    ];
    for (const state of states) expect(RESULT_GROUPS).toContain(resultGroup(accepted(state)));
    expect(RESULT_GROUPS).toContain(resultGroup({ kind: 'unreachable', message: 'x' }));
  });

  /** A cell's count and the log it opens mean the same thing, by the server's `Tally` rules. */
  it('a tally cell takes the publications its count counts', () => {
    const outcomes: OrderOutcome[] = [
      accepted('completed'),
      accepted('partially_completed'),
      { kind: 'refused', message: 'x' },
      accepted('processing'),
      accepted('rejected'),
    ];
    const take = (cell: Parameters<typeof tallyCounts>[0]) =>
      outcomes.map((o, i) => (tallyCounts(cell, o) ? i : -1)).filter((i) => i >= 0);
    expect(take('published')).toEqual([0, 1, 2, 3, 4]);
    // Accepted keeps an order after it ends; a refusal at send time was never accepted.
    expect(take('accepted')).toEqual([0, 1, 3, 4]);
    // A partial completion has its own counter.
    expect(take('completed')).toEqual([0]);
    // The fleet's rejection only, not the refusal.
    expect(take('rejected')).toEqual([4]);
    expect(logMatches({ by: 'tally', cell: 'completed' }, accepted('partially_completed'))).toBe(false);
    expect(logMatches({ by: 'result', group: 'completed' }, accepted('partially_completed'))).toBe(true);
  });

  it('the reason chips open on rejections from either the strip or the chips', () => {
    expect(onRejections({ by: 'tally', cell: 'rejected' })).toBe(true);
    expect(onRejections({ by: 'result', group: 'rejected' })).toBe(true);
    expect(onRejections({ by: 'tally', cell: 'accepted' })).toBe(false);
    expect(onRejections(null)).toBe(false);
  });
});

describe('reservation list items', () => {
  it('a run row is active while it will publish again and edits the stored row of the same name', () => {
    const stored = [
      { id: 'n', name: '북측 창고' },
      { id: 'r', name: '회수 라인' },
    ];
    const items = runItems(
      [schedule(), schedule({ name: '회수 라인', paused: true, next_due_in_ms: null, published: 4 })],
      stored,
    );
    expect(items.map((i) => [i.key, i.active, i.row?.name ?? null, i.published])).toEqual([
      ['n', true, '북측 창고', 0],
      ['r', false, '회수 라인', 4],
    ]);
  });

  /** Names are not unique: two lines of one name keep their own keys and stored rows. */
  it('two run rows of one name are told apart by their stored rows', () => {
    const stored = [
      { id: 'a', name: '같은 이름' },
      { id: 'b', name: '같은 이름' },
    ];
    const items = runItems([schedule({ name: '같은 이름' }), schedule({ name: '같은 이름' })], stored);
    expect(items.map((i) => [i.key, i.row?.id])).toEqual([
      ['a', 'a'],
      ['b', 'b'],
    ]);
  });

  /** A run row that drifted from the store keeps no actions until the next poll. */
  it('a run row with no matching stored row edits nothing and is keyed by its place', () => {
    expect(runItems([schedule()], [{ id: 'x', name: '다른 예약' }])[0]).toMatchObject({ key: '#0', row: null });
    expect(runItems([schedule()], null)[0].row).toBeNull();
  });

  it('a stored row before the start has no run facts and is active unless paused', () => {
    const items = storedItems([
      { ...schedule({ name: 'A' }), id: 'a', limit: undefined },
      { ...schedule({ name: 'B', paused: true }), id: 'b' },
    ]);
    expect(items.map((i) => [i.name, i.active, i.published, i.nextDueMs, i.limit])).toEqual([
      ['A', true, null, null, null],
      ['B', false, null, null, null],
    ]);
  });

  it('search looks at the name and both ends, ignoring case', () => {
    const item = { name: 'North Warehouse', origin: 'N-WH-N', destination: 'N-SHIP' };
    expect(matchesQuery(item, '')).toBe(true);
    expect(matchesQuery(item, 'north')).toBe(true);
    expect(matchesQuery(item, 'ship')).toBe(true);
    expect(matchesQuery(item, 'dock')).toBe(false);
  });

  it('the period carries its jitter only when there is one', () => {
    expect(periodText(150, 0)).toBe('150s');
    expect(periodText(150, 10)).toBe('150s ±10');
  });
});

describe('diversionCounts', () => {
  const none = { payload_aboard: 0, payload_may_be_aboard: 0 };
  const refusals = {
    unknown_order: 0,
    ended: 1,
    not_taken_in: 0,
    unavailable: 0,
    no_route: 2,
    handover_started: 0,
    not_confirmed_aboard: 0,
    not_one_drop: 0,
  };

  it('says only what happened, each count with its reasons, largest first', () => {
    const counts = diversionCounts({
      ...tally(),
      cancel_refused: 5,
      cancel_refused_by: { payload_aboard: 1, payload_may_be_aboard: 4 },
      destination_changed: 2,
      destination_refused: 4,
      destination_refused_by: refusals,
      destination_unanswered: 0,
    });
    expect(counts).toEqual([
      { key: 'cancel_refused', value: 5, reasons: [['payload_may_be_aboard', 4], ['payload_aboard', 1]], other: 0 },
      { key: 'destination_changed', value: 2, reasons: [], other: 0 },
      // One was refused for a reason the simulator does not know.
      { key: 'destination_refused', value: 4, reasons: [['no_route', 2], ['ended', 1]], other: 1 },
    ]);
  });

  it('says nothing of a clean run, nor of a simulator that does not count them', () => {
    expect(diversionCounts({ ...tally(), cancel_refused: 0, cancel_refused_by: none })).toEqual([]);
    expect(diversionCounts(tally())).toEqual([]);
  });
});
