import { describe, expect, it } from 'vitest';

import { ApiError, type components } from '../../api/types';
import {
  DEFAULT_FLEET,
  choiceOf,
  fleetBody,
  fleetOriginOf,
  fleetProblems,
  fleetUsage,
  hasProblems,
  problemsFromRefusal,
  toggledRedundancy,
  type FleetChoice,
} from './fleetChoice';
import type { SwInstanceRow } from './runMode';

type FleetPair = components['schemas']['FleetPair'];
type SolutionRow = components['schemas']['SolutionRow'];

const install = (id: string, host: string) => ({ id, host_name: host }) as SwInstanceRow;
const installs = [
  install('a1', 'host-a'),
  install('b1', 'host-b'),
  install('c1', 'host-c'),
  install('d1', 'host-d'),
  install('d2', 'host-d'),
];
const pair = (name: string, main: string, backup: string, held = false) =>
  ({ name, main_install_id: main, backup_install_id: backup, held }) as FleetPair;
const solution = (id: string, name: string, main: string | null, backup: string | null = null) =>
  ({ id, name, fleet_sw_instance_id: main, fleet_backup_sw_instance_id: backup }) as SolutionRow;

// 1F picking runs the {a1, b1} pair; 2F transfer runs c1 alone.
const pairs = [pair('host-a/host-b', 'a1', 'b1')];
const solutions = [solution('s1', '1F picking', 'a1', 'b1'), solution('s2', '2F transfer', 'c1')];
const redundant = (first: string, second: string, main: 'first' | 'second' = 'first'): FleetChoice => ({
  redundant: true,
  first,
  second,
  main,
});

describe('fleetBody', () => {
  it('sends both fields, the main first whichever combo holds it', () => {
    expect(fleetBody(DEFAULT_FLEET)).toEqual({ fleet_sw_instance_id: null, fleet_backup_sw_instance_id: null });
    expect(fleetBody({ ...DEFAULT_FLEET, first: 'c1' })).toEqual({
      fleet_sw_instance_id: 'c1',
      fleet_backup_sw_instance_id: null,
    });
    expect(fleetBody(redundant('a1', 'b1', 'second'))).toEqual({
      fleet_sw_instance_id: 'b1',
      fleet_backup_sw_instance_id: 'a1',
    });
  });

  it('reads a saved solution back into the combos', () => {
    expect(choiceOf(solutions[0])).toEqual(redundant('a1', 'b1'));
    expect(choiceOf({ fleet_sw_instance_id: null })).toEqual(DEFAULT_FLEET);
  });

  it('turning redundancy on or off empties the second combo', () => {
    expect(toggledRedundancy(redundant('a1', 'b1', 'second'))).toEqual({
      redundant: false,
      first: 'a1',
      second: '',
      main: 'first',
    });
  });
});

describe('fleetProblems', () => {
  const usage = fleetUsage(pairs, solutions, null);

  it('refuses an install of a pair alone, naming the solution that runs the pair', () => {
    const problems = fleetProblems({ ...DEFAULT_FLEET, first: 'b1' }, usage, installs);
    expect(problems.first).toEqual({
      code: 'fleet_in_pair_alone',
      params: { role: 'backup', solution: '1F picking', pair: 'host-a/host-b' },
    });
    expect(hasProblems(fleetProblems(DEFAULT_FLEET, usage, installs))).toBe(false);
  });

  it('lets the solution that alone names the pair turn its redundancy off', () => {
    const own = fleetUsage(pairs, solutions, 's1');
    expect(hasProblems(fleetProblems({ ...DEFAULT_FLEET, first: 'a1' }, own, installs))).toBe(false);
  });

  it('keeps a pair whose lease is held even for its own solution', () => {
    const held = fleetUsage([pair('host-a/host-b', 'a1', 'b1', true)], solutions, 's1');
    expect(fleetProblems({ ...DEFAULT_FLEET, first: 'a1' }, held, installs).first?.code).toBe(
      'fleet_in_pair_alone',
    );
  });

  it('asks for two installs on two hosts', () => {
    expect(fleetProblems(redundant('a1', ''), usage, installs).missing).toBe(true);
    expect(fleetProblems(redundant('d1', 'd1'), usage, installs).second?.code).toBe('fleet_same_install');
    expect(fleetProblems(redundant('d1', 'd2'), usage, installs).second).toEqual({
      code: 'fleet_same_host',
      params: { host: 'host-d' },
    });
  });

  it('marks the install of another pair, or one another solution runs alone', () => {
    const other = fleetProblems(redundant('d1', 'b1'), usage, installs);
    expect(other.second?.code).toBe('fleet_in_other_pair');
    expect(other.first).toBeUndefined();
    const alone = fleetProblems(redundant('c1', 'd1'), usage, installs);
    expect(alone.first).toEqual({ code: 'fleet_used_alone', params: { solution: '2F transfer' } });
  });

  it('takes the same pair again, with the pair main as the main', () => {
    expect(hasProblems(fleetProblems(redundant('b1', 'a1', 'second'), usage, installs))).toBe(false);
    expect(fleetProblems(redundant('b1', 'a1', 'first'), usage, installs).main).toEqual({
      code: 'fleet_pair_main',
      params: { install: 'a1' },
    });
  });

  it("refuses another live solution's installs, but not the live solution's own", () => {
    const live = { ...solution('s3', '3F live', 'd1'), lifecycle: 'live', map_name: '3F' } as SolutionRow;
    const withLive = fleetUsage(pairs, [...solutions, live], null);
    expect(fleetProblems({ ...DEFAULT_FLEET, first: 'd1' }, withLive, installs).first).toEqual({
      code: 'fleet_live_reserved',
      params: { solution: '3F live', background: '3F' },
    });
    expect(fleetProblems(redundant('c1', 'd1'), withLive, installs).second?.code).toBe('fleet_live_reserved');
    const own = fleetUsage(pairs, [...solutions, live], 's3');
    expect(hasProblems(fleetProblems({ ...DEFAULT_FLEET, first: 'd1' }, own, installs))).toBe(false);
  });

  it("does not count a retired solution's installs", () => {
    const retired = { ...solution('s4', 'old 2F', 'd1'), lifecycle: 'retired' } as SolutionRow;
    const withRetired = fleetUsage([], [retired], null);
    expect(withRetired.aloneBy.has('d1')).toBe(false);
    expect(hasProblems(fleetProblems(redundant('d1', 'c1'), withRetired, installs))).toBe(false);
  });

  it('keeps the main of a live solution, which a draft may leave empty', () => {
    expect(fleetProblems(DEFAULT_FLEET, usage, installs, true).first).toEqual({ code: 'fleet_missing', params: {} });
    expect(hasProblems(fleetProblems({ ...DEFAULT_FLEET, first: 'd1' }, usage, installs, true))).toBe(false);
    expect(hasProblems(fleetProblems(DEFAULT_FLEET, usage, installs))).toBe(false);
  });
});

