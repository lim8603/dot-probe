/**
 * Running solutions, the data source of the monitoring selector: live ones (real robots) and
 * simulations alike, so a console attached to a simulation reads as one. Only the run axis
 * decides who is listed; the lifecycle axis only labels and groups them. See ADR-020.
 *
 * Each solution may run on its own fleet, so each entry also carries where the console reaches
 * that fleet. See ADR-082.
 */
import { useCallback, useEffect, useState } from 'react';

import { apiClient } from '../../api/client';
import { fetchAllPages } from '../../api/pages';
import type { components } from '../../api/generated';
import { isRunning } from '../solution/solutionMeta';
import { FLEET_WS_URLS } from './fleetSocket';
import { compareNames } from '../../lib/nameOrder';

type Solution = components['schemas']['Solution'];
type FleetConsole = components['schemas']['FleetConsole'];

/**
 * The console WS URLs of a floor's fleet from its `fleet-console` answer.
 *
 * An empty list means the solution chose no fleet install and runs at the console's own fleet
 * address. A failed lookup yields `null` rather than that address: on a site with a fleet per
 * floor, it is another floor's fleet, and showing its robots under this floor's name is worse than
 * showing nothing.
 */
export function consoleUrlsOf(
  answer: FleetConsole | null,
  defaults: readonly string[] = FLEET_WS_URLS,
): readonly string[] | null {
  if (answer === null) return null;
  const urls = answer.urls.map((url) => url.trim()).filter((url) => url.length > 0);
  return urls.length > 0 ? urls : defaults;
}

export interface LiveSolution {
  id: string;
  name: string;
  /** `live` runs real robots; anything else is a simulation. */
  lifecycle: string;
  /** Pinned background map; the source of the monitoring map's tiles. */
  mapId: string;
  /** Pinned background map version; null falls back to the latest. */
  mapVersionId: string | null;
  /** Console WS URLs of this floor's fleet, main first; null when the lookup failed. */
  consoleUrls: readonly string[] | null;
  /** Why the address lookup failed; null when it answered. */
  consoleError: string | null;
}

export interface LiveSolutionsState {
  lives: LiveSolution[];
  loading: boolean;
  error: string | null;
  reload: () => void;
}

/**
 * The floor on screen: the picked one, else the first whose fleet address is known, else the first.
 * Monitoring is the default view after login, not a place to pick every time, and a picked floor
 * that leaves the list falls back the same way.
 *
 * A floor whose address could not be read would open on an offline screen while another floor runs.
 * The fleets' own answers are not waited for: the view would jump to another floor once they came.
 */
export function pickLive(lives: readonly LiveSolution[], pickedId: string | null): LiveSolution | null {
  return lives.find((l) => l.id === pickedId) ?? lives.find((l) => l.consoleUrls !== null) ?? lives[0] ?? null;
}

/** Browser storage key of the last picked floor. */
export const PICKED_LIVE_KEY = 'probe.fleet.pickedLive';

/**
 * The floor picked last in this browser, so reopening monitoring returns to it rather than to the
 * first floor. A floor no longer running falls back through {@link pickLive}. Storage may be
 * blocked (private window, cleared site data); then nothing is remembered.
 */
export function loadPickedLive(): string | null {
  try {
    return localStorage.getItem(PICKED_LIVE_KEY);
  } catch {
    return null;
  }
}

/** Remembers the picked floor; clearing the pick forgets it. */
export function savePickedLive(id: string | null): void {
  try {
    if (id === null) localStorage.removeItem(PICKED_LIVE_KEY);
    else localStorage.setItem(PICKED_LIVE_KEY, id);
  } catch {
    // Storage blocked: the pick lasts for this page only.
  }
}

/** Live ones first, then simulations; by name within each group, as the selector groups them. */
export function byGroupThenName(a: { lifecycle: string; name: string }, b: { lifecycle: string; name: string }): number {
  const live = (s: { lifecycle: string }) => (s.lifecycle === 'live' ? 0 : 1);
  return live(a) - live(b) || compareNames(a.name, b.name);
}

/** Loads the running solutions; `reload` refetches. */
export function useLiveSolutions(): LiveSolutionsState {
  const [lives, setLives] = useState<LiveSolution[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [nonce, setNonce] = useState(0);

  const reload = useCallback(() => setNonce((n) => n + 1), []);

  // State is set only inside this callback: calling setState directly in the effect body
  // cascades renders (react-hooks/set-state-in-effect) and splits the first load from reloads.
  const fetchLives = useCallback(async (signal: AbortSignal) => {
    setLoading(true);
    try {
      const rows = await fetchAllPages<Solution>('/solutions', { sort: 'name:asc' }, signal);
      if (signal.aborted) return;
      const running = rows.filter((s) => isRunning(String(s.state ?? ''))).sort(byGroupThenName);
      const consoles = await Promise.all(
        running.map((s) =>
          apiClient
            .get<FleetConsole>(`/solutions/${encodeURIComponent(s.id)}/fleet-console`, { signal })
            .then(
              (answer) => ({ answer, error: null }),
              (err: unknown) => ({ answer: null, error: err instanceof Error ? err.message : String(err) }),
            ),
        ),
      );
      if (signal.aborted) return;
      setLives(
        running.map((s, i) => ({
          id: s.id,
          name: s.name,
          lifecycle: s.lifecycle,
          mapId: s.map_id,
          mapVersionId: s.map_version_id ?? null,
          consoleUrls: consoleUrlsOf(consoles[i].answer),
          consoleError: consoles[i].error,
        })),
      );
      setError(null);
    } catch (err) {
      if (signal.aborted) return;
      setLives([]);
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      if (!signal.aborted) setLoading(false);
    }
  }, []);

  useEffect(() => {
    const controller = new AbortController();
    void fetchLives(controller.signal);
    return () => controller.abort();
  }, [fetchLives, nonce]);

  return { lives, loading, error, reload };
}
