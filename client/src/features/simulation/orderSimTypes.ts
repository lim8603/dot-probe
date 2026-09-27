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
    };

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
 * Distribution per reason, zero reasons dropped, largest first.
 *
 * Tolerates a missing `by_reason`: against an older order-sim an empty distribution is
 * correct, but losing the whole screen is not; one derived value must not blank the
 * console because of version skew.
 */
export function rejectionBars(tally: Tally): [RejectionReason, number][] {
  const byReason = tally.by_reason ?? ({} as Partial<RejectionTally>);
  return REJECTION_REASONS.map(
    (reason) => [reason, byReason[reason] ?? 0] as [RejectionReason, number],
  )
    .filter(([, count]) => count > 0)
    .sort((a, b) => b[1] - a[1]);
}

/**
 * Expected publishes per hour, counting active schedules only.
 *
 * Paused or exhausted rows left in the sum would make "this is what goes out on start" a
 * lie. When this number exceeds throughput the queue diverges; the total row shows that
 * before the run starts.
 */
export function ordersPerHour(schedules: ScheduleView[]): number {
  return schedules
    .filter((s) => s.next_due_in_ms !== null && s.period_secs > 0)
    .reduce((sum, s) => sum + 3600 / s.period_secs, 0);
}

/**
 * Inflow per destination (per hour): load on a merge point is invisible when spread over
 * schedule rows.
 */
export function inflowByDestination(schedules: ScheduleView[]): [string, number][] {
  const map = new Map<string, number>();
  for (const s of schedules) {
    if (s.next_due_in_ms === null || s.period_secs <= 0) continue;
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
