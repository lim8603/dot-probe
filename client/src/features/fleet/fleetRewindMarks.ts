/**
 * Event marks on the rewind track, folded into buckets of equal length. A track that holds hours
 * of a busy site has far more events than it has room for, so each bucket draws one mark: how many
 * events fell in it and the most urgent of them. The shape follows the fleet's marks reply
 * (`bucket_ms` and `{ index, count, top_grade, event }` per bucket), so the server's buckets and
 * the ones folded here from live events draw the same way. See ADR-042.
 */
import { recordedWallMs } from './fleetOpsHistory';
import type { FleetEvent } from './fleetTypes';
import { alarmGradeRank, isRaisedAlarm } from './fleetSlice';

/** How many buckets a track is cut into, whatever it spans. */
export const MARK_BUCKETS = 120;

/** Bucket lengths a track may use, ms: whole seconds, minutes and hours a person reads at a glance. */
const BUCKET_STEPS_MS = [
  1_000, 2_000, 5_000, 10_000, 15_000, 30_000, 60_000, 120_000, 300_000, 600_000, 900_000, 1_800_000, 3_600_000,
  7_200_000, 10_800_000, 21_600_000,
];

/** What a mark says at a glance: an alarm raised, work completed, or anything else. */
export type MarkLevel = 'alarm' | 'done' | 'info';

/** One bucket that holds at least one event. */
export interface MarkBucket {
  /** Position from the grid's origin, in buckets. */
  index: number;
  count: number;
  /** The level of the most urgent event in the bucket. */
  level: MarkLevel;
  /** The most urgent event in the bucket, the newest of equals: what the mark names and seeks to. */
  event: FleetEvent;
}

/** The level an event's mark is drawn at. A cleared alarm closes one, so it is not drawn as raised. */
export function markLevel(event: FleetEvent): MarkLevel {
  if (isRaisedAlarm(event)) return 'alarm';
  return event.kind.endsWith('Completed') ? 'done' : 'info';
}

/** Orders events within a bucket: a raised alarm by its grade, then completed work, then the rest. */
function urgency(event: FleetEvent): number {
  const level = markLevel(event);
  if (level === 'alarm') return 10 + alarmGradeRank(event.severity);
  return level === 'done' ? 1 : 0;
}

/** A track's marks: buckets of `bucketMs` counted from `originMs`, on the track's axis. */
export interface MarkTrack {
  originMs: number;
  bucketMs: number;
  buckets: MarkBucket[];
}

/**
 * The bucket grid for a track of `lengthMs` ending at `nowMs`: its origin a whole bucket at or before
 * the track's start, and enough buckets to reach a minute past now, so live events keep landing on
 * it until it is read again.
 */
export function markGrid(nowMs: number, lengthMs: number): { originMs: number; bucketMs: number; count: number } {
  const bucketMs = markBucketMs(lengthMs);
  const originMs = Math.floor((nowMs - lengthMs) / bucketMs) * bucketMs;
  const count = Math.ceil((nowMs + 60_000 - originMs) / bucketMs);
  return { originMs, bucketMs, count };
}

/**
 * Joins two sets of buckets on one grid: counts add up, and the more urgent event, the newer of
 * equals, stands for the bucket.
 */
export function mergeMarks(a: readonly MarkBucket[], b: readonly MarkBucket[]): MarkBucket[] {
  const byIndex = new Map<number, MarkBucket>(a.map((bucket) => [bucket.index, bucket]));
  for (const bucket of b) {
    const held = byIndex.get(bucket.index);
    if (!held) {
      byIndex.set(bucket.index, bucket);
      continue;
    }
    const heldRank = urgency(held.event);
    const rank = urgency(bucket.event);
    const at = (e: FleetEvent) => recordedWallMs(e) ?? e.sim_time_ms;
    const lead = rank > heldRank || (rank === heldRank && at(bucket.event) > at(held.event)) ? bucket : held;
    byIndex.set(bucket.index, { ...lead, index: bucket.index, count: held.count + bucket.count });
  }
  return [...byIndex.values()].sort((x, y) => x.index - y.index);
}

/** The shortest listed bucket length that cuts `spanMs` into at most `buckets` buckets. */
export function markBucketMs(spanMs: number, buckets = MARK_BUCKETS): number {
  const least = Math.max(1, spanMs) / Math.max(1, buckets);
  return BUCKET_STEPS_MS.find((step) => step >= least) ?? Math.ceil(least / 3_600_000) * 3_600_000;
}

/**
 * Folds events into buckets of `bucketMs` from `originMs`, leaving out those outside
 * `[originMs, toMs]`. Buckets with no event are left out; the rest come in index order.
 *
 * @param at - Where an event sits on the track's axis, in the same unit as `originMs`.
 */
export function bucketMarks(
  events: readonly FleetEvent[],
  at: (event: FleetEvent) => number,
  originMs: number,
  toMs: number,
  bucketMs: number,
): MarkBucket[] {
  const byIndex = new Map<number, { bucket: MarkBucket; at: number; urgency: number }>();
  for (const event of events) {
    const t = at(event);
    if (!(t >= originMs && t <= toMs)) continue;
    const index = Math.floor((t - originMs) / bucketMs);
    const rank = urgency(event);
    const held = byIndex.get(index);
    if (!held) {
      byIndex.set(index, { bucket: { index, count: 1, level: markLevel(event), event }, at: t, urgency: rank });
      continue;
    }
    held.bucket.count += 1;
    if (rank > held.urgency || (rank === held.urgency && t > held.at)) {
      held.bucket = { ...held.bucket, level: markLevel(event), event };
      held.at = t;
      held.urgency = rank;
    }
  }
  return [...byIndex.values()].map((h) => h.bucket).sort((a, b) => a.index - b.index);
}
