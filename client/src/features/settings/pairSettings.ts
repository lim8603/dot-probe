import type { ApiError, components } from '../../api/types';
import type { components as fleetComponents } from '../../api/generatedFleet';
import { holderOf, sameHost, type PairSide } from './fleetPairs';

type FleetPair = components['schemas']['FleetPair'];
export type PairSettings = components['schemas']['PairSettings'];
type SwInstance = components['schemas']['SwInstance'];
type FleetRunStatus = fleetComponents['schemas']['FleetRunStatus'];
export type RunningPairSettings = fleetComponents['schemas']['RunningPairSettings'];

export const HA_MODES: readonly PairSettings['ha'][] = ['off', 'builtin', 'external'];
export const HA_DBS: readonly PairSettings['ha_db'][] = ['shared', 'replicated'];

export const SIDES: readonly PairSide[] = ['main', 'backup'];

export const otherSide = (side: PairSide): PairSide => (side === 'main' ? 'backup' : 'main');

/** What one fleet of a pair said of itself; `unknown` = it did not answer, or there was nobody to ask. */
export type FleetAnswer = { state: 'loading' } | { state: 'unknown' } | { state: 'ok'; status: FleetRunStatus };

/** What is known of one side now, beyond what the pair's row holds. */
export interface SideFacts {
  fleet: FleetAnswer;
  /** The install's state as its host's agent last told it; `null` = not read. */
  install: SwInstance['state'] | null;
  /** Whether its host starts the fleet on its own after a boot; `null` = not read. */
  autostart: boolean | null;
}

export type PairFacts = Record<PairSide, SideFacts>;

/** Whether a fleet runs on the saved settings; those a single fleet does not use are not compared. */
export function runsOn(saved: PairSettings, running: RunningPairSettings): boolean {
  if (saved.ha !== running.ha) return false;
  return saved.ha === 'off' || (saved.ha_db === running.ha_db && saved.lease_ttl_secs === running.lease_ttl_secs);
}

/** Whether a save of `draft` would change anything. */
export function sameSettings(a: PairSettings | null | undefined, b: PairSettings): boolean {
  return !!a && a.ha === b.ha && a.ha_db === b.ha_db && a.lease_ttl_secs === b.lease_ttl_secs;
}

/** The lease length typed, or `null` for one the server would refuse. */
export function leaseOf(text: string, pair: Pick<FleetPair, 'min_lease_ttl_secs' | 'max_lease_ttl_secs'>): number | null {
  const secs = Number(text.trim());
  const taken = text.trim() !== '' && Number.isInteger(secs) && secs >= pair.min_lease_ttl_secs && secs <= pair.max_lease_ttl_secs;
  return taken ? secs : null;
}

const STANDBY: ReadonlySet<FleetRunStatus['phase']> = new Set(['standby', 'standby_incompatible', 'standby_manual']);

/** Install states in which no fleet runs; the server takes the same two for stopped. */
const AT_REST: ReadonlySet<string> = new Set(['Stopped', 'CrashLoop']);

/** Install states in which an ordinary stop does not reach the fleet: no agent answers, or the fleet does not. */
const NOT_REACHED: ReadonlySet<string> = new Set(['Unreachable', 'Unresponsive']);

/**
 * Whether a step on this side's host cannot be carried out from here. Judged by the host's agent, which
 * does the work, also where the fleet itself still answers at its own address.
 */
export const outOfReach = ({ install }: SideFacts): boolean => install !== null && NOT_REACHED.has(install);

/** How a side's fleet stands, for its chip. A stopped install says so where the fleet cannot answer. */
export type SideRole = 'active' | 'standby' | 'standbyManual' | 'stopped' | 'unknown';

export function roleOf({ fleet, install }: SideFacts): SideRole {
  if (fleet.state === 'ok') {
    const { phase } = fleet.status;
    if (phase === 'standby') return 'standby';
    return STANDBY.has(phase) ? 'standbyManual' : 'active';
  }
  return install !== null && AT_REST.has(install) ? 'stopped' : 'unknown';
}

