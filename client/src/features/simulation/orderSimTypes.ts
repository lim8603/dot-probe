/**
 * Order simulation contract (`GET /state`, `servers/order-sim/src/http.rs`).
 *
 * The browser reads the order-sim process directly, the same way the fleet view reads the
 * fleet server's `/ws` and `/rewind`. Relaying the upstream system through Solution would
 * create a path a real MES does not have.
 */

/** Publish outcome; the same tags as the server's `Outcome`. */
export type OrderOutcome =
  /** Nobody judged it (the send failed). This is not a rejection. */
  | { kind: 'unreachable'; message: string }
  /** The fleet said no at send time: the request itself was invalid. */
  | { kind: 'refused'; message: string }
  | {
      kind: 'accepted';
      order_id: string;
      state: OrderProgress;
      /** Reason when `state === 'rejected'` (ADR-034). */
      reason?: RejectionReason;
      /**
       * When `state === 'cancelled'`, whether a robot had already picked the load up.
       *
       * In a transport the payload's location decides the next step: `in_flight` means the load
       * is on some robot, `before_start` means it is still at the origin.
       */
      cancel_kind?: CancelKind;
      /**
       * Missions this order was split into; absent until the fleet converts it.
       *
       * Ids rather than a count, because on `partially_completed` the upstream asks which leg
       * is left, not how many there were.
       */
      mission_ids?: string[];
      /** Why the fleet last refused to withdraw it. The order goes on, so this is no failure. */
      cancel_refusal?: CancelRefusalReason;
      /** Where its payload goes instead of its destination, once the fleet took a change of it. */
      diverted_to?: string;
    };

/** Why the fleet refused to withdraw an order: a robot has, or may have, its payload. See ADR-035. */
export type CancelRefusalReason = 'payload_aboard' | 'payload_may_be_aboard';

/** Why the fleet refused to take a payload elsewhere. */
export type DestinationRefusalReason =
  | 'unknown_order'
  | 'ended'
  | 'not_taken_in'
  | 'unavailable'
  | 'no_route'
  | 'handover_started'
  | 'not_confirmed_aboard'
  | 'not_one_drop';

/** When each reservation publishes first after a start or a reset. */
export type FirstFiring = 'one_period_out' | 'spread';
export const FIRST_FIRINGS: readonly FirstFiring[] = ['one_period_out', 'spread'];

/** When the cancel landed; the fleet judges it, since we only know our own send time. */
export type CancelKind = 'before_start' | 'in_flight';

/** Last state of an accepted order. */
export type OrderProgress =
  | 'received'
  | 'processing'
  /**
   * Stopped while its robot may carry the payload, until the work resumes or a person settles
   * it. Not final. The fleet reports it only where the site's policy asks (TASK-169).
   */
  | 'exception'
  | 'completed'
  | 'partially_completed'
  | 'failed'
  | 'rejected'
  | 'cancelled'
  /**
   * The payload exceeded its maximum exposure time. Distinct from `failed`: the mission did
   * not fail, the exposure deadline ran out, which means something different operationally
   * and raises a different alarm level (Danger, ADR-050).
   */
  | 'deadline_exceeded'
  /**
   * The fleet forgot this order across a restart. The fleet does not report this state (it
   * cannot report an order it no longer holds); order-sim infers it on reconnect from a
   * change in the fleet's identity. It keeps lost orders from staying in progress forever
   * and lets the tally say plainly that the restart lost them.
   */
  | 'orphaned';

/**
 * The seven reasons a fleet rejects an order (ADR-034).
 *
 * The fleet is the judge: the upstream system does not choose its own rejection rate. What
 * produces rejections is manipulating the world and robots; this is only the vocabulary
 * that counts them.
 */
export type RejectionReason =
  | 'fleet_not_ready'
  | 'external_id_conflict'
  | 'queue_overflow'
  | 'destination_unavailable'
  | 'no_route'
  | 'no_capable_robot'
  | 'position_unknown';

