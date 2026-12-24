import type { AlarmLive } from './fleetTypes';

/** The alarm of a robot that holds a move and stands still. */
const DRIVE_STALLED_CODE = 'robot_drive_stalled';

/** Robots standing one behind another, or in a ring of waits, with an alarm each. */
export interface AlarmQueue {
  /** Names the queue across frames, whatever joins or leaves behind its front. */
  key: string;
  /** The robot everyone waits behind, by name; `null` for a ring, which has no front. */
  front: string | null;
  /** The robots of a ring in the order they wait, by name; empty for a queue with a front. */
  ring: string[];
  /** The alarms of the robots waiting, in the order given. */
  alarms: AlarmLive[];
}

export type AlarmEntry = { alarm: AlarmLive; queue?: undefined } | { queue: AlarmQueue; alarm?: undefined };

/** The robot names in a sentence value, which the fleet joins with commas. */
function namesIn(value: string | undefined): string[] {
  return (value ?? '')
    .split(',')
    .map((name) => name.trim())
    .filter(Boolean);
}

/**
 * Folds the alarms of robots stopped behind one another into one entry per queue.
 *
 * A stalled robot's alarm names only the robot right in front of it, and the one at the front usually
 * has no alarm at all, so on a list of rows a person has to follow the names to find whom to go to.
 * This follows them. An alarm that names nobody in front, or a queue of one, stays a row of its own.
 * Every alarm given is in exactly one entry; an entry stands where its first alarm stood.
 */
export function groupAlarmQueues(
  alarms: readonly AlarmLive[],
  robotName: (robotId: string) => string | null,
): AlarmEntry[] {
  const stalls = new Map<string, { next: string | null; ring: string[] }>();
  for (const alarm of alarms) {
    const name = alarm.code === DRIVE_STALLED_CODE ? robotName(alarm.source) : null;
    if (name === null) continue;
    stalls.set(name, { next: namesIn(alarm.params?.holders)[0] ?? null, ring: namesIn(alarm.params?.ring) });
  }

  const ends = new Map<string, Pick<AlarmQueue, 'key' | 'front' | 'ring'> | null>();
  const ringOf = (ring: string[]) => ({ key: `ring:${[...ring].sort().join(',')}`, front: null, ring });
  /** Where the waits lead from `start`; `null` when it waits behind nobody. */
  const endOf = (start: string) => {
    const passed: string[] = [];
    let at = start;
    for (;;) {
      const stall = stalls.get(at);
      if (stall && stall.ring.length > 1) return ringOf(stall.ring);
      if (!stall?.next) return at === start ? null : { key: `behind:${at}`, front: at, ring: [] };
      const seen = passed.indexOf(at);
      if (seen >= 0) return ringOf(passed.slice(seen));
      passed.push(at);
      at = stall.next;
    }
  };
  for (const name of stalls.keys()) ends.set(name, endOf(name));

  const keyOf = (alarm: AlarmLive) => {
    const name = alarm.code === DRIVE_STALLED_CODE ? robotName(alarm.source) : null;
    return (name !== null && ends.get(name)) || null;
  };
  const sizes = new Map<string, number>();
  for (const alarm of alarms) {
    const end = keyOf(alarm);
    if (end) sizes.set(end.key, (sizes.get(end.key) ?? 0) + 1);
  }

  const entries: AlarmEntry[] = [];
  const queues = new Map<string, AlarmQueue>();
  for (const alarm of alarms) {
    const end = keyOf(alarm);
    if (!end || (sizes.get(end.key) ?? 0) < 2) {
      entries.push({ alarm });
      continue;
    }
    const queue = queues.get(end.key);
    if (queue) {
      queue.alarms.push(alarm);
      continue;
    }
    const opened = { ...end, alarms: [alarm] };
    queues.set(end.key, opened);
    entries.push({ queue: opened });
  }
  return entries;
}
