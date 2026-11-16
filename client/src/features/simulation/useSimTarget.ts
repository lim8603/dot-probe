import { useEffect, useMemo, useState } from 'react';
import { useLiveSolutions, type LiveSolution } from '../fleet/useLiveSolutions';
import { ORDER_SIM_URL, fetchOrderSimConsole } from './orderSimApi';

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

/** The running simulation solutions, in the order the picker lists them. */
export function simulationsOf(lives: readonly LiveSolution[]): LiveSolution[] {
  return lives.filter((l) => l.lifecycle !== 'live');
}

/** The simulation on screen: the picked one, else the first; none when nothing runs. */
export function pickSim(sims: readonly LiveSolution[], pickedId: string | null): LiveSolution | null {
  return sims.find((s) => s.id === pickedId) ?? sims[0] ?? null;
}

export interface SimTarget {
  sims: LiveSolution[];
  picked: LiveSolution | null;
  pick: (id: string | null) => void;
  /** The simulator to read; null while the running list or the picked solution's address loads. */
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
  const { lives, loading } = useLiveSolutions();
  const sims = useMemo(() => simulationsOf(lives), [lives]);
  const [pickedId, setPickedId] = useState<string | null>(loadPickedSim);
  const picked = pickSim(sims, pickedId);
  const pickedKey = picked?.id ?? null;

  const [resolved, setResolved] = useState<Resolved | null>(null);
  useEffect(() => {
    if (pickedKey === null) return undefined;
    const controller = new AbortController();
    fetchOrderSimConsole(pickedKey, controller.signal)
      .then((url) => setResolved({ solutionId: pickedKey, url, error: null }))
      .catch((err: unknown) => {
        if (controller.signal.aborted) return;
        setResolved({ solutionId: pickedKey, url: null, error: err instanceof Error ? err.message : String(err) });
      });
    return () => controller.abort();
  }, [pickedKey]);

  const own = resolved !== null && resolved.solutionId === pickedKey;
  const url = loading ? null : pickedKey === null ? ORDER_SIM_URL : own ? resolved.url : null;
  const urlError = pickedKey !== null && own ? resolved.error : null;

  const pick = (id: string | null) => {
    savePickedSim(id);
    setPickedId(id);
  };

  return { sims, picked, pick, url, urlError };
}
