/**
 * The fleet installs a solution runs on: the choice as the form holds it, the rules the server
 * keeps, and a server refusal placed on the field it concerns. See ADR-082.
 *
 * Kept apart from `FleetInstallFields.tsx` for react-refresh/only-export-components.
 */
import { useEffect, useState } from 'react';
import type { useTranslation } from 'react-i18next';

import { apiClient } from '../../api/client';
import { fetchAllPages } from '../../api/pages';
import { type components } from '../../api/types';
import { simulatorLabel, type SwInstanceRow } from './runMode';
import { compareNames } from '../../lib/nameOrder';

type FleetPair = components['schemas']['FleetPair'];
type Solution = components['schemas']['Solution'];
type SolutionRow = components['schemas']['SolutionRow'];
type SolutionT = ReturnType<typeof useTranslation<'solution'>>['t'];

/** Which of the two combos. */
export type FleetSlot = 'first' | 'second';

/**
 * The form's value. With redundancy on the two combos stay where the user put them and a radio
 * marks the main, so changing the main does not move an install from one combo to the other.
 */
export interface FleetChoice {
  redundant: boolean;
  first: string;
  second: string;
  main: FleetSlot;
}

export const DEFAULT_FLEET: FleetChoice = { redundant: false, first: '', second: '', main: 'first' };

/** The choice a saved solution holds: its main in the first combo, its backup in the second. */
export function choiceOf(solution: {
  fleet_sw_instance_id?: string | null;
  fleet_backup_sw_instance_id?: string | null;
}): FleetChoice {
  const backup = solution.fleet_backup_sw_instance_id ?? '';
  return {
    redundant: backup !== '',
    first: solution.fleet_sw_instance_id ?? '',
    second: backup,
    main: 'first',
  };
}

/** The two request fields. Both are always sent: `PUT /solutions/{id}/fleet` clears one left out. */
export function fleetBody(choice: FleetChoice): {
  fleet_sw_instance_id: string | null;
  fleet_backup_sw_instance_id: string | null;
} {
  if (!choice.redundant) {
    return { fleet_sw_instance_id: choice.first || null, fleet_backup_sw_instance_id: null };
  }
  const [main, backup] =
    choice.main === 'first' ? [choice.first, choice.second] : [choice.second, choice.first];
  return { fleet_sw_instance_id: main || null, fleet_backup_sw_instance_id: backup || null };
}

/** Turning redundancy on or off: the second combo starts empty, the first stays the main. */
export function toggledRedundancy(choice: FleetChoice): FleetChoice {
  return { ...choice, redundant: !choice.redundant, second: '', main: 'first' };
}

/** A pair an install belongs to, as the rules read it. */
export interface PairMembership {
  pair: string;
  isMain: boolean;
  partner: string;
  /** A solution that names the pair; empty when none does and a fleet still holds its lease. */
  solution: string;
  /** Only the solution being edited names it: its own redundancy may be turned off or changed. */
  mine: boolean;
}

/** A live solution whose installs are its background's live fleet. */
export interface LiveOwner {
  solution: string;
  background: string;
}

/** Who uses each install, from the pair records and the solution list. */
export interface FleetUsage {
  pairOf: Map<string, PairMembership>;
  /** Installs another solution runs on without redundancy, with that solution's name. */
  aloneBy: Map<string, string>;
  /** Installs another live solution names: no other solution may choose them. */
  liveBy: Map<string, LiveOwner>;
}

/**
 * Indexes who uses which install. `self` is the solution being edited (none when creating). A
 * retired solution's installs stay on its record and bind nothing, as on the server.
 */
export function fleetUsage(pairs: FleetPair[], everyone: SolutionRow[], self: string | null): FleetUsage {
  const solutions = everyone.filter((s) => s.lifecycle !== 'retired');
  const pairOf = new Map<string, PairMembership>();
  for (const pair of pairs) {
    const main = pair.main_install_id;
    const backup = pair.backup_install_id;
    if (!main || !backup) continue;
    const naming = solutions
      .filter((s) => {
        const both = [s.fleet_sw_instance_id, s.fleet_backup_sw_instance_id];
        return both.includes(main) && both.includes(backup);
      })
      .sort((a, b) => compareNames(a.name, b.name));
    const others = naming.filter((s) => s.id !== self);
    const mine = naming.length > 0 && others.length === 0 && !pair.held;
    const solution = (others[0] ?? naming[0])?.name ?? '';
    pairOf.set(main, { pair: pair.name, isMain: true, partner: backup, solution, mine });
    pairOf.set(backup, { pair: pair.name, isMain: false, partner: main, solution, mine });
  }
  const aloneBy = new Map<string, string>();
  for (const s of [...solutions].sort((a, b) => compareNames(a.name, b.name))) {
    const install = s.fleet_sw_instance_id;
    if (s.id === self || !install || s.fleet_backup_sw_instance_id) continue;
    if (!aloneBy.has(install)) aloneBy.set(install, s.name);
  }
  const liveBy = new Map<string, LiveOwner>();
  for (const s of solutions) {
    if (s.id === self || s.lifecycle !== 'live') continue;
    for (const install of [s.fleet_sw_instance_id, s.fleet_backup_sw_instance_id]) {
      if (install) liveBy.set(install, { solution: s.name, background: s.map_name });
    }
  }
  return { pairOf, aloneBy, liveBy };
}

