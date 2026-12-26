import { useCallback, useEffect, useRef, useState } from 'react';
import { apiClient, currentFleetToken } from '../../api/client';
import { pollEvery } from '../../api/pollSignal';
import type { components } from '../../api/types';
import { fetchFleetRunStatus } from '../fleet/fleetRunApi';
import type { FleetAnswer, PairFacts, SideFacts } from './pairSettings';

type FleetPair = components['schemas']['FleetPair'];
type FleetConsole = components['schemas']['FleetConsole'];
type SwInstance = components['schemas']['SwInstance'];

/** How often the two fleets and their hosts are asked again: a step of an order is seen done within it. */
const FACTS_MS = 5_000;

/** How long one fleet is waited for: a host that is down must not hold back what the other says. */
const ANSWER_MS = 3_000;

const NOT_READ: SideFacts = { fleet: { state: 'loading' }, install: null, autostart: null };
const NOBODY_ASKED: SideFacts = { fleet: { state: 'unknown' }, install: null, autostart: null };

/**
 * What the two fleets of `pair` run on now, asked of each fleet itself, and how each install stands.
 *
 * Solution knows what it last sent, not what a fleet runs on: an agent too old drops the settings and
 * still answers that it installed. A fleet that does not answer stays unknown, and is never taken to
 * run on what was sent.
 *
 * The fleets are reached at the addresses of a solution that runs on the pair, main first; a pair no
 * solution runs on has none, and its fleets are not asked.
 *
 * @param onPair - Given the pair as read again each round, so a step done elsewhere shows.
 * @returns The facts, and a function that asks again at once.
 */
export function usePairFacts(pair: FleetPair | null, onPair: (pair: FleetPair) => void): [PairFacts, () => void] {
  const [held, setHeld] = useState<{ id: string; facts: PairFacts } | null>(null);
  const givePair = useRef(onPair);
  useEffect(() => {
    givePair.current = onPair;
  });
  const askNow = useRef<(() => void) | null>(null);

  const id = pair?.id ?? null;
  const main = pair?.main_install_id ?? null;
  const backup = pair?.backup_install_id ?? null;
  const solution = pair?.used_by[0]?.id ?? null;
  useEffect(() => {
    if (!id || !main || !backup) return undefined;
    const left = new AbortController();
    const poll = pollEvery(FACTS_MS, left.signal, async (signal) => {
      const installOf = (install: string): Promise<Omit<SideFacts, 'fleet'>> =>
        apiClient.get<SwInstance>(`/sw-instances/${install}`, { signal }).then(
          // An install no agent starts has no start options.
          (row) => ({ install: row.state, autostart: row.autostart?.enabled ?? false }),
          () => ({ install: null, autostart: null }),
        );
      const urls = solution
        ? await apiClient
            .get<FleetConsole>(`/solutions/${encodeURIComponent(solution)}/fleet-console`, { signal })
            .then((answer) => answer.urls, () => [])
        : [];
      const token = currentFleetToken();
      const ask = async (url: string | undefined): Promise<FleetAnswer> => {
        // One address for the two of them says nothing of which fleet answers.
        if (!url || !token || urls.length !== 2) return { state: 'unknown' };
        return fetchFleetRunStatus(token, url, {
          signal: AbortSignal.any([signal, AbortSignal.timeout(ANSWER_MS)]),
        }).then(
          (status): FleetAnswer => ({ state: 'ok', status }),
          (): FleetAnswer => ({ state: 'unknown' }),
        );
      };
      const [mainFleet, backupFleet, mainInstall, backupInstall, row] = await Promise.all([
        ask(urls[0]),
        ask(urls[1]),
        installOf(main),
        installOf(backup),
        apiClient.get<FleetPair>(`/fleet-pairs/${id}`, { signal }).catch(() => null),
      ]);
      if (left.signal.aborted) return;
      setHeld({
        id,
        facts: { main: { fleet: mainFleet, ...mainInstall }, backup: { fleet: backupFleet, ...backupInstall } },
      });
      if (row) givePair.current(row);
    });
    askNow.current = () => poll.soon();
    return () => {
      askNow.current = null;
      left.abort();
    };
  }, [id, main, backup, solution]);

  const refresh = useCallback(() => askNow.current?.(), []);
  const none = !main || !backup ? NOBODY_ASKED : NOT_READ;
  return [held && held.id === id ? held.facts : { main: none, backup: none }, refresh];
}
