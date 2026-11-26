import { useCallback, useEffect, useMemo, useState } from 'react';
import type { components } from '../../api/generated';
import { fetchAllPages } from '../../api/pages';
import { isRunning } from '../solution/solutionMeta';
import { ORDER_SIM_URL, fetchOrderSimConsole } from './orderSimApi';
import { compareNames } from '../../lib/nameOrder';

type Solution = components['schemas']['Solution'];

/** Browser storage key of the simulation solution picked last on this screen. */
export const PICKED_SIM_KEY = 'probe.simulation.pickedSolution';

function loadPickedSim(): string | null {
  try {
    return localStorage.getItem(PICKED_SIM_KEY);
  } catch {
    return null;
  }
}

function savePickedSim(id: string | null): void {
  try {
    if (id === null) localStorage.removeItem(PICKED_SIM_KEY);
    else localStorage.setItem(PICKED_SIM_KEY, id);
  } catch {
    // Storage blocked: the pick lasts for this page only.
  }
}

/** A simulation solution the screen can show: one that runs, or one waiting with a simulator chosen. */
export interface SimSolution {
  id: string;
  name: string;
  lifecycle: string;
  running: boolean;
}

/**
 * The simulations the picker lists: running ones first, then the drafts that chose an order
 * simulator and are not running, whose reservations are edited before the start (ADR-046). A live
 * solution has no order simulator; a retired one runs nothing again.
 */
export function simulationsOf(rows: readonly Pick<Solution, 'id' | 'name' | 'lifecycle' | 'state' | 'sim_order_sw_instance_id'>[]): SimSolution[] {
  const sims = rows
    .filter((s) => s.lifecycle !== 'live' && s.lifecycle !== 'retired')
    .map((s) => ({ s, running: isRunning(String(s.state ?? '')) }))
    .filter(({ s, running }) => running || Boolean(s.sim_order_sw_instance_id))
    .map(({ s, running }) => ({ id: s.id, name: s.name, lifecycle: s.lifecycle, running }));
  return sims.sort((a, b) => Number(b.running) - Number(a.running) || compareNames(a.name, b.name));
}

/**
 * The simulation on screen: the picked one, else the first running one; none when nothing runs,
 * and the screen then shows the console's own simulator. A waiting one opens only when picked.
 */
export function pickSim(sims: readonly SimSolution[], pickedId: string | null): SimSolution | null {
  return sims.find((s) => s.id === pickedId) ?? sims.find((s) => s.running) ?? null;
}

export interface SimTarget {
  sims: SimSolution[];
  picked: SimSolution | null;
  pick: (id: string | null) => void;
  /**
   * The simulator to read; null while the list or the picked solution's address loads, and for a
   * waiting solution, which has no simulator running for it.
   */
  url: string | null;
  /** Solution could not say where the picked solution's simulator is; its reason. */
  urlError: string | null;
}

interface Resolved {
  solutionId: string;
  url: string | null;
  error: string | null;
}

/**
 * Which order simulator the screen reads, chosen by the solution it serves.
 *
 * One Solution serves many simulators, one per running simulation solution, so the screen picks a
 * solution and asks Solution where that solution's simulator is (ADR-070). With no simulation
 * running it reads the console's own simulator, which then shows it is bound to nothing. An address
 * Solution cannot give is not replaced by the default: that may be another solution's simulator.
 */
export function useSimTarget(): SimTarget {
  const [sims, setSims] = useState<SimSolution[]>([]);
  const [listed, setListed] = useState(false);
  useEffect(() => {
    const controller = new AbortController();
    fetchAllPages<Solution>('/solutions', { sort: 'name:asc' }, controller.signal)
      .then((rows) => {
        setSims(simulationsOf(rows));
        setListed(true);
      })
      .catch(() => {
        if (controller.signal.aborted) return;
        // Without the list the screen still shows the console's own simulator.
        setSims([]);
        setListed(true);
      });
    return () => controller.abort();
  }, []);

  const [pickedId, setPickedId] = useState<string | null>(loadPickedSim);
  const picked = useMemo(() => pickSim(sims, pickedId), [sims, pickedId]);
  const runningKey = picked?.running ? picked.id : null;

  const [resolved, setResolved] = useState<Resolved | null>(null);
  useEffect(() => {
    if (runningKey === null) return undefined;
    const controller = new AbortController();
    fetchOrderSimConsole(runningKey, controller.signal)
      .then((url) => setResolved({ solutionId: runningKey, url, error: null }))
      .catch((err: unknown) => {
        if (controller.signal.aborted) return;
        setResolved({ solutionId: runningKey, url: null, error: err instanceof Error ? err.message : String(err) });
      });
    return () => controller.abort();
  }, [runningKey]);

  const own = resolved !== null && resolved.solutionId === runningKey;
  const url = !listed || (picked !== null && !picked.running) ? null : runningKey === null ? ORDER_SIM_URL : own ? resolved.url : null;
  const urlError = runningKey !== null && own ? resolved.error : null;

  const pick = useCallback((id: string | null) => {
    savePickedSim(id);
    setPickedId(id);
  }, []);

  return { sims, picked, pick, url, urlError };
}