/**
 * The side that drives the robots: the one fleet that answers as active, else the one holding the
 * lease. `null` where neither tells, or both answer as active: a step that names the wrong side would
 * have a person stop the wrong fleet.
 */
export function activeSide(pair: FleetPair, facts: PairFacts): PairSide | null {
  const active = SIDES.filter((side) => roleOf(facts[side]) === 'active');
  if (active.length === 1) return active[0];
  if (active.length > 1) return null;
  const holder = holderOf(pair).side;
  return holder === 'main' || holder === 'backup' ? holder : null;
}

/**
 * The side whose host held the lease last, now or before; `null` when none did. With a database on
 * each host the last records are there, and a fleet left to run alone is started nowhere else.
 */
function lastHolder(pair: FleetPair): PairSide | null {
  const host = pair.holder_host ?? '';
  return sameHost(host, pair.main_host) ? 'main' : sameHost(host, pair.backup_host) ? 'backup' : null;
}

/** A fleet a person started in place of the pair's other one. */
export interface StartedInPlace {
  side: PairSide;
  /**
   * It was last given settings with failover on, so once that is saved the other host joins it as it
   * runs. One given failover off stops first, as both have to be installed anew.
   */
  joinable: boolean;
}

/**
 * With failover off, the fleet a person started in place of the other one, while it drives. It is not
 * to be installed on the saved settings: what it needs is the other host back as its standby. `null`
 * when there is none. See ADR-081.
 */
export function startedInPlace(pair: FleetPair, facts: PairFacts): StartedInPlace | null {
  if (pair.settings?.ha !== 'off' || !pair.alone_install_id) return null;
  const side = pair.alone_install_id === pair.main_install_id ? 'main' : pair.alone_install_id === pair.backup_install_id ? 'backup' : null;
  if (side === null || activeSide(pair, facts) !== side) return null;
  // The server goes by what the last install carried, whatever the fleet says it runs on.
  const { fleet } = facts[side];
  const has = (side === 'main' ? pair.main_sent : pair.backup_sent) ?? (fleet.state === 'ok' ? fleet.status.pair_settings : null);
  return { side, joinable: has !== null && has.ha !== 'off' };
}

/**
 * Whether a person could start the backup in place of a lost fleet once failover is off, with a
 * database on each host. Only a fleet that was installed with failover on asks for that; turning it
 * off leaves the one on the host that is stopped.
 */
export function backupMayBeStarted(pair: FleetPair): boolean {
  const on = [pair.main_sent, pair.backup_sent].filter((sent) => sent && sent.ha !== 'off');
  return on.length >= (pair.settings?.ha === 'off' ? 1 : 2);
}

/** One step of an order, with the sides it is about; `side: null` = the screen cannot tell which it is. */
export interface RolloutStep {
  kind: 'stop' | 'stopStandby' | 'install' | 'leaveStopped' | 'stopLeft' | 'startLeft';
  sides: PairSide[];
  done: boolean;
}

/**
 * How saved settings reach the two hosts.
 *
 * - `stopBoth`: the two may not run together until both have them, so both stop first.
 * - `turnOff`: only one fleet may run from then on.
 * - `goOnAlone`: the same, but the host of the fleet that drove is lost, so nothing installs anything
 *   there and nobody drives: the one left goes on once a person starts it and says the other stopped.
 * - `inTurn`: both may run on either length of lease, so one host follows the other.
 */
export interface Rollout {
  kind: 'stopBoth' | 'turnOff' | 'goOnAlone' | 'inTurn';
  steps: RolloutStep[];
}

/**
 * With failover saved as off, the side left where the other one's host is lost and nobody drives; `null`
 * when there is none. The lost one has to have run with failover on: only then does a lease nobody
 * holds say that it does not drive. See ADR-081.
 */
function leftAlone(pair: FleetPair, facts: PairFacts): PairSide | null {
  if (activeSide(pair, facts) !== null || !backupMayBeStarted(pair)) return null;
  const sent = { main: pair.main_sent, backup: pair.backup_sent };
  const lost = SIDES.filter(
    (side) =>
      facts[side].install === 'Unreachable' && facts[side].fleet.state === 'unknown' && !!sent[side] && sent[side].ha !== 'off',
  );
  if (lost.length !== 1) return null;
  const left = otherSide(lost[0]);
  const role = roleOf(facts[left]);
  return role === 'standbyManual' || role === 'stopped' ? left : null;
}

