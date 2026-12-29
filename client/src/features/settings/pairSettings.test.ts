import { describe, expect, it } from 'vitest';

import { ApiError, type components } from '../../api/types';
import { pairedFleetOf, type PairedFleet } from '../master/usePairedFleets';
import {
  activeSide,
  backupMayBeStarted,
  ignoredBy,
  leaseOf,
  noneAfterOutage,
  otherFleetOf,
  outOfReach,
  rolloutOf,
  runsAsSaved,
  runsOn,
  startedInPlace,
  type PairFacts,
  type PairSettings,
  type SideFacts,
} from './pairSettings';

type FleetPair = components['schemas']['FleetPair'];

const ON: PairSettings = { ha: 'builtin', ha_db: 'shared', lease_ttl_secs: 10 };
const OFF: PairSettings = { ...ON, ha: 'off' };

const pair = (over: Partial<FleetPair> = {}): FleetPair => ({
  id: 'p',
  name: 'pair',
  main_host: 'fleet-1a',
  backup_host: 'fleet-1b',
  main_install_id: 'a',
  backup_install_id: 'b',
  held: false,
  holder_host: null,
  generation: 0,
  standby_db: 'unknown',
  used_by: [],
  settings: ON,
  main_awaits_install: true,
  backup_awaits_install: true,
  min_lease_ttl_secs: 5,
  max_lease_ttl_secs: 300,
  default_lease_ttl_secs: 10,
  updated_at: '2026-12-04T00:00:00Z',
  ...over,
});

const runs = (phase: string, on: PairSettings, install = 'Running'): SideFacts => ({
  fleet: { state: 'ok', status: { phase, pair_settings: on.ha === 'off' ? { ha: 'off' } : on } as never },
  install,
  autostart: false,
});
const silent = (install: string | null, autostart: boolean | null = null): SideFacts => ({
  fleet: { state: 'unknown' },
  install,
  autostart,
});
const facts = (main: SideFacts, backup: SideFacts): PairFacts => ({ main, backup });
const steps = (p: FleetPair, f: PairFacts) =>
  rolloutOf(p, f)?.steps.map((s) => `${s.kind}:${s.sides.join('+')}${s.done ? ' done' : ''}`);