/**
 * One broken rule: the server's refusal code and the values its sentence needs. A code the
 * server has no refusal for (`fleet_same_install`) is the screen's own.
 */
export interface FleetProblem {
  code: string;
  params: Record<string, string>;
}

/** Problems by place: a combo, or the main radio line. */
export interface FleetProblems {
  first?: FleetProblem;
  second?: FleetProblem;
  main?: FleetProblem;
  /** Redundancy on with a combo still empty. */
  missing: boolean;
}

export function hasProblems(problems: FleetProblems): boolean {
  return problems.missing || !!(problems.first || problems.second || problems.main);
}

const role = (member: PairMembership) => (member.isMain ? 'main' : 'backup');

/**
 * The rules the server keeps on a save (ADR-082), checked before the press so the field says
 * what is wrong before the server does. The server stays the judge: a pair's lease it does not
 * list here, or a race with another save, still comes back as a refusal and lands on the same
 * field ([`problemsFromRefusal`]). `mainRequired` is a live solution's: it keeps a main install
 * (ADR-082).
 */
export function fleetProblems(
  choice: FleetChoice,
  usage: FleetUsage,
  installs: SwInstanceRow[],
  mainRequired = false,
): FleetProblems {
  const problems: FleetProblems = { missing: false };
  const { first, second } = choice;
  if (mainRequired && !choice.redundant && !first) {
    problems.first = { code: 'fleet_missing', params: {} };
    return problems;
  }
  const chosen: [FleetSlot, string][] = choice.redundant
    ? [
        ['first', first],
        ['second', second],
      ]
    : [['first', first]];
  for (const [slot, install] of chosen) {
    const owner = install ? usage.liveBy.get(install) : undefined;
    if (owner) problems[slot] = { code: 'fleet_live_reserved', params: { ...owner } };
  }
  if (problems.first || problems.second) return problems;
  if (!choice.redundant) {
    const member = first ? usage.pairOf.get(first) : undefined;
    if (member && !member.mine) {
      problems.first = {
        code: 'fleet_in_pair_alone',
        params: { role: role(member), solution: member.solution, pair: member.pair },
      };
    }
    return problems;
  }
  if (!first || !second) {
    problems.missing = true;
    return problems;
  }
  if (first === second) {
    problems.second = { code: 'fleet_same_install', params: {} };
    return problems;
  }
  const host = (id: string) => installs.find((row) => row.id === id)?.host_name ?? '';
  if (host(first) && host(first).toLowerCase() === host(second).toLowerCase()) {
    problems.second = { code: 'fleet_same_host', params: { host: host(first) } };
    return problems;
  }
  const slots: [FleetSlot, string, string][] = [
    ['first', first, second],
    ['second', second, first],
  ];
  for (const [slot, install, other] of slots) {
    const member = usage.pairOf.get(install);
    if (member && member.partner !== other) {
      problems[slot] = {
        code: 'fleet_in_other_pair',
        params: { role: role(member), solution: member.solution, pair: member.pair },
      };
    } else if (!member && usage.aloneBy.has(install)) {
      problems[slot] = { code: 'fleet_used_alone', params: { solution: usage.aloneBy.get(install) ?? '' } };
    }
  }
  const member = usage.pairOf.get(first);
  if (!problems.first && !problems.second && member?.partner === second) {
    const pairMain = member.isMain ? first : second;
    const chosen = choice.main === 'first' ? first : second;
    if (chosen !== pairMain) {
      problems.main = { code: 'fleet_pair_main', params: { install: pairMain } };
    }
  }
  return problems;
}

/**
 * A server refusal of the fleet choice, placed on the field it concerns (`reason_params.field`
 * names `main` or `backup`); `null` for any other error.
 */
export function problemsFromRefusal(choice: FleetChoice, error: unknown): FleetProblems | null {
  if (!isChoiceRefusal(error)) return null;
  const problem = (error as { problem: Record<string, unknown> }).problem;
  const code = problem.reason_code as string;
  const params = { ...((problem?.reason_params ?? {}) as Record<string, string>) };
  const found: FleetProblem = { code, params };
  if (code === 'fleet_pair_main') return { missing: false, main: found };
  const mainSlot = choice.main;
  const backupSlot: FleetSlot = mainSlot === 'first' ? 'second' : 'first';
  const slot = !choice.redundant || params.field !== 'backup' ? mainSlot : backupSlot;
  return { missing: false, [slot]: found };
}

/** What the fleet combos read: every install, the pair records and the solutions. */
export interface FleetChoiceData {
  installs: SwInstanceRow[];
  pairs: FleetPair[];
  solutions: SolutionRow[];
  loading: boolean;
}