describe('problemsFromRefusal', () => {
  const refusal = (code: string, params: Record<string, string>) =>
    new ApiError(409, 'refused', { reason_code: code, reason_params: params });

  it('puts the refusal on the combo holding the field it names', () => {
    const choice = redundant('d1', 'b1', 'second');
    expect(problemsFromRefusal(choice, refusal('fleet_in_other_pair', { field: 'main' }))?.second?.code).toBe(
      'fleet_in_other_pair',
    );
    expect(problemsFromRefusal(choice, refusal('fleet_same_host', { field: 'backup' }))?.first?.code).toBe(
      'fleet_same_host',
    );
    expect(problemsFromRefusal(choice, refusal('fleet_pair_main', { field: 'main' }))?.main?.code).toBe(
      'fleet_pair_main',
    );
  });

  it('leaves other errors to the toast', () => {
    expect(problemsFromRefusal(DEFAULT_FLEET, new ApiError(409, 'duplicate'))).toBeNull();
    expect(problemsFromRefusal(DEFAULT_FLEET, refusal('fleet_serving', {}))).toBeNull();
  });
});

describe('fleetOriginOf', () => {
  const promote = (id: number, at: string, detail: unknown) => ({ id, action: 'solution.promote', created_at: at, detail });

  it('reads the newest promotion: a displaced live solution hands over its fleet', () => {
    const entries = [
      promote(1, '2026-10-01T00:00:00Z', { displaced: null, fleet: { main: 'f1' } }),
      { id: 3, action: 'solution.start', created_at: '2026-10-03T00:00:00Z', detail: {} },
      promote(2, '2026-10-02T00:00:00Z', { displaced: 'old', fleet: { main: 'f1', inherited: true } }),
    ];
    expect(fleetOriginOf(entries)).toEqual({ kind: 'inherited', from: 'old', at: '2026-10-02T00:00:00Z' });
  });

  it('tells the first live solution from one that chose no fleet', () => {
    expect(fleetOriginOf([promote(1, 't', { displaced: null, fleet: { main: 'f1' } })])?.kind).toBe('first');
    expect(fleetOriginOf([promote(1, 't', { displaced: 'old', fleet: { main: null } })])?.kind).toBe('default');
  });

  it('orders by the record id, not the wall clock, which may have stepped back', () => {
    const first = promote(10, '2026-10-06T12:00:00Z', { displaced: null, fleet: { main: 'f1' } });
    const rollback = promote(12, '2026-10-06T11:00:00Z', { displaced: 'b', fleet: { main: 'f1' } });
    const expected = { kind: 'inherited', from: 'b', at: '2026-10-06T11:00:00Z' };
    expect(fleetOriginOf([first, rollback])).toEqual(expected);
    expect(fleetOriginOf([rollback, first])).toEqual(expected);
  });

  it('says nothing without a promotion record', () => {
    expect(fleetOriginOf([{ id: 1, action: 'solution.clone', created_at: 't', detail: {} }])).toBeNull();
  });
});