describe('rolloutOf', () => {
  it('turning failover on stops both fleets, then installs on one host after the other', () => {
    const alone = facts(runs('serving', OFF), silent('Running'));
    expect(rolloutOf(pair(), alone)?.kind).toBe('stopBoth');
    expect(steps(pair(), alone)).toEqual(['stop:backup+main', 'install:main', 'install:backup']);
    expect(steps(pair(), facts(silent('Stopped'), silent('CrashLoop')))?.[0]).toBe('stop:main+backup done');
    // One host has them and its fleet runs again: only the other one still has to be stopped.
    const half = pair({ main_awaits_install: false });
    expect(steps(half, facts(runs('serving', ON), silent('Stopped')))).toEqual([
      'stop:backup+main done',
      'install:main done',
      'install:backup',
    ]);
    expect(steps(half, facts(runs('serving', ON), silent('Running')))?.[0]).toBe('stop:backup+main');
  });

  it('keeps the host that has the settings first, whichever of the two it is', () => {
    const half = pair({ backup_awaits_install: false });
    expect(steps(half, facts(silent('Stopped'), runs('serving', ON)))).toEqual([
      'stop:main+backup done',
      'install:backup done',
      'install:main',
    ]);
  });

  it('a change of where the databases are stops both, and settings not known count as others', () => {
    const replicated = pair({ settings: { ...ON, ha_db: 'replicated' } });
    expect(rolloutOf(replicated, facts(runs('serving', ON), runs('standby', ON)))?.kind).toBe('stopBoth');
    // Nothing answers and nothing was ever sent.
    expect(rolloutOf(pair(), facts(silent('Running'), silent('Running')))?.kind).toBe('stopBoth');
    expect(rolloutOf(pair({ main_sent: ON, backup_sent: ON }), facts(silent(null), silent(null)))?.kind).toBe('inTurn');
  });

  it('only another lease length goes to the standby first and stops nothing', () => {
    const longer = pair({ settings: { ...ON, lease_ttl_secs: 20 } });
    expect(rolloutOf(longer, facts(runs('standby', ON), runs('serving', ON)))?.kind).toBe('inTurn');
    expect(steps(longer, facts(runs('standby', ON), runs('serving', ON)))).toEqual(['install:main', 'install:backup']);
    expect(steps(longer, facts(runs('serving', ON), runs('standby', ON)))).toEqual(['install:backup', 'install:main']);
  });

  it('turning failover off stops the standby, installs on the active and leaves the other stopped', () => {
    const off = pair({ settings: OFF });
    const both = facts(runs('standby', ON), runs('serving', ON));
    expect(steps(off, both)).toEqual(['stopStandby:main', 'install:backup', 'leaveStopped:main']);
    expect(steps(off, facts(silent('Stopped'), runs('serving', ON)))?.[0]).toBe('stopStandby:main done');
    // The host left stopped never takes the settings, which does not hold the order open.
    const done = pair({ settings: OFF, backup_awaits_install: false });
    expect(rolloutOf(done, facts(silent('Stopped'), runs('serving', OFF)))).toBeNull();
    expect(runsAsSaved(done, facts(silent('Stopped'), runs('serving', OFF)))).toBe(true);
    // Started again beside it, the other one has to stop.
    expect(steps(done, facts(silent('Running'), runs('serving', OFF)))?.[0]).toBe('stopStandby:main');
  });

  it('goes on with the fleet that drove last where both are stopped, whichever is the main', () => {
    const both = facts(silent('Stopped'), silent('Stopped'));
    const last = (holder_host: string | null) => steps(pair({ settings: OFF, holder_host }), both)?.[1];
    expect(last('FLEET-1B ')).toBe('install:backup');
    expect(last('fleet-1a')).toBe('install:main');
    // Neither ever drove, or neither of the two did.
    expect(last(null)).toBe('install:main');
    expect(last('fleet-9')).toBe('install:main');
    // The main has the settings already. With a database each it still lacks the last records; on a
    // shared one it does not, and stopping it leaves nothing to install.
    const main = { holder_host: 'fleet-1b', main_awaits_install: false };
    expect(steps(pair({ ...main, settings: { ...OFF, ha_db: 'replicated' } }), both)).toEqual([
      'stopStandby:main done',
      'install:backup',
      'leaveStopped:main',
    ]);
    expect(rolloutOf(pair({ ...main, settings: OFF }), both)).toBeNull();
  });

  it('goes on with the fleet left where the other host is lost and nobody drives, and asks no install there', () => {
    const lost = pair({ settings: OFF, main_sent: ON, backup_sent: ON, holder_host: 'fleet-1a' });
    const order = ['stopLeft:backup', 'startLeft:backup'];
    expect(rolloutOf(lost, facts(silent('Unreachable'), runs('standby_manual', ON)))?.kind).toBe('goOnAlone');
    expect(steps(lost, facts(silent('Unreachable'), runs('standby_manual', ON)))).toEqual(order);
    expect(steps(lost, facts(silent('Unreachable'), silent('Stopped')))).toEqual(['stopLeft:backup done', order[1]]);
    expect(steps(lost, facts(runs('standby_manual', ON), silent('Unreachable')))).toEqual(['stopLeft:main', 'startLeft:main']);
  });

  it('does not take a fleet for lost that may drive, whose host answers, or that may not be gone on without', () => {
    const lost = { settings: OFF, main_sent: ON, backup_sent: ON, holder_host: 'fleet-1a' };
    const kind = (over: Partial<FleetPair>, main: SideFacts, backup = runs('standby_manual', ON)) =>
      rolloutOf(pair({ ...lost, ...over }), facts(main, backup))?.kind;
    expect(kind({ held: true }, silent('Unreachable'))).toBe('turnOff');
    expect(kind({}, silent('Unresponsive'))).toBe('turnOff');
    expect(kind({}, silent('Running'))).toBe('turnOff');
    expect(kind({}, runs('serving', ON, 'Unreachable'))).toBe('turnOff');
    // Run alone, it holds no lease however well it drives.
    expect(kind({ main_sent: OFF }, silent('Unreachable'))).toBe('turnOff');
    expect(kind({ main_sent: null, backup_sent: null }, silent('Unreachable'))).toBe('turnOff');
    // The standby is about to take over by itself.
    expect(kind({}, silent('Unreachable'), runs('standby', ON))).toBe('turnOff');
  });

  it('names no host to stop while it cannot tell which fleet is active', () => {
    const off = pair({ settings: OFF });
    expect(steps(off, facts(silent('Running'), silent('Running')))).toEqual(['stopStandby:', 'install:', 'leaveStopped:']);
    expect(steps(off, facts(silent('Stopped'), silent('Stopped')))).toEqual([
      'stopStandby:backup done',
      'install:main',
      'leaveStopped:backup',
    ]);
  });

  it('is nothing once both hosts have the settings, or none were saved', () => {
    const there = { main_awaits_install: false, backup_awaits_install: false };
    expect(rolloutOf(pair(there), facts(silent(null), silent(null)))).toBeNull();
    expect(rolloutOf(pair({ settings: null, ...there }), facts(silent(null), silent(null)))).toBeNull();
  });
});