/** Order of the distribution bars; the same set as the server's `RejectionTally` fields. */
export const REJECTION_REASONS: readonly RejectionReason[] = [
  'destination_unavailable',
  'no_route',
  'no_capable_robot',
  'position_unknown',
  'queue_overflow',
  'fleet_not_ready',
  'external_id_conflict',
] as const;

export interface ScheduleView {
  name: string;
  origin: string;
  destination: string;
  payload_type: string;
  period_secs: number;
  jitter_secs: number;
  priority: number;
  limit: number | null;
  paused: boolean;
  published: number;
  /** Sim ms. `null` means it will not publish again (paused or exhausted). */
  next_due_in_ms: number | null;
}

export interface Publication {
  external_id: string;
  schedule: string;
  origin: string;
  destination: string;
  payload_type: string;
  sim_time_ms: number;
  wall_time_ms: number;
  outcome: OrderOutcome;
}

export interface Tally {
  published: number;
  accepted: number;
  refused: number;
  unreachable: number;
  completed: number;
  partially_completed: number;
  failed: number;
  /** Orders ended because the payload exceeded its exposure deadline; counted apart from `failed`. */
  deadline_exceeded: number;
  rejected: number;
  cancelled: number;
  /**
   * Orders the fleet forgot across a restart, cleared on reconnect. Zero in a clean run; it
   * jumps by the whole in-flight count when the fleet restarts, the visible symptom of
   * the restart.
   */
  orphaned: number;
  by_reason: RejectionTally;
  /**
   * What came of the withdrawals the fleet refused, and of asking it to take their payloads elsewhere.
   * A count split by reason is less than its total by the reasons the simulator does not know. A
   * simulator older than this console sends none of these.
   */
  cancel_refused?: number;
  cancel_refused_by?: Record<CancelRefusalReason, number>;
  destination_changed?: number;
  destination_refused?: number;
  destination_refused_by?: Record<DestinationRefusalReason, number>;
  /** Asked for as long as it asks, with no answer: the fleet may have carried it out. */
  destination_unanswered?: number;
}

/** Cumulative rejections per reason; keys are `RejectionReason`. */
export type RejectionTally = Record<RejectionReason, number>;

export interface SimSnapshot {
  /**
   * Whether the publish loop is running now.
   *
   * This is a different fact from being connected: when the numbers stop growing, a dead
   * simulator and a stopped one call for different next steps, so the screen must tell
   * them apart.
   */
  running: boolean;
  rate: number;
  /** Fraction of orders this run cancels on purpose (0 = none). */
  cancel_rate: number;
  /** How the run publishes first: as its scenario says, or else as the simulator is set. */
  first_firing?: FirstFiring;
  elapsed_ms: number;
  wall_time_ms: number;
  schedules: ScheduleView[];
  recent: Publication[];
  tally: Tally;
  /** Solution bound to this simulator; set by the first `SyncSimulation`. */
  solution_id?: string;
  /** Hash of the running scenario (ADR-043: reproduction = seed + hash). */
  snapshot_hash?: string;
  /** Source of the running configuration: file fallback, sync, or none. */
  config_source: 'file' | 'sync' | 'none';
}

/**
 * Whether the i-th run row of `/state` can be matched to an editable row from the Solution DB.
 *
 * The contract is that snapshot order equals DB `(position, created_at, id)` order
 * (ADR-043: the order is the RNG consumption order), so rows are joined by index. Between a
 * push and the next poll the two lists can differ, so editing is allowed only when the names
 * match too; otherwise clicking row A on screen would change row B in the DB.
 */
export function editableRowAt<T extends { name: string }>(
  stateRow: ScheduleView,
  dbRows: readonly T[],
  index: number,
): T | null {
  const candidate = dbRows[index];
  return candidate && candidate.name === stateRow.name ? candidate : null;
}

