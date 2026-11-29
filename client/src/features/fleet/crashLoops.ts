import { useSyncExternalStore } from 'react';

import type { components } from '../../api/generated';
import { fetchAllPages } from '../../api/pages';
import { compareNames } from '../../lib/nameOrder';
import { FLOOR_ALARM_POLL_MS } from './liveAlarms';

type SwInstance = components['schemas']['SwInstance'];

/** The install state of a program that kept dying, which its host agent stopped restarting. */
export const CRASH_LOOP_STATE = 'CrashLoop';

/** An unanswered Solution server is given up on after this long, so a round never stalls. */
const CRASH_LOOP_TIMEOUT_MS = 5_000;

/** One install standing in a crash loop, as the alarm tab lists it. */
export interface CrashLoopInstall {
  id: string;
  host: string;
  /** Robot of the host, when the install runs on one. */
  robot: string | null;
  packageName: string;
  version: string;
}

/**
 * What the console knows of crash-looping installs.
 *
 * `pending` = not answered yet, so nothing is shown. `unknown` = the Solution server did not answer
 * the last ask: a zero there would claim no program is down. There is no acknowledge or clear: a row
 * leaves when its install leaves the state, which "Start" on the install screen does.
 */
export type CrashLoopRead =
  | { status: 'pending' }
  | { status: 'unknown' }
  | { status: 'known'; installs: CrashLoopInstall[] };

const PENDING: CrashLoopRead = { status: 'pending' };

/** Install rows as alarm rows, by host then package so a host's programs sit together. */
export function crashLoopInstalls(rows: readonly SwInstance[]): CrashLoopInstall[] {
  return rows
    .filter((row) => row.state === CRASH_LOOP_STATE)
    .map((row) => ({
      id: row.id,
      host: row.host_name,
      robot: row.robot_serial_number ?? null,
      packageName: row.package_name,
      version: row.release_version,
    }))
    .sort((a, b) => compareNames(a.host, b.host) || compareNames(a.packageName, b.packageName));
}

/** How many installs the bell and the active cell add; an unknown or pending read adds none. */
export function crashLoopCount(read: CrashLoopRead): number {
  return read.status === 'known' ? read.installs.length : 0;
}

function sameRead(a: CrashLoopRead, b: CrashLoopRead): boolean {
  if (a.status !== b.status) return false;
  if (a.status !== 'known' || b.status !== 'known') return true;
  return (
    a.installs.length === b.installs.length &&
    a.installs.every((row, i) => {
      const other = b.installs[i];
      return (
        row.id === other.id &&
        row.host === other.host &&
        row.robot === other.robot &&
        row.packageName === other.packageName &&
        row.version === other.version
      );
    })
  );
}

export interface CrashLoopWatch {
  get: () => CrashLoopRead;
  subscribe: (listener: () => void) => () => void;
}

/**
 * A watch that asks while anyone listens, every `intervalMs` and only while the tab is visible.
 *
 * The bell and the alarm tab share it, so the Solution server is asked once per round however many
 * places show the answer. The first listener starts it and the last one stops it; a stopped watch
 * forgets its answer, since an answer kept while nobody asked would read as current later. An
 * unchanged answer keeps its object, so listeners do not re-render each round.
 */
export function createCrashLoopWatch(
  fetchRows: (signal: AbortSignal) => Promise<SwInstance[]>,
  intervalMs: number,
  isHidden: () => boolean,
): CrashLoopWatch {
  let current = PENDING;
  const listeners = new Set<() => void>();
  let timer: ReturnType<typeof setInterval> | null = null;
  let inFlight = false;
  // Bumped on stop, so an answer to an ask from before the stop is dropped.
  let generation = 0;

  const publish = (next: CrashLoopRead) => {
    if (sameRead(current, next)) return;
    current = next;
    listeners.forEach((listener) => listener());
  };

  const poll = async () => {
    if (inFlight || isHidden()) return;
    const asked = generation;
    inFlight = true;
    let next: CrashLoopRead;
    try {
      next = { status: 'known', installs: crashLoopInstalls(await fetchRows(AbortSignal.timeout(CRASH_LOOP_TIMEOUT_MS))) };
    } catch {
      next = { status: 'unknown' };
    } finally {
      // An ask from before a stop leaves the mark alone: it belongs to the ask the restart began.
      if (asked === generation) inFlight = false;
    }
    if (asked === generation) publish(next);
  };

  // A tab that comes back asks at once rather than showing what it knew before it was hidden.
  const onVisible = () => {
    if (!isHidden()) void poll();
  };

  const start = () => {
    void poll();
    timer = setInterval(() => void poll(), intervalMs);
    if (typeof document !== 'undefined') document.addEventListener('visibilitychange', onVisible);
  };

  const stop = () => {
    if (timer !== null) clearInterval(timer);
    timer = null;
    generation += 1;
    inFlight = false;
    current = PENDING;
    if (typeof document !== 'undefined') document.removeEventListener('visibilitychange', onVisible);
  };

  return {
    get: () => current,
    subscribe: (listener) => {
      listeners.add(listener);
      if (listeners.size === 1) start();
      return () => {
        listeners.delete(listener);
        if (listeners.size === 0) stop();
      };
    },
  };
}

const watch = createCrashLoopWatch(
  (signal) =>
    fetchAllPages<SwInstance>(
      '/sw-instances',
      { sort: 'host_name:asc', filters: { state: CRASH_LOOP_STATE } },
      signal,
    ),
  FLOOR_ALARM_POLL_MS,
  () => typeof document !== 'undefined' && document.visibilityState === 'hidden',
);

/**
 * Installs the Solution server reports in a crash loop, asked at the floor alarm rate.
 *
 * A crash loop stands on the Solution server, not in any fleet's alarms: the program that died may be
 * the fleet itself. Without this a person learned of it only on the install screen, or from what the
 * dead program stopped doing. See ADR-046.
 */
export function useCrashLoops(): CrashLoopRead {
  return useSyncExternalStore(watch.subscribe, watch.get);
}