describe('what the fleets run on', () => {
  const there = pair({ main_awaits_install: false, backup_awaits_install: false });

  it('is applied only when both fleets say so themselves', () => {
    expect(runsAsSaved(there, facts(runs('serving', ON), runs('standby', ON)))).toBe(true);
    expect(runsAsSaved(there, facts(runs('serving', ON), silent('Running')))).toBe(false);
    // What was sent does not stand in for an answer.
    expect(runsAsSaved({ ...there, main_sent: ON, backup_sent: ON }, facts(silent(null), silent(null)))).toBe(false);
  });

  it('two fleets running alone are not what "off" was saved for', () => {
    const off = { ...there, settings: OFF };
    expect(runsAsSaved(off, facts(runs('serving', OFF), runs('serving', OFF)))).toBe(false);
  });

  it('names a fleet that was sent the settings and runs on others', () => {
    expect(ignoredBy(there, facts(runs('serving', ON), runs('serving', OFF)))).toEqual(['backup']);
    expect(ignoredBy(there, facts(runs('serving', ON), silent('Running')))).toEqual([]);
    expect(ignoredBy({ ...there, backup_awaits_install: true }, facts(runs('serving', ON), runs('serving', OFF)))).toEqual([]);
  });

  it('does not compare what a single fleet has no use for', () => {
    expect(runsOn(OFF, { ha: 'off', ha_db: null, lease_ttl_secs: null })).toBe(true);
    expect(runsOn(ON, { ...ON, lease_ttl_secs: 11 })).toBe(false);
  });

  it('takes the fleet that answers as active before the one said to hold the lease, and neither when both do', () => {
    const held = pair({ held: true, holder_host: 'fleet-1a' });
    expect(activeSide(held, facts(silent(null), silent(null)))).toBe('main');
    expect(activeSide(held, facts(runs('standby_manual', ON), runs('serving', ON)))).toBe('backup');
    expect(activeSide(held, facts(runs('serving', ON), runs('serving', ON)))).toBeNull();
  });
});

describe('startedInPlace', () => {
  const alone = (alone_install_id: string | null, over: Partial<FleetPair> = {}) =>
    pair({ settings: OFF, main_awaits_install: false, alone_install_id, ...over });

  it('names the fleet a person started in place of the other one while it drives', () => {
    expect(startedInPlace(alone('b'), facts(silent('Stopped'), runs('serving', ON)))).toEqual({ side: 'backup', joinable: true });
    // It need not answer here: it holds the lease.
    const held = alone('b', { held: true, holder_host: 'fleet-1b', backup_sent: ON });
    expect(startedInPlace(held, facts(silent('Unreachable'), silent('Running')))).toEqual({ side: 'backup', joinable: true });
    expect(startedInPlace(alone('a'), facts(runs('serving', ON), silent('Stopped')))).toEqual({ side: 'main', joinable: true });
  });

  it('says whether the other host can join it as it runs, by what its last install carried', () => {
    const both = facts(silent('Stopped'), runs('serving', OFF));
    expect(startedInPlace(alone('b', { backup_sent: OFF }), both)).toEqual({ side: 'backup', joinable: false });
    expect(startedInPlace(alone('b', { backup_sent: ON }), both)).toEqual({ side: 'backup', joinable: true });
    // Nothing on record: what it says it runs on.
    expect(startedInPlace(alone('b'), both)).toEqual({ side: 'backup', joinable: false });
  });

  it('has the one that drove last installed first where both have to stop for failover', () => {
    const each: PairSettings = { ...ON, ha_db: 'replicated' };
    const both = facts(silent('Stopped'), runs('serving', OFF));
    const back = { settings: each, main_sent: OFF, backup_sent: OFF, holder_host: 'fleet-1b' };
    expect(steps(pair(back), both)).toEqual(['stop:main+backup', 'install:backup', 'install:main']);
    // On one shared database the order says nothing about the records.
    expect(steps(pair({ ...back, settings: ON }), both)?.slice(1)).toEqual(['install:main', 'install:backup']);
  });

  it('is nothing before it drives, with nobody started, or once failover is on again', () => {
    expect(startedInPlace(alone('b'), facts(silent('Stopped'), runs('standby', ON)))).toBeNull();
    expect(startedInPlace(alone('b'), facts(silent('Stopped'), silent('Stopped')))).toBeNull();
    expect(startedInPlace(alone('b'), facts(runs('serving', OFF), silent('Stopped')))).toBeNull();
    expect(startedInPlace(alone(null), facts(silent('Stopped'), runs('serving', ON)))).toBeNull();
    expect(startedInPlace(pair({ settings: OFF }), facts(silent('Stopped'), runs('serving', ON)))).toBeNull();
    expect(startedInPlace(alone('b', { settings: ON }), facts(silent('Stopped'), runs('serving', ON)))).toBeNull();
  });

  it('has the other host installed, and the one that drives not stopped, once failover is on again', () => {
    const each: PairSettings = { ...ON, ha_db: 'replicated' };
    const back = pair({ settings: each, backup_awaits_install: false, main_sent: OFF, backup_sent: each });
    expect(steps(back, facts(silent('Stopped'), runs('serving', each)))).toEqual([
      'stop:main+backup done',
      'install:backup done',
      'install:main',
    ]);
  });
});