/** Orders accepted but not finished; the same formula as the server's `Tally::in_flight`. */
export function inFlight(tally: Tally): number {
  return Math.max(
    0,
    tally.accepted -
      tally.completed -
      tally.partially_completed -
      tally.failed -
      tally.deadline_exceeded -
      tally.rejected -
      tally.cancelled -
      tally.orphaned,
  );
}

/**
 * Expected publishes per hour, counting active schedules only.
 *
 * Paused or exhausted rows left in the sum would make "this is what goes out on start" a
 * lie. When this number exceeds throughput the queue diverges; the total row shows that
 * before the run starts.
 */
export function ordersPerHour(items: readonly HourlyItem[]): number {
  return items.filter((s) => s.active && s.period_secs > 0).reduce((sum, s) => sum + 3600 / s.period_secs, 0);
}

/** What the hourly sums read from a reservation list item. */
type HourlyItem = { active: boolean; period_secs: number; destination: string };

/**
 * Inflow per destination (per hour): load on a merge point is invisible when spread over
 * schedule rows.
 */
export function inflowByDestination(items: readonly HourlyItem[]): [string, number][] {
  const map = new Map<string, number>();
  for (const s of items) {
    if (!s.active || s.period_secs <= 0) continue;
    map.set(s.destination, (map.get(s.destination) ?? 0) + 3600 / s.period_secs);
  }
  return [...map.entries()].sort((a, b) => b[1] - a[1]);
}

/**
 * Wall-clock ms until the earliest schedule publishes.
 *
 * The server gives sim ms. Dividing by the rate is the screen's job, which makes the rate
 * visible rather than implied: at 10x the countdown runs ten times faster.
 */
export function nextDueWallMs(schedules: ScheduleView[], rate: number): number | null {
  const due = schedules
    .map((s) => s.next_due_in_ms)
    .filter((ms): ms is number => ms !== null);
  if (due.length === 0 || rate <= 0) return null;
  return Math.min(...due) / rate;
}

/** `mm:ss`, or `h:mm:ss` past an hour. */
export function countdown(ms: number): string {
  const total = Math.max(0, Math.round(ms / 1000));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const mm = String(m).padStart(2, '0');
  const ss = String(s).padStart(2, '0');
  return h > 0 ? `${h}:${mm}:${ss}` : `${mm}:${ss}`;
}

/** Publish outcome as a screen vocabulary key: i18n `simulation:result.<key>`. */
export type ResultKey = OrderProgress | 'refused' | 'unreachable';

export function resultKey(outcome: OrderOutcome): ResultKey {
  return outcome.kind === 'accepted' ? outcome.state : outcome.kind;
}

/**
 * Whether this publication can be cancelled: only accepted and not yet finished.
 *
 * The fleet still judges (ADR-034): we do not know what happened between our send time and
 * the fleet's tick. This does not judge; it only avoids leaving a clickable button on a
 * finished row, which the fleet would accept with nothing left to act on.
 */
export function isWithdrawable(outcome: OrderOutcome): boolean {
  return (
    outcome.kind === 'accepted' &&
    (outcome.state === 'received' || outcome.state === 'processing' || outcome.state === 'exception')
  );
}

/** Colour family of an outcome. Colour never speaks alone; text and an icon always accompany it. */
export function resultTone(
  outcome: OrderOutcome,
): 'success' | 'error' | 'warning' | 'info' {
  if (outcome.kind === 'refused') return 'error';
  if (outcome.kind === 'unreachable') return 'warning';
  switch (outcome.state) {
    case 'completed':
      return 'success';
    // A missed deadline may have left the payload past its exposure window, which is more urgent
    // than a plain failure (Danger, ADR-050), so it shares the error colour with failed and
    // rejected.
    case 'failed':
    case 'rejected':
    case 'deadline_exceeded':
      return 'error';
    // A cancel is something we asked for and an orphan is lost to a restart; neither is a robot
    // or mission fault, and red would read as something to investigate.
    case 'exception':
    case 'partially_completed':
    case 'cancelled':
    case 'orphaned':
      return 'warning';
    default:
      return 'info';
  }
}

