import { useCallback, useEffect, useState } from 'react';
import { currentFleetToken } from '../../api/client';
import { fleetFailureOf, type FleetFailure } from './fleetRest';
import { fetchSignalMap, type SignalMap, type SignalPeriod } from './signalMap';

/** How soon a failed read is tried again. */
const RETRY_MS = 30_000;
/** The least time between two reads, whatever period the fleet says it adds to the map in. */
const SOONEST_MS = 60_000;

interface Read {
  /** What was asked for; an answer to anything else is not shown. */
  of: string;
  /** The newest map read; null until one is. */
  map: SignalMap | null;
  failure: FleetFailure | null;
}

/**
 * The signal map of the floor `solutionId` runs on while `on`, read anew as often as the fleet adds to
 * it. A read that fails leaves the map read before on screen, with the failure beside it.
 */
export function useSignalMap({
  on,
  solutionId,
  days,
  withDrops,
}: {
  on: boolean;
  solutionId: string | null;
  days: SignalPeriod;
  withDrops: boolean;
}) {
  const of = `${solutionId}:${days}`;
  const [read, setRead] = useState<Read | null>(null);
  const [asked, setAsked] = useState(0);

  useEffect(() => {
    if (!on || solutionId === null) return;
    const abort = new AbortController();
    let timer: number | undefined;
    const load = async () => {
      let next = RETRY_MS;
      try {
        const token = currentFleetToken();
        if (!token) throw new Error('no session');
        const map = await fetchSignalMap(days, withDrops, token, abort.signal);
        if (abort.signal.aborted) return;
        setRead({ of, map, failure: null });
        next = Math.max(SOONEST_MS, map.everySecs * 1000);
      } catch (error) {
        if (abort.signal.aborted) return;
        const failure: FleetFailure = currentFleetToken() ? fleetFailureOf(error) : { kind: 'noSession' };
        setRead((before) => (before?.of === of ? { ...before, failure } : { of, map: null, failure }));
      }
      timer = window.setTimeout(() => void load(), next);
    };
    void load();
    return () => {
      abort.abort();
      window.clearTimeout(timer);
    };
  }, [on, solutionId, days, withDrops, of, asked]);

  const retry = useCallback(() => setAsked((n) => n + 1), []);
  return { read: on && read?.of === of ? read : null, retry };
}