describe('backupMayBeStarted', () => {
  it('needs both hosts installed with failover on before it is turned off, and one of them after', () => {
    expect(backupMayBeStarted(pair({ settings: null }))).toBe(false);
    expect(backupMayBeStarted(pair({ main_sent: ON }))).toBe(false);
    expect(backupMayBeStarted(pair({ main_sent: ON, backup_sent: ON }))).toBe(true);
    expect(backupMayBeStarted(pair({ settings: OFF, main_sent: OFF, backup_sent: ON }))).toBe(true);
    expect(backupMayBeStarted(pair({ settings: OFF, main_sent: OFF, backup_sent: null }))).toBe(false);
  });
});

describe('noneAfterOutage', () => {
  const off = pair({ settings: OFF, main_awaits_install: false, backup_awaits_install: false });
  const serves = (autostart: boolean | null) => ({ ...runs('serving', OFF), autostart });

  it('names the running fleet that its host does not start, where only the stopped one is on autostart', () => {
    expect(noneAfterOutage(off, facts(serves(false), silent('Stopped', true)))).toBe('main');
    // Its host's agent may tell that it runs where the fleet itself does not answer here.
    expect(noneAfterOutage(off, facts(silent('Stopped', true), silent('Running', false)))).toBe('backup');
  });

  it('is nothing where the running one starts, both are off autostart, or either is not known', () => {
    expect(noneAfterOutage(off, facts(serves(true), silent('Stopped', true)))).toBeNull();
    expect(noneAfterOutage(off, facts(serves(false), silent('Stopped', false)))).toBeNull();
    expect(noneAfterOutage(off, facts(serves(null), silent('Stopped', true)))).toBeNull();
    expect(noneAfterOutage(off, facts(serves(false), silent('Stopped', null)))).toBeNull();
    expect(noneAfterOutage(off, facts(silent('Unreachable', false), silent('Stopped', true)))).toBeNull();
    expect(noneAfterOutage(off, facts(silent('Stopped', false), silent('Stopped', true)))).toBeNull();
  });

  it('is nothing for a pair with failover on, whose other fleet comes up after a while', () => {
    expect(noneAfterOutage({ ...off, settings: ON }, facts(serves(false), silent('Stopped', true)))).toBeNull();
  });
});

describe('outOfReach', () => {
  it('is a host whose agent carries out no ordinary stop', () => {
    expect(outOfReach(silent('Unreachable'))).toBe(true);
    // The fleet may still answer at its own address while the agent of its host does not.
    expect(outOfReach(runs('serving', ON, 'Unreachable'))).toBe(true);
    expect(outOfReach(silent('Unresponsive'))).toBe(true);
    for (const install of ['Running', 'Stopped', 'CrashLoop', 'Unknown', null]) expect(outOfReach(silent(install))).toBe(false);
  });
});

describe('leaseOf', () => {
  it('takes whole seconds the server takes', () => {
    const range = { min_lease_ttl_secs: 5, max_lease_ttl_secs: 300 };
    expect(leaseOf(' 15 ', range)).toBe(15);
    for (const text of ['', '4', '301', '7.5', 'ten']) expect(leaseOf(text, range), text).toBeNull();
  });
});