/** Loads what [`fleetUsage`] needs; a failed read leaves the rules to the server. */
export function useFleetChoiceData(open: boolean): FleetChoiceData {
  const [data, setData] = useState<FleetChoiceData>({
    installs: [],
    pairs: [],
    solutions: [],
    loading: true,
  });
  useEffect(() => {
    if (!open) return;
    let cancelled = false;
    void Promise.all([
      fetchAllPages<SwInstanceRow>('/sw-instances', { sort: 'host_name:asc' }).catch(() => []),
      apiClient.get<FleetPair[]>('/fleet-pairs').catch(() => []),
      fetchAllPages<SolutionRow>('/solutions').catch(() => []),
    ]).then(([installs, pairs, solutions]) => {
      if (!cancelled) setData({ installs, pairs, solutions, loading: false });
    });
    return () => {
      cancelled = true;
    };
  }, [open]);
  return data;
}

/** The label of install `id`, or a shortened id while the list is not loaded. */
export function installLabel(id: string, data: Pick<FleetChoiceData, 'installs'>): string {
  const row = data.installs.find((r) => r.id === id);
  return row ? simulatorLabel(row) : id.slice(0, 8);
}

/** The header attribute: "redundant · main X", the one install, or the server's fleet address. */
export function fleetSummary(t: SolutionT, solution: Solution, data: Pick<FleetChoiceData, 'installs'>): string {
  const main = solution.fleet_sw_instance_id;
  if (!main) return t('solutions.fleet.mode.default');
  const label = installLabel(main, data);
  return solution.fleet_backup_sw_instance_id ? t('solutions.fleet.summaryRedundant', { main: label }) : label;
}

/** Whether `error` is a refusal of the fleet choice itself, which the dialog's fields show. */
export function isChoiceRefusal(error: unknown): boolean {
  const code = (error as { problem?: Record<string, unknown> } | null)?.problem?.reason_code;
  // The choice's own refusals are undotted; a dotted `fleet_pair.…` code is worded as any error.
  return typeof code === 'string' && /^fleet_[a-z_]+$/.test(code) && code !== 'fleet_serving';
}

/**
 * The sentence for a start refused over its fleet: another solution runs on it (`fleet_serving`),
 * it is another background's live fleet (`fleet_live_reserved`), or a live solution names no main
 * install (`fleet_missing`); `null` for any other error.
 */
export function servingText(t: SolutionT, error: unknown, data: Pick<FleetChoiceData, 'installs'>): string | null {
  const problem = (error as { problem?: Record<string, unknown> } | null)?.problem;
  const params = (problem?.reason_params ?? {}) as Record<string, string>;
  if (problem?.reason_code === 'fleet_missing') return t('solutions.fleet.refusal.fleet_missing');
  if (problem?.reason_code === 'fleet_live_reserved') {
    return t('solutions.fleet.refusal.fleet_live_reserved', {
      solution: params.solution ?? '',
      background: params.background ?? '',
    });
  }
  if (problem?.reason_code !== 'fleet_serving') return null;
  const values = { solution: params.solution ?? '', install: params.install ? installLabel(params.install, data) : '' };
  if (params.stopping === 'true') return t('solutions.fleet.refusal.fleet_serving_stopping', values);
  if (!params.install) return t('solutions.fleet.refusal.fleet_serving_default', values);
  return t('solutions.fleet.refusal.fleet_serving', values);
}

/** Where a live solution's fleet came from, read off its latest promotion record. */
export type FleetOrigin =
  /** `from` is the displaced solution's id. */
  | { kind: 'inherited'; from: string; at: string }
  | { kind: 'first'; at: string }
  | { kind: 'default'; at: string };

/**
 * The fleet origin from a solution's history: the newest `solution.promote` entry says whether
 * the promotion displaced a live solution (its fleet carried over), was the background's first
 * (the draft's choice became the live fleet), or chose no fleet, which only a promotion made
 * before a live solution needed one could; `null` without a promotion record.
 *
 * "Newest" is the largest record id, the order the records were written in: `created_at` is the
 * database's wall clock, which can step back, and a rollback written after it would then read as
 * the older promotion.
 */
export function fleetOriginOf(
  entries: readonly { id: number; action: string; created_at: string; detail?: unknown }[],
): FleetOrigin | null {
  const promoted = entries
    .filter((e) => e.action === 'solution.promote')
    .reduce<(typeof entries)[number] | null>((newest, e) => (!newest || e.id > newest.id ? e : newest), null);
  if (!promoted) return null;
  const detail = (promoted.detail ?? {}) as { displaced?: string | null; fleet?: { main?: string | null } };
  if (!detail.fleet?.main) return { kind: 'default', at: promoted.created_at };
  if (detail.displaced) return { kind: 'inherited', from: detail.displaced, at: promoted.created_at };
  return { kind: 'first', at: promoted.created_at };
}