/**
 * The one order that brings the saved settings to both hosts, or `null` when they are there.
 *
 * What a host was on is what its fleet says it runs on, else what its last install carried. Not
 * known counts as other settings, as the server takes it: it then asks for the other fleet to be
 * stopped.
 */
export function rolloutOf(pair: FleetPair, facts: PairFacts): Rollout | null {
  const saved = pair.settings;
  if (!saved) return null;
  const awaits: Record<PairSide, boolean> = { main: pair.main_awaits_install, backup: pair.backup_awaits_install };
  const waiting = SIDES.filter((side) => awaits[side]);
  if (waiting.length === 0) return null;
  const stopped = (side: PairSide) => roleOf(facts[side]) === 'stopped';
  const active = activeSide(pair, facts);

  if (saved.ha === 'off') {
    const left = leftAlone(pair, facts);
    if (left !== null) {
      return {
        kind: 'goOnAlone',
        steps: [
          { kind: 'stopLeft', sides: [left], done: stopped(left) },
          { kind: 'startLeft', sides: [left], done: false },
        ],
      };
    }
    // With both stopped the one that drove last goes on alone, and the main where none did. On one
    // shared database the records are the same for both, so the one that has the settings comes first.
    const ready = SIDES.filter((side) => !awaits[side]);
    const last = lastHolder(pair) ?? ready[0] ?? 'main';
    const either = saved.ha_db === 'shared' ? (ready[0] ?? last) : last;
    const keeps = active ?? (stopped('main') && stopped('backup') ? either : null);
    if (keeps === null) {
      return {
        kind: 'turnOff',
        steps: [
          { kind: 'stopStandby', sides: [], done: false },
          { kind: 'install', sides: [], done: false },
          { kind: 'leaveStopped', sides: [], done: false },
        ],
      };
    }
    const rests = otherSide(keeps);
    // The host left stopped never takes the settings, so it does not hold the order open.
    if (!awaits[keeps] && stopped(rests)) return null;
    return {
      kind: 'turnOff',
      steps: [
        { kind: 'stopStandby', sides: [rests], done: stopped(rests) },
        { kind: 'install', sides: [keeps], done: !awaits[keeps] },
        { kind: 'leaveStopped', sides: [rests], done: false },
      ],
    };
  }

  const before = (side: PairSide): PairSettings | RunningPairSettings | null => {
    const { fleet } = facts[side];
    if (fleet.state === 'ok') return fleet.status.pair_settings;
    return (side === 'main' ? pair.main_sent : pair.backup_sent) ?? null;
  };
  const together = waiting.every((side) => {
    const was = before(side);
    return was !== null && was.ha !== 'off' && was.ha_db === saved.ha_db;
  });
  // The standby first, so the fleet that drives is touched last.
  const order: PairSide[] = active === 'backup' ? ['main', 'backup'] : active === 'main' ? ['backup', 'main'] : ['main', 'backup'];
  const installs = (sides: PairSide[]): RolloutStep[] =>
    sides.map((side) => ({ kind: 'install', sides: [side], done: !awaits[side] }));
  if (together) return { kind: 'inTurn', steps: installs(order) };
  // With a database each the one that drove last drives again first: the other only waits for it.
  const first: PairSide = saved.ha_db === 'replicated' && lastHolder(pair) === 'backup' ? 'backup' : 'main';
  return {
    kind: 'stopBoth',
    steps: [
      { kind: 'stop', sides: order, done: waiting.every(stopped) },
      // The host that has them already comes first, whichever it was.
      ...installs(waiting.length === 1 ? [otherSide(waiting[0]), waiting[0]] : [first, otherSide(first)]),
    ],
  };
}

/**
 * With failover off, the running fleet that leaves none after an outage: its host does not start it,
 * and the stopped one, though on autostart, waits for a person as it was not the last to run. Both on
 * autostart is fine, as they never run side by side; both off is a person's choice. `null` when
 * there is none. See ADR-081.
 */