describe('otherFleetOf', () => {
  const refusal = (reason_code: string, reason_params: unknown) => new ApiError(409, 'x', { reason_code, reason_params });

  const params = { host: 'fleet-1a', other: 'fleet-1b', other_install: 'b', former: 'false', confirmable: 'false' };
  const fleet = { host: 'fleet-1b', installId: 'b', startHost: 'fleet-1a', former: false, records: null, saysStopped: false };

  it('has a running fleet stopped, and asks no stop of one nobody can speak for', () => {
    expect(otherFleetOf(refusal('fleet_pair.other_running', params))).toEqual({ ...fleet, remedy: 'stop' });
    expect(otherFleetOf(refusal('fleet_pair.other_unknown', params))).toEqual({ ...fleet, remedy: 'unheard' });
    // One only heard of by its agent's report cannot be stopped from here either.
    const reported = { ...params, by_report: 'true' };
    expect(otherFleetOf(refusal('fleet_pair.other_running', reported))).toEqual({ ...fleet, remedy: 'answer' });
    // A server that says neither takes no word.
    const old = { host: 'fleet-1a', other: 'fleet-1b', other_install: 'b' };
    expect(otherFleetOf(refusal('fleet_pair.other_unknown', old))).toEqual({ ...fleet, remedy: 'unheard' });
  });

  it("offers a person's word only where the server takes it", () => {
    const word = { ...params, former: 'true', confirmable: 'true' };
    expect(otherFleetOf(refusal('fleet_pair.other_unknown', word))).toEqual({ ...fleet, former: true, remedy: 'confirm' });
    expect(otherFleetOf(refusal('fleet_pair.other_running', word))?.remedy).toBe('stop');
  });

  it('tells a start that takes over, and whether the other one is known to be stopped', () => {
    const word = { ...params, confirmable: 'true', takes_over: 'true' };
    const over = { ...fleet, remedy: 'confirm', records: 'other' };
    expect(otherFleetOf(refusal('fleet_pair.other_unknown', word))).toEqual(over);
    expect(otherFleetOf(refusal('fleet_pair.takes_over', word))).toEqual({ ...over, saysStopped: true });
    // Nobody knows which of the two has the last records; asked of two that are no pair any more as well.
    const unknown = { ...word, last_records: 'unknown', former: 'true' };
    expect(otherFleetOf(refusal('fleet_pair.other_unknown', unknown))).toEqual({ ...over, records: 'unknown', former: true });
    expect(otherFleetOf(refusal('fleet_pair.takes_over', { ...word, last_records: 'other' }))?.records).toBe('other');
    // They are here: nothing would be missing.
    const here = { ...params, confirmable: 'true', takes_over: 'false', last_records: 'here' };
    expect(otherFleetOf(refusal('fleet_pair.other_unknown', here))?.records).toBeNull();
  });

  it('has no way on from here for a fleet whose partner holds the last records', () => {
    expect(otherFleetOf(refusal('fleet_pair.other_held_last', params))).toBeNull();
  });

  it('is nothing for any other failure', () => {
    expect(otherFleetOf(refusal('fleet_pair.under_way', {}))).toBeNull();
    expect(otherFleetOf(refusal('fleet_pair.other_running', undefined))).toBeNull();
    expect(otherFleetOf(new Error('x'))).toBeNull();
    expect(otherFleetOf(null)).toBeNull();
  });
});

describe('pairedFleetOf', () => {
  const paired: PairedFleet[] = [
    { installId: 'a', packageId: 'fleet', host: 'FLEET-1A', awaits: true },
    { installId: 'b', packageId: 'fleet', host: 'fleet-1b', awaits: false },
  ];

  it('is the row itself, or on an agent the fleet of the package picked', () => {
    expect(pairedFleetOf(paired, { id: 'b', host_name: 'fleet-1b', agent_id: null }, 'fleet')?.installId).toBe('b');
    expect(pairedFleetOf(paired, { id: 'z', host_name: 'fleet-1b', agent_id: null }, 'fleet')).toBeNull();
    const agent = { id: 'agent', host_name: 'fleet-1a', agent_id: 'agent-1' };
    expect(pairedFleetOf(paired, agent, 'fleet')?.installId).toBe('a');
    expect(pairedFleetOf(paired, agent, 'other')).toBeNull();
    expect(pairedFleetOf(paired, agent, '')).toBeNull();
  });
});
