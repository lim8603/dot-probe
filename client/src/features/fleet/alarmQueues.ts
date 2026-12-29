import type { AlarmLive } from './fleetTypes';

/** The alarm of a robot that holds a move and stands still. */
const DRIVE_STALLED_CODE = 'robot_drive_stalled';
/** Its variant for a robot that keeps moving and gets no nearer: it stands behind nobody. */
const NO_NEARER = 'no_nearer';

/** Robots standing one behind another, or in a ring of waits, with an alarm each. */
export interface AlarmQueue {
  /** Names the queue across frames, whatever joins or leaves behind its front. */
  key: string;
  /**
   * The robots the queue waits for that do not wait in it themselves, by the name the fleet gives them
   * (the serial, or the id of a robot without one). Several can stand in one zone, and any of them may
   * be the one to go to. Empty for a ring, which has no front.
   */
  fronts: string[];
  /** The robots of a ring, by name and in no order of waiting; empty for a queue with a front. */
  ring: string[];
  /** The alarms of the robots waiting, in the order given. */
  alarms: AlarmLive[];
  /**
   * The alarms that say what holds the queue and what to do: those right behind a front, or in the
   * ring, one for each wording.
   */
  leads: AlarmLive[];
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
 * A stalled robot's alarm names only the robots right in front of it, and the one at the front usually
 * has no alarm at all, so on a list of rows a person has to follow the names to find whom to go to.
 * This follows them, by the first name where there are several. An alarm that names nobody in front, one
 * of a robot that moves, or a queue of one, stays a row of its own. Every alarm given is in exactly one entry; an entry stands
 * where its first alarm stood.
 */
export function groupAlarmQueues(
  alarms: readonly AlarmLive[],
  robotName: (robotId: string) => string | null,
): AlarmEntry[] {
  /** The name the fleet writes into other robots' alarms for this one. */
  const nameOf = (alarm: AlarmLive) =>
    alarm.code === DRIVE_STALLED_CODE && alarm.params?.variant !== NO_NEARER
      ? (robotName(alarm.source) ?? alarm.source)
      : null;

  const stalls = new Map<string, { holders: string[]; ring: string[] }>();
  for (const alarm of alarms) {
    const name = nameOf(alarm);
    if (name === null) continue;
    stalls.set(name, { holders: namesIn(alarm.params?.holders), ring: namesIn(alarm.params?.ring) });
  }

  const ringOf = (ring: string[]) => ({ key: `ring:${[...ring].sort().join(',')}`, ring: [...ring].sort() });
  /** Where the waits lead from `start`; `null` when it waits behind nobody. */
  const endOf = (start: string): Pick<AlarmQueue, 'key' | 'ring'> | null => {
    const passed: string[] = [];
    let at = start;
    for (;;) {
      const stall = stalls.get(at);
      if (stall && stall.ring.length > 1) return ringOf(stall.ring);
      if (!stall?.holders.length) return at === start ? null : { key: `behind:${at}`, ring: [] };
      const seen = passed.indexOf(at);
      if (seen >= 0) return ringOf(passed.slice(seen));
      passed.push(at);
      at = stall.holders[0];
    }
  };
  const ends = new Map([...stalls.keys()].map((name) => [name, endOf(name)] as const));

  const members = new Map<string, AlarmLive[]>();
  const endOfAlarm = (alarm: AlarmLive) => ends.get(nameOf(alarm) ?? '') ?? null;
  for (const alarm of alarms) {
    const end = endOfAlarm(alarm);
    if (end) members.set(end.key, [...(members.get(end.key) ?? []), alarm]);
  }

  const entries: AlarmEntry[] = [];
  const opened = new Set<string>();
  for (const alarm of alarms) {
    const end = endOfAlarm(alarm);
    const waiting = end ? (members.get(end.key) ?? []) : [];
    if (!end || waiting.length < 2) {
      entries.push({ alarm });
      continue;
    }
    if (opened.has(end.key)) continue;
    opened.add(end.key);
    const names = new Set(waiting.map(nameOf));
    const holdersOf = (one: AlarmLive) => stalls.get(nameOf(one) ?? '')?.holders ?? [];
    const fronts = end.ring.length
      ? []
      : [...new Set(waiting.flatMap(holdersOf).filter((holder) => !names.has(holder)))];
    const atTheFront = (one: AlarmLive) =>
      end.ring.length ? end.ring.includes(nameOf(one) ?? '') : holdersOf(one).some((holder) => fronts.includes(holder));
    const worded = new Map<string, AlarmLive>();
    for (const one of waiting) {
      const wording = one.params?.variant ?? '';
      if (atTheFront(one) && !worded.has(wording)) worded.set(wording, one);
    }
    entries.push({ queue: { ...end, fronts, alarms: waiting, leads: [...worded.values()] } });
  }
  return entries;
}
