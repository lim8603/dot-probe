import { describe, expect, it } from 'vitest';
import { pickSim, simulationsOf, type SimSolution } from './useSimTarget';

const row = (id: string, lifecycle: string, state: string, simulator: string | null = null) => ({
  id,
  name: id,
  lifecycle,
  state,
  sim_order_sw_instance_id: simulator,
});

describe('simulationsOf', () => {
  it('lists running simulations first, then drafts waiting with a simulator chosen', () => {
    const rows = [
      row('live-1', 'live', 'Running(Live)'),
      row('wait-b', 'draft', 'Stopped', 'install'),
      row('run-a', 'draft', 'Running(Simulation)'),
      row('no-sim', 'draft', 'Created'),
      row('wait-a', 'draft', 'Created', 'install'),
      row('old', 'retired', 'Stopped', 'install'),
    ];
    expect(simulationsOf(rows).map((s) => [s.id, s.running])).toEqual([
      ['run-a', true],
      ['wait-a', false],
      ['wait-b', false],
    ]);
  });
});

describe('pickSim', () => {
  const sim = (id: string, running: boolean): SimSolution => ({ id, name: id, lifecycle: 'draft', running });
  const sims = [sim('run-a', true), sim('run-b', true), sim('wait-a', false)];

  it('returns to the simulation picked last, waiting ones included', () => {
    expect(pickSim(sims, 'run-b')?.id).toBe('run-b');
    expect(pickSim(sims, 'wait-a')?.id).toBe('wait-a');
  });

  it('otherwise opens the first running one, never a waiting one on its own', () => {
    expect(pickSim(sims, 'gone')?.id).toBe('run-a');
    expect(pickSim([sim('wait-a', false)], null)).toBeNull();
    expect(pickSim([], 'run-a')).toBeNull();
  });
});
