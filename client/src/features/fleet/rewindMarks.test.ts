import { describe, expect, it } from 'vitest';
import type { FleetEvent } from './fleetTypes';
import { bucketMarks, markBucketMs, markLevel, MARK_BUCKETS } from './rewindMarks';

const ev = (kind: string, category: FleetEvent['category'], t: number, severity?: string): FleetEvent => ({
  kind,
  category,
  sim_time_ms: t,
  ...(severity ? { severity } : {}),
});
const at = (e: FleetEvent) => e.sim_time_ms;

describe('markBucketMs', () => {
  it('takes the shortest listed length that fits the span into the buckets', () => {
    expect(markBucketMs(60_000, 120)).toBe(1_000);
    expect(markBucketMs(600_000, 120)).toBe(5_000);
    expect(markBucketMs(86_400_000, MARK_BUCKETS)).toBe(900_000);
  });

  it('keeps a whole-hour length past the longest listed one', () => {
    expect(markBucketMs(60 * 86_400_000, 120)).toBe(12 * 3_600_000);
    expect(markBucketMs(61 * 86_400_000, 120)).toBe(13 * 3_600_000);
  });
});

describe('markLevel', () => {
  it('draws a raised alarm as one, a cleared alarm and anything else not', () => {
    expect(markLevel(ev('AlarmRaised', 'Alarm', 0, 'Warning'))).toBe('alarm');
    expect(markLevel(ev('AlarmCleared', 'Alarm', 0))).toBe('info');
    expect(markLevel(ev('TaskCompleted', 'Mission', 0))).toBe('done');
    expect(markLevel(ev('TaskStarted', 'Mission', 0))).toBe('info');
  });
});

describe('bucketMarks', () => {
  it('counts each bucket and names its most urgent event, leaving empty buckets out', () => {
    const buckets = bucketMarks(
      [
        ev('TaskStarted', 'Mission', 1_000),
        ev('AlarmRaised', 'Alarm', 2_000, 'Warning'),
        ev('TaskCompleted', 'Mission', 3_000),
        ev('TaskStarted', 'Mission', 25_000),
      ],
      at,
      0,
      30_000,
      10_000,
    );
    expect(buckets.map((b) => [b.index, b.count, b.level, b.event.kind])).toEqual([
      [0, 3, 'alarm', 'AlarmRaised'],
      [2, 1, 'info', 'TaskStarted'],
    ]);
  });

  it('ranks alarms by grade and takes the newest of equals', () => {
    const [bucket] = bucketMarks(
      [
        ev('AlarmRaised', 'Alarm', 1_000, 'Critical'),
        ev('AlarmRaised', 'Alarm', 2_000, 'Warning'),
        ev('AlarmRaised', 'Alarm', 3_000, 'Critical'),
      ],
      at,
      0,
      10_000,
      10_000,
    );
    expect(bucket.count).toBe(3);
    expect(bucket.event.sim_time_ms).toBe(3_000);
    expect(bucket.event.severity).toBe('Critical');
  });

  it('leaves out events before the origin or after the end', () => {
    const buckets = bucketMarks(
      [ev('TaskStarted', 'Mission', 500), ev('TaskStarted', 'Mission', 5_000), ev('TaskStarted', 'Mission', 12_000)],
      at,
      1_000,
      10_000,
      1_000,
    );
    expect(buckets.map((b) => b.index)).toEqual([4]);
  });
});
