import type { components } from '../../api/generatedFleet';
import { fleetRequest } from '../fleet/fleetRest';
import { compareNames } from '../../lib/nameOrder';

/** `GET /orders/endings`: how orders ended over a window, and people's acts on held orders. */
export type OrderEndingTally = components['schemas']['OrderEndingTally'];

/** The longest window the fleet tallies, in days. */
export const MAX_ENDING_DAYS = 90;

/** A person's acts on an order held or to be held, in the order a person meets them. */
export const ACTS = ['held', 'resumed', 'settled', 'redirected'] as const;
export type Act = (typeof ACTS)[number];

/** Final states of an order that did not finish its work. */
export const UNFINISHED = ['failed', 'partially_completed', 'cancelled', 'deadline_exceeded'] as const;
export type Unfinished = (typeof UNFINISHED)[number];

/** The final state of an order refused at intake: the fleet never took its work on, so it left none unfinished. */
const REJECTED = 'rejected';

/** The tally over the last `days`, from the fleet at `base`. */
export async function fetchOrderEndings(base: string, token: string, days: number): Promise<OrderEndingTally> {
  const response = await fleetRequest(`/orders/endings?days=${days}`, token, {}, base);
  return (await response.json()) as OrderEndingTally;
}

/**
 * One row of an analysis table: a cause or an end reason, its counts by column this period, and its
 * total in the period just before.
 *
 * `key` is the server's own word, `null` where it recorded none. `other` counts what the server sent
 * under a column this console does not know, so the columns always add up to `total`.
 * `previous` is `null` when the earlier period could not be read.
 */
export interface CountRow<C extends string> {
  key: string | null;
  counts: Record<C, number>;
  other: number;
  total: number;
  previous: number | null;
}

interface Counted {
  key: string | null;
  column: string;
  count: number;
}

function zero<C extends string>(columns: readonly C[]): Record<C, number> {
  return Object.fromEntries(columns.map((c) => [c, 0])) as Record<C, number>;
}

function totalsByKey(entries: readonly Counted[]): Map<string | null, number> {
  const totals = new Map<string | null, number>();
  for (const { key, count } of entries) totals.set(key, (totals.get(key) ?? 0) + count);
  return totals;
}

/**
 * Rows for this period from `current`, with the period before as `wide − current`: the fleet tallies
 * back from now only, so the period before is the doubled window less this one. A key seen only
 * before still gets a row, so a cause that went away shows it.
 *
 * Ordered by this period's total, then the period before, most first; the numbers are the server's
 * as they are, never weighted into a score.
 */
function rows<C extends string>(
  columns: readonly C[],
  current: readonly Counted[],
  wide: readonly Counted[] | null,
): CountRow<C>[] {
  const byKey = new Map<string | null, CountRow<C>>();
  const row = (key: string | null) => {
    let found = byKey.get(key);
    if (!found) {
      found = { key, counts: zero(columns), other: 0, total: 0, previous: wide ? 0 : null };
      byKey.set(key, found);
    }
    return found;
  };
  for (const { key, column, count } of current) {
    const target = row(key);
    if ((columns as readonly string[]).includes(column)) target.counts[column as C] += count;
    else target.other += count;
    target.total += count;
  }
  if (wide) {
    const now = totalsByKey(current);
    for (const [key, total] of totalsByKey(wide)) {
      const before = Math.max(0, total - (now.get(key) ?? 0));
      if (before > 0 || byKey.has(key)) row(key).previous = before;
    }
  }
  return [...byKey.values()].sort(
    (a, b) => b.total - a.total || (b.previous ?? 0) - (a.previous ?? 0) || compareNames(String(a.key), String(b.key)),
  );
}

/**
 * The cause of a count, with work a person had held told from an operator's cancel. A record from before
 * the fleet had a word for the first says a cancel for both, and only a hold or a failed order (`held`)
 * is surely the first: a cancel asks for no hold and fails no order.
 */
const causeOf = (code: string | null | undefined, held: boolean): string | null =>
  held && code === 'operator_cancel' ? 'held_by_person' : (code ?? null);

const actEntries = (tally: OrderEndingTally): Counted[] =>
  tally.acts.map(({ cause, act, count }) => ({ key: causeOf(cause, act === 'held'), column: act, count }));

const isUnfinished = ({ state }: { state: string }): boolean => state !== 'completed' && state !== REJECTED;

const unfinishedEntries = (tally: OrderEndingTally): Counted[] =>
  tally.endings
    .filter(isUnfinished)
    .map(({ end_reason, state, orders }) => ({ key: causeOf(end_reason, state === 'failed'), column: state, count: orders }));

const payloadEntries = (tally: OrderEndingTally): Counted[] =>
  tally.endings
    .filter(isUnfinished)
    .map(({ payload, state, orders }) => ({ key: payload ?? null, column: state, count: orders }));

/** People's acts on held orders by what held them. `wide` = the doubled window, or null. */
export function actRows(current: OrderEndingTally, wide: OrderEndingTally | null): CountRow<Act>[] {
  return rows(ACTS, actEntries(current), wide ? actEntries(wide) : null);
}

/** Orders that did not finish, by why they ended. `wide` = the doubled window, or null. */
export function unfinishedRows(current: OrderEndingTally, wide: OrderEndingTally | null): CountRow<Unfinished>[] {
  return rows(UNFINISHED, unfinishedEntries(current), wide ? unfinishedEntries(wide) : null);
}

/**
 * Orders that did not finish, by where their payload was left. A payload left on a robot or nowhere
 * known is one a person has to go and find, so those rows are what the table is for.
 */
export function payloadRows(current: OrderEndingTally, wide: OrderEndingTally | null): CountRow<Unfinished>[] {
  return rows(UNFINISHED, payloadEntries(current), wide ? payloadEntries(wide) : null);
}

/** Orders that completed, orders that did not, and orders refused at intake, this period. */
export function endingTotals(tally: OrderEndingTally): { completed: number; unfinished: number; rejected: number } {
  let completed = 0;
  let unfinished = 0;
  let rejected = 0;
  for (const { state, orders } of tally.endings) {
    if (state === 'completed') completed += orders;
    else if (state === REJECTED) rejected += orders;
    else unfinished += orders;
  }
  return { completed, unfinished, rejected };
}

const DAY_MS = 86_400_000;

/**
 * How far before a window's start the fleet's record may begin and the window still count as whole.
 * It absorbs the clocks of the console and the fleet disagreeing; an hour missing from a period
 * counted in days changes no comparison a person would act on.
 */
const HELD_SLACK_MS = 3_600_000;

/**
 * Whether the fleet holds every order that ended in the last `days` before `nowMs`. A window that
 * starts before `held_since_ms` counts the orders the record no longer has (or never had) as none,
 * so its numbers are no period to compare against.
 */
export function holdsWindow(tally: OrderEndingTally, days: number, nowMs: number): boolean {
  return tally.held_since_ms <= nowMs - days * DAY_MS + HELD_SLACK_MS;
}

/** The change from the period before as signed text (`+27`, `−2`, `0`), or null without one. */
export function changeText(total: number, previous: number | null): string | null {
  if (previous === null) return null;
  const change = total - previous;
  if (change > 0) return `+${change}`;
  if (change < 0) return `−${-change}`;
  return '0';
}
