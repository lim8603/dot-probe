import { useEffect, useMemo, useState } from 'react';

import { currentFleetToken } from '../../api/client';
import { fetchFleetRunStatus } from './fleetRunApi';
import { pickLive, type LiveSolution } from './useLiveSolutions';

/** How often the other floors' fleets are asked for their active alarm count. */
export const FLOOR_ALARM_POLL_MS = 10_000;

/** An unreachable fleet is given up on after this long, so one dead floor never stalls a round. */
const FLOOR_ALARM_TIMEOUT_MS = 5_000;

/**
 * A floor's active alarm count from the answers of its fleet's URLs.
 *
 * Of a redundant pair both hosts answer `/status`, but only the active one holds alarms (a standby
 * reports 0), so the floor's count is the largest answer. `null` = no URL answered, and the floor
 * shows nothing rather than a zero it does not know.
 */
export function liveAlarmCount(answers: ReadonlyArray<number | null>): number | null {
  const known = answers.filter((n): n is number => n !== null);
  return known.length > 0 ? Math.max(...known) : null;
}

/** Sum of the active alarms on every floor but the visible one; the "other floors" chip hides at 0. */
export function otherLiveAlarmTotal(
  counts: Readonly<Record<string, number>>,
  visibleId: string | null,
): number {
  return Object.entries(counts).reduce((sum, [id, n]) => (id === visibleId ? sum : sum + n), 0);
}

/** Active alarm counts of the floors other than the visible one, keyed by floor id, and their sum. */
export interface OtherLiveAlarms {
  counts: Record<string, number>;
  total: number;
}

/**
 * Active alarm counts of the live floors other than the visible one.
 *
 * The bell counts only the visible floor, whose socket carries its alarms. The other floors have no
 * socket, so their fleets' `GET /status` `active_alarms` is read every {@link FLOOR_ALARM_POLL_MS}
 * while the view is mounted and the tab is visible. A floor whose fleet does not answer, or whose
 * console address is unknown, is absent from the result.
 */
export function useOtherLiveAlarms(
  lives: readonly LiveSolution[],
  pickedId: string | null,
): OtherLiveAlarms {
  const [counts, setCounts] = useState<Record<string, number>>({});
  const visible = pickLive(lives, pickedId);
  const visibleId = visible?.id ?? null;
  const visibleUrls = visible?.consoleUrls?.join(' ') ?? null;

  // A floor on the visible floor's own fleet (both on the console's own fleet address, say) is left out: its
  // alarms are the ones the bell already counts. A string key keeps the effect from restarting when
  // the list is refetched unchanged.
  const others = lives.filter(
    (l) => l.id !== visibleId && l.consoleUrls !== null && l.consoleUrls.join(' ') !== visibleUrls,
  );
  const key = JSON.stringify(others.map((l) => ({ id: l.id, urls: l.consoleUrls ?? [] })));

  useEffect(() => {
    const floors = JSON.parse(key) as Array<{ id: string; urls: string[] }>;
    if (floors.length === 0) return undefined;
    let cancelled = false;
    let inFlight = false;

    const poll = async () => {
      if (inFlight || document.visibilityState === 'hidden') return;
      const token = currentFleetToken();
      if (!token) return;
      inFlight = true;
      try {
        const rows = await Promise.all(
          floors.map(async (floor) => {
            const answers = await Promise.all(
              floor.urls.map((url) =>
                fetchFleetRunStatus(token, url, { signal: AbortSignal.timeout(FLOOR_ALARM_TIMEOUT_MS) })
                  .then((status) => status.active_alarms)
                  .catch(() => null),
              ),
            );
            return [floor.id, liveAlarmCount(answers)] as const;
          }),
        );
        if (cancelled) return;
        const next: Record<string, number> = {};
        for (const [id, n] of rows) if (n !== null) next[id] = n;
        setCounts(next);
      } finally {
        inFlight = false;
      }
    };

    void poll();
    const timer = setInterval(() => void poll(), FLOOR_ALARM_POLL_MS);
    return () => {
      cancelled = true;
      clearInterval(timer);
    };
  }, [key]);

  // Counts of a floor that became visible, or left the list, are not other floors' any more.
  return useMemo(() => {
    const ids = new Set((JSON.parse(key) as Array<{ id: string }>).map((floor) => floor.id));
    const current = Object.fromEntries(Object.entries(counts).filter(([id]) => ids.has(id)));
    return { counts: current, total: otherLiveAlarmTotal(current, visibleId) };
  }, [counts, key, visibleId]);
}