/**
 * The publication log's result filter. Received and processing read as one "in flight" and a
 * partial completion as completed, so the chips stay few; a refusal at send time sits with the
 * fleet's rejections, as both read "rejected" in the log.
 */
export type ResultGroup =
  | 'in_flight'
  | 'completed'
  | 'rejected'
  | 'cancelled'
  | 'failed'
  | 'deadline_exceeded'
  | 'exception'
  | 'unreachable'
  | 'orphaned';

/** The order the result chips stand in. */
export const RESULT_GROUPS: readonly ResultGroup[] = [
  'in_flight',
  'completed',
  'rejected',
  'cancelled',
  'failed',
  'deadline_exceeded',
  'exception',
  'unreachable',
  'orphaned',
] as const;

export function resultGroup(outcome: OrderOutcome): ResultGroup {
  if (outcome.kind === 'refused') return 'rejected';
  if (outcome.kind === 'unreachable') return 'unreachable';
  switch (outcome.state) {
    case 'received':
    case 'processing':
      return 'in_flight';
    case 'partially_completed':
      return 'completed';
    default:
      return outcome.state;
  }
}

/**
 * Whether a publication is one a tally cell counts, by the server's own rule (`Tally`): accepted
 * keeps counting an order after it ends, completed leaves out a partial completion, and rejected is
 * the fleet's rejection, not a refusal at send time. Pressing a cell shows the recent part of its
 * count, so the cell and the log never mean two things.
 */
export function tallyCounts(cell: TallyCellKey, outcome: OrderOutcome): boolean {
  if (cell === 'published') return true;
  if (outcome.kind !== 'accepted') return false;
  return cell === 'accepted' || outcome.state === cell;
}

/** What the log is narrowed by: a tally cell's count or a result chip. */
export type LogFilter = { by: 'tally'; cell: TallyCellKey } | { by: 'result'; group: ResultGroup };

export function logMatches(filter: LogFilter, outcome: OrderOutcome): boolean {
  return filter.by === 'tally' ? tallyCounts(filter.cell, outcome) : resultGroup(outcome) === filter.group;
}

/** Whether the filter is on rejections, which opens the reason chips. */
export function onRejections(filter: LogFilter | null): boolean {
  return filter !== null && (filter.by === 'tally' ? filter.cell === 'rejected' : filter.group === 'rejected');
}

/** Rejection reasons among the given publications, those that occurred only, largest first. */
export function rejectionCounts(publications: readonly Publication[]): [RejectionReason, number][] {
  const counts = new Map<RejectionReason, number>();
  for (const p of publications) {
    if (p.outcome.kind === 'accepted' && p.outcome.state === 'rejected' && p.outcome.reason) {
      counts.set(p.outcome.reason, (counts.get(p.outcome.reason) ?? 0) + 1);
    }
  }
  return REJECTION_REASONS.filter((reason) => counts.has(reason))
    .map((reason) => [reason, counts.get(reason) ?? 0] as [RejectionReason, number])
    .sort((a, b) => b[1] - a[1]);
}

/**
 * One line of the reservation list, from the simulator's run row when it runs or from the
 * stored row alone before the start.
 *
 * `row` is the stored row the line edits; a run row that drifted from the store between a push
 * and a poll has none, and its actions are left out until the next poll (see `editableRowAt`).
 */
export interface ReservationItem<T> {
  /**
   * What tells lines apart: the stored row's id, or the run row's place while it has no stored row.
   * Names are not unique, so a pick by name would open another reservation of the same name.
   */
  key: string;
  name: string;
  origin: string;
  destination: string;
  payload_type: string;
  period_secs: number;
  jitter_secs: number;
  priority: number;
  limit: number | null;
  paused: boolean;
  /** Publications so far; `null` before the start. */
  published: number | null;
  /** Sim ms until the next publication; `null` when it will not publish again or before the start. */
  nextDueMs: number | null;
  /** Whether it publishes: not paused, and while running not exhausted. */
  active: boolean;
  row: T | null;
}