export function noneAfterOutage(pair: FleetPair, facts: PairFacts): PairSide | null {
  if (pair.settings?.ha !== 'off') return null;
  const runs = ({ fleet, install }: SideFacts) => fleet.state === 'ok' || install === 'Running';
  const side = SIDES.find((s) => runs(facts[s]) && roleOf(facts[otherSide(s)]) === 'stopped');
  return side && facts[side].autostart === false && facts[otherSide(side)].autostart === true ? side : null;
}

/** Sides that were sent the saved settings and run on others. */
export function ignoredBy(pair: FleetPair, facts: PairFacts): PairSide[] {
  const saved = pair.settings;
  if (!saved) return [];
  return SIDES.filter((side) => {
    const { fleet } = facts[side];
    const awaits = side === 'main' ? pair.main_awaits_install : pair.backup_awaits_install;
    return !awaits && fleet.state === 'ok' && !runsOn(saved, fleet.status.pair_settings);
  });
}

/** Whether both fleets answer and run on the saved settings, the one thing "applied" may be said for. */
export function runsAsSaved(pair: FleetPair, facts: PairFacts): boolean {
  const saved = pair.settings;
  if (!saved) return false;
  const on = SIDES.filter((side) => {
    const { fleet } = facts[side];
    return fleet.state === 'ok' && runsOn(saved, fleet.status.pair_settings);
  });
  // Turned off, one fleet runs and the other is left stopped: two of them running alone is a fault.
  if (saved.ha === 'off') return on.length === 1 && roleOf(facts[otherSide(on[0])]) === 'stopped';
  return on.length === 2;
}

/** A fleet of a pair, by its host and its install. */
export interface OtherFleet {
  host: string;
  installId: string;
}

/** The fleet that an install or a start was refused for, and what lets that go on. */
export interface OtherFleetRefusal extends OtherFleet {
  /** Host of the fleet that was to start. */
  startHost: string;
  /** The two are no pair any more. */
  former: boolean;
  /**
   * - `stop`: it runs, and is stopped from here.
   * - `confirm`: nobody can speak for it, and the server takes the word of a person who saw it stopped.
   * - `answer`: its agent reported it to run and does not answer from here, so a stop would not reach it
   *   either; the words of the refusal say what to do at its host.
   * - `unheard`: nobody can speak for it, and the server takes no word. It takes one for a start once
   *   failover is saved as off.
   */
  remedy: 'stop' | 'confirm' | 'answer' | 'unheard';
  /**
   * Where the start would go on in place of the other one: whether that host holds the last records, or
   * nobody knows which of the two does. `null` where the last records are here.
   */
  records: 'other' | 'unknown' | null;
  /** Its agent answers, and says that it is stopped. */
  saysStopped: boolean;
}

/** The refusals that name the pair's other fleet and have a way on from here. */
const ABOUT_THE_OTHER: ReadonlySet<unknown> = new Set([
  'fleet_pair.other_running',
  'fleet_pair.other_unknown',
  'fleet_pair.takes_over',
]);

/** Reads {@link OtherFleetRefusal} from a refusal; `null` for any other failure. */
export function otherFleetOf(error: unknown): OtherFleetRefusal | null {
  const problem = (error as Partial<ApiError> | null)?.problem;
  if (!problem || !ABOUT_THE_OTHER.has(problem.reason_code)) return null;
  const { host, other, other_install, former, confirmable, by_report, takes_over, last_records } = (problem.reason_params ?? {}) as Record<
    string,
    unknown
  >;
  if (typeof host !== 'string' || typeof other !== 'string' || typeof other_install !== 'string') return null;
  const running = problem.reason_code === 'fleet_pair.other_running';
  const reached = by_report !== 'true';
  return {
    host: other,
    installId: other_install,
    startHost: host,
    former: former === 'true',
    remedy: running ? (reached ? 'stop' : 'answer') : confirmable === 'true' ? 'confirm' : 'unheard',
    records: takes_over !== 'true' ? null : last_records === 'unknown' ? 'unknown' : 'other',
    saysStopped: problem.reason_code === 'fleet_pair.takes_over',
  };
}
