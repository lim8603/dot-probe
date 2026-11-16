import { describe, expect, it } from 'vitest';
import type { LiveSolution } from '../fleet/useLiveSolutions';
import { pickSim, simulationsOf } from './useSimTarget';

const solution = (id: string, lifecycle: string): LiveSolution => ({
  id,
  name: id,
  lifecycle,
  mapId: 'm',
  mapVersionId: null,
  consoleUrls: [],
});

describe('simulationsOf', () => {
  it('keeps only the running simulations: a live solution has no order simulator', () => {
    const lives = [solution('live-1', 'live'), solution('sim-a', 'draft'), solution('sim-b', 'draft')];
    expect(simulationsOf(lives).map((s) => s.id)).toEqual(['sim-a', 'sim-b']);
  });
});

describe('pickSim', () => {
  const sims = [solution('sim-a', 'draft'), solution('sim-b', 'draft')];

  it('returns to the simulation picked last, else the first', () => {
    expect(pickSim(sims, 'sim-b')?.id).toBe('sim-b');
    expect(pickSim(sims, 'gone')?.id).toBe('sim-a');
    expect(pickSim(sims, null)?.id).toBe('sim-a');
  });

  it('picks nothing when no simulation runs', () => {
    expect(pickSim([], 'sim-a')).toBeNull();
  });
});