export function runItems<T extends { id: string; name: string }>(
  schedules: readonly ScheduleView[],
  rows: readonly T[] | null,
): ReservationItem<T>[] {
  return schedules.map((s, i) => {
    const row = rows ? editableRowAt(s, rows, i) : null;
    return {
      ...s,
      key: row ? row.id : `#${i}`,
      published: s.published,
      nextDueMs: s.next_due_in_ms,
      active: s.next_due_in_ms !== null,
      row,
    };
  });
}

type StoredRow = Omit<ScheduleView, 'published' | 'next_due_in_ms' | 'limit'> & { id: string; limit?: number | null };

export function storedItems<T extends StoredRow>(rows: readonly T[]): ReservationItem<T>[] {
  return rows.map((row) => ({
    key: row.id,
    name: row.name,
    origin: row.origin,
    destination: row.destination,
    payload_type: row.payload_type,
    period_secs: row.period_secs,
    jitter_secs: row.jitter_secs,
    priority: row.priority,
    limit: row.limit ?? null,
    paused: row.paused,
    published: null,
    nextDueMs: null,
    active: !row.paused,
    row,
  }));
}

/** Search over the name and both ends, ignoring case. */
export function matchesQuery(item: { name: string; origin: string; destination: string }, query: string): boolean {
  const q = query.trim().toLowerCase();
  if (!q) return true;
  return [item.name, item.origin, item.destination].some((text) => text.toLowerCase().includes(q));
}

/** `150s`, or `150s ±10` with jitter. */
export function periodText(periodSecs: number, jitterSecs: number): string {
  return jitterSecs > 0 ? `${periodSecs}s ±${jitterSecs}` : `${periodSecs}s`;
}

/** One tally cell; only counters in the contract become cells. */
export type TallyCellKey =
  | 'published'
  | 'accepted'
  | 'rejected'
  | 'cancelled'
  | 'completed'
  | 'failed'
  | 'deadline_exceeded';

export interface TallyCell {
  key: TallyCellKey;
  value: number;
}

/**
 * The seven tally cells, all backed by real counters; no cell stands ahead of the contract.
 *
 * `orphaned` is not here: it is a restart symptom rather than a standing cell (zero in a
 * clean run), so the view draws it as a line shown only when non-zero, like `unreachable`.
 */
export function tallyCells(tally: Tally): TallyCell[] {
  return [
    { key: 'published', value: tally.published },
    { key: 'accepted', value: tally.accepted },
    { key: 'rejected', value: tally.rejected },
    { key: 'cancelled', value: tally.cancelled },
    { key: 'completed', value: tally.completed },
    { key: 'failed', value: tally.failed },
    { key: 'deadline_exceeded', value: tally.deadline_exceeded },
  ];
}

/** One count of what came after a refused withdrawal, with its reasons, largest first. */
export interface DiversionCount {
  key: 'cancel_refused' | 'destination_changed' | 'destination_refused' | 'destination_unanswered';
  value: number;
  reasons: [CancelRefusalReason | DestinationRefusalReason, number][];
  /** Those of a reason the simulator does not know. */
  other: number;
}

/** The counts that are not zero: a run whose withdrawals all came in time has nothing to say here. */
export function diversionCounts(tally: Tally): DiversionCount[] {
  const count = (key: DiversionCount['key'], by: Partial<Record<DiversionCount['reasons'][number][0], number>> = {}) => {
    const value = tally[key] ?? 0;
    const reasons = (Object.entries(by) as DiversionCount['reasons']).filter(([, n]) => n > 0).sort((a, b) => b[1] - a[1]);
    const named = reasons.reduce((sum, [, n]) => sum + n, 0);
    return { key, value, reasons, other: named > 0 ? Math.max(0, value - named) : 0 };
  };
  return [
    count('cancel_refused', tally.cancel_refused_by),
    count('destination_changed'),
    count('destination_refused', tally.destination_refused_by),
    count('destination_unanswered'),
  ].filter((c) => c.value > 0);
}
