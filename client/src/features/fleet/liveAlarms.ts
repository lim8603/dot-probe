import { useEffect, useMemo, useState } from 'react';

import { currentFleetToken } from '../../api/client';
import { fetchFleetRunStatus, type FleetRunStatus } from './fleetRunApi';
import { severityOfGrade } from './fleetSlice';
import { pickLive, useLiveSolutions, type LiveSolution } from './useLiveSolutions';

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

/**
 * A fleet's active alarm count, optionally without the ones the console calls warnings.
 *
 * Warnings are taken off the total rather than the other grades added up, so an alarm whose grade
 * the per-grade counts leave out, or that this console does not know, still counts: an alarm is
 * never hidden by a gap in the breakdown.
 */
export function statusAlarmCount(status: FleetRunStatus, excludeWarnings: boolean): number {
  if (!excludeWarnings) return status.active_alarms;
  const warnings = Object.entries(status.active_alarms_by_grade).reduce(
    (sum, [grade, n]) => (severityOfGrade(grade) === 'warning' ? sum + n : sum),
    0,
  );
  return Math.max(0, status.active_alarms - warnings);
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
 * Polls each floor's fleets for their `GET /status` `active_alarms` every {@link FLOOR_ALARM_POLL_MS}
 * while the tab is visible.
 *
 * `floorsKey` is the JSON of `{ id, urls }[]`; a string, so a list refetched unchanged does not
 * restart the polling. A floor none of whose fleet URLs answered is absent from the result.
 */
function useFloorAlarmCounts(floorsKey: string, excludeWarnings = false): Record<string, number> {
  const [counts, setCounts] = useState<Record<string, number>>({});

  useEffect(() => {
    const floors = JSON.parse(floorsKey) as Array<{ id: string; urls: string[] }>;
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
                  .then((status) => statusAlarmCount(status, excludeWarnings))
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
  }, [floorsKey, excludeWarnings]);

  return counts;
}

/**
 * Active alarm counts of the live floors other than the visible one.
 *
 * The bell counts only the visible floor, whose socket carries its alarms. The other floors have no
 * socket, so their fleets are polled while the view is mounted. A floor whose fleet does not answer,
 * or whose console address is unknown, is absent from the result.
 */
export function useOtherLiveAlarms(
  lives: readonly LiveSolution[],
  pickedId: string | null,
): OtherLiveAlarms {
  const visible = pickLive(lives, pickedId);
  const visibleId = visible?.id ?? null;
  const visibleUrls = visible?.consoleUrls?.join(' ') ?? null;

  // A floor on the visible floor's own fleet (both on the console's own fleet address, say) is left
  // out: its alarms are the ones the bell already counts.
  const others = lives.filter(
    (l) => l.id !== visibleId && l.consoleUrls !== null && l.consoleUrls.join(' ') !== visibleUrls,
  );
  const key = JSON.stringify(others.map((l) => ({ id: l.id, urls: l.consoleUrls ?? [] })));
  const counts = useFloorAlarmCounts(key);

  // Counts of a floor that became visible, or left the list, are not other floors' any more.
  return useMemo(() => {
    const ids = new Set((JSON.parse(key) as Array<{ id: string }>).map((floor) => floor.id));
    const current = Object.fromEntries(Object.entries(counts).filter(([id]) => ids.has(id)));
    return { counts: current, total: otherLiveAlarmTotal(current, visibleId) };
  }, [counts, key, visibleId]);
}

/**
 * Active alarms on every live floor, for the screens where no fleet socket is open.
 *
 * Off the fleet view the console holds no socket, so without this the bell would read zero while a
 * floor stands on an alarm. Floors on one fleet address are one fleet and count once. `null` until
 * some fleet answers: the bell then shows nothing rather than a zero it does not know. The running
 * solutions are read again each time `enabled` turns on, so a floor started meanwhile counts.
 */
export function useAllLiveAlarmTotal(enabled: boolean, excludeWarnings = false): number | null {
  const { lives, reload } = useLiveSolutions();
  useEffect(() => {
    if (enabled) reload();
  }, [enabled, reload]);

  const seen = new Set<string>();
  const floors = enabled
    ? lives.filter((l) => {
        if (l.consoleUrls === null) return false;
        const urls = l.consoleUrls.join(' ');
        if (seen.has(urls)) return false;
        seen.add(urls);
        return true;
      })
    : [];
  const key = JSON.stringify(floors.map((l) => ({ id: l.id, urls: l.consoleUrls ?? [] })));
  const counts = useFloorAlarmCounts(key, excludeWarnings);

  return useMemo(() => {
    const ids = new Set((JSON.parse(key) as Array<{ id: string }>).map((floor) => floor.id));
    const known = Object.entries(counts)
      .filter(([id]) => ids.has(id))
      .map(([, n]) => n);
    return known.length > 0 ? known.reduce((sum, n) => sum + n, 0) : null;
  }, [counts, key]);
}
