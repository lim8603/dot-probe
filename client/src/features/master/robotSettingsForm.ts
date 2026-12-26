import {
  REFUSAL_REASONS,
  SETTING_PATHS,
  type ModelSettings,
  type NamedRefusal,
  type RobotModelSettings,
  type SettingPath,
  type SettingRefusalReason,
} from './robotSettingsTypes';

/** The choices of a value that is not a number, as the draft holds them; empty = the robot's file. */
export const CHECK_CHOICES = ['yes', 'no'] as const;
export const LEAVE_CHOICES = ['at_once', 'within'] as const;

export interface RobotSettingField {
  path: SettingPath;
  kind: 'number' | 'check' | 'leave';
  unit?: 'seconds' | 'mm' | 'degrees' | 'charges';
  /** How many of the contract's unit one shown unit is. */
  per: number;
  /** What a robot does where neither the model nor its file says it: no check is made. */
  uncheckedWithout?: boolean;
}

export type RobotSettingGroup = 'startWarning' | 'afterCharge' | 'dockAndTransfer' | 'startAndReset';

/** One degree in microradians. */
const DEGREE_URAD = (Math.PI / 180) * 1e6;

/** The settings the model card shows, in screen order. The rest it keeps as they are stored. */
export const SETTING_GROUPS: readonly { group: RobotSettingGroup; fields: readonly RobotSettingField[] }[] = [
  {
    group: 'startWarning',
    fields: [
      { path: 'start_warning.standstill_ms', kind: 'number', unit: 'seconds', per: 1000 },
      { path: 'start_warning.warning_ms', kind: 'number', unit: 'seconds', per: 1000 },
    ],
  },
  {
    group: 'afterCharge',
    fields: [
      { path: 'after_charge.contactor', kind: 'check', per: 1 },
      { path: 'after_charge.every_charges', kind: 'number', unit: 'charges', per: 1 },
    ],
  },
  {
    group: 'dockAndTransfer',
    fields: [
      { path: 'docking.position_um', kind: 'number', unit: 'mm', per: 1000, uncheckedWithout: true },
      { path: 'docking.heading_urad', kind: 'number', unit: 'degrees', per: DEGREE_URAD, uncheckedWithout: true },
      { path: 'fork.leave', kind: 'leave', per: 1 },
      { path: 'fork.leave.within_mm', kind: 'number', unit: 'mm', per: 1 },
      { path: 'fork.wait_ms', kind: 'number', unit: 'seconds', per: 1000 },
    ],
  },
  {
    group: 'startAndReset',
    fields: [
      { path: 'start_up.first_pose_timeout_ms', kind: 'number', unit: 'seconds', per: 1000 },
      { path: 'panel.long_press_ms', kind: 'number', unit: 'seconds', per: 1000 },
    ],
  },
];

export const SETTING_FIELDS: readonly RobotSettingField[] = SETTING_GROUPS.flatMap((g) => g.fields);

type Node = Record<string, unknown>;
const asNode = (value: unknown): Node | null =>
  value !== null && typeof value === 'object' && !Array.isArray(value) ? (value as Node) : null;

/** The value stored at a path; `null` where the settings do not say it. */
function at(settings: ModelSettings | null | undefined, path: string): unknown {
  let node: unknown = settings;
  for (const part of path.split('.')) node = asNode(node)?.[part];
  return node ?? null;
}

/** A value as the draft and the screen hold it: a number in its shown unit, or a choice; empty = not set. */
export function textAt(settings: ModelSettings | null | undefined, field: RobotSettingField): string {
  const value = at(settings, field.path);
  if (value === null) return '';
  switch (field.kind) {
    case 'check':
      return value === true ? 'yes' : 'no';
    case 'leave':
      return value === 'at_once' ? 'at_once' : 'within';
    case 'number':
      return typeof value === 'number' ? String(Math.round((value / field.per) * 100) / 100) : '';
  }
}

/** What was typed, by path. */
export type RobotSettingsDraft = Partial<Record<SettingPath, string>>;

export function draftOf(settings: ModelSettings): RobotSettingsDraft {
  return Object.fromEntries(SETTING_FIELDS.map((f) => [f.path, textAt(settings, f)]));
}

/** Whether a field stands under what is chosen beside it: the height left, only where it is waited for. */
export function fieldShown(field: RobotSettingField, leave: string | undefined): boolean {
  return field.path !== 'fork.leave.within_mm' || leave === 'within';
}

/** What is wrong with one field. */
export type SettingProblem =
  | { kind: 'range'; min: number; max: number }
  /** The other of its pair is set and it is not. */
  | { kind: 'pair' }
  /** The server refused it. */
  | { kind: 'refused'; reason: SettingRefusalReason };
export type SettingProblems = Partial<Record<SettingPath, SettingProblem>>;

/** A field's range in its shown unit, rounded inward so that both ends said are ones the server takes. */
export function shownRange(field: RobotSettingField, limits: RobotModelSettings['limits']) {
  const limit = limits.find((l) => l.path === field.path);
  if (!limit) return null;
  const tenth = (value: number, round: (v: number) => number) => round(Number((value / field.per) * 10)) / 10;
  return { min: tenth(limit.min, Math.ceil), max: tenth(limit.max, Math.floor) };
}

/** The docking tolerance is set whole: each of its two values, and the other. */
const DOCKING_PAIR: readonly (readonly [SettingPath, SettingPath])[] = [
  ['docking.position_um', 'docking.heading_urad'],
  ['docking.heading_urad', 'docking.position_um'],
];

/** Sets or, with `undefined`, takes out the value at a `group.value` path. */
function put(settings: Node, path: string, value: unknown) {
  const [group, name] = path.split('.');
  const next = { ...asNode(settings[group]) };
  if (value === undefined) delete next[name];
  else next[name] = value;
  settings[group] = next;
}

/**
 * The settings to save and what holds the save.
 *
 * Saving replaces them all, so it starts from those stored: a value this card does not show, or one
 * left as it was, goes back as it is, not as the screen rounded it.
 */
export function settingsToSave(
  stored: ModelSettings,
  draft: RobotSettingsDraft,
  limits: RobotModelSettings['limits'],
): { settings: ModelSettings; problems: SettingProblems; changed: boolean } {
  const settings: Node = { ...stored };
  const problems: SettingProblems = {};
  let changed = false;
  const text = (path: SettingPath) => (draft[path] ?? '').trim();
  const number = (field: RobotSettingField): number | null => {
    const limit = limits.find((l) => l.path === field.path);
    const value = Math.round(Number(text(field.path)) * field.per);
    if (text(field.path) !== '' && Number.isFinite(value) && (!limit || (value >= limit.min && value <= limit.max))) {
      if (field.unit !== 'charges' || Number.isInteger(Number(text(field.path)))) return value;
    }
    problems[field.path] = { kind: 'range', ...(shownRange(field, limits) ?? { min: 0, max: Infinity }) };
    return null;
  };
  for (const field of SETTING_FIELDS) {
    // The height left is part of the choice above it.
    if (field.path === 'fork.leave.within_mm') continue;
    const typed = text(field.path);
    const within = SETTING_FIELDS.find((f) => f.path === 'fork.leave.within_mm')!;
    const same =
      typed === textAt(stored, field) &&
      (field.kind !== 'leave' || typed !== 'within' || text(within.path) === textAt(stored, within));
    if (same) continue;
    changed = true;
    if (typed === '') {
      put(settings, field.path, undefined);
    } else if (field.kind === 'check') {
      put(settings, field.path, typed === 'yes');
    } else if (field.kind === 'leave') {
      const mm = typed === 'within' ? number(within) : null;
      if (typed === 'at_once') put(settings, field.path, 'at_once');
      else if (mm !== null) put(settings, field.path, { within_mm: mm });
    } else {
      const value = number(field);
      if (value !== null) put(settings, field.path, value);
    }
  }
  for (const [one, other] of DOCKING_PAIR) {
    if (text(one) === '' && text(other) !== '') problems[one] = { kind: 'pair' };
  }
  for (const [group, value] of Object.entries(settings)) {
    const node = asNode(value);
    if (value === null || (node && Object.values(node).every((v) => v === null))) delete settings[group];
  }
  return { settings, problems, changed };
}

/**
 * Where the server's refusal of a save belongs: the fields it names, and those this card does not
 * show. `null` = the error is not about the values.
 */
export function refusedFields(refused: unknown): { problems: SettingProblems; elsewhere: NamedRefusal[] } | null {
  if (!Array.isArray(refused) || refused.length === 0) return null;
  const problems: SettingProblems = {};
  const elsewhere: NamedRefusal[] = [];
  for (const refusal of refused as NamedRefusal[]) {
    const { path, reason } = refusal;
    const fields = SETTING_FIELDS.filter((f) => f.path === path || f.path.startsWith(`${path}.`));
    // The choice stands for the height under it when only the choice is on screen.
    if (fields.length === 0) elsewhere.push(refusal);
    for (const field of fields) problems[field.path] = { kind: 'refused', reason };
  }
  return { problems, elsewhere };
}

/** Key of a path's name under `robotSettings.name`; a dot would nest the group under its own name. */
export function nameKey(path: SettingPath) {
  return path.replaceAll('.', '-') as string;
}

/**
 * A path as a robot or the fleet writes it, in the closed list's words: an alarm's value carries the
 * alarm's code inside it (`alarms.MOTOR_STALL.grade`).
 */
export function readPath(written: string): { path: SettingPath; code: string | null } {
  const known = (path: string) => SETTING_PATHS.find((p) => p === path);
  const direct = known(written);
  if (direct) return { path: direct, code: null };
  const [, code, value] = /^alarms\.([^.]+)(?:\.([^.]+))?$/.exec(written) ?? [];
  const path = code ? known(value ? `alarms.codes.${value}` : 'alarms.codes') : undefined;
  return path ? { path, code } : { path: 'unknown', code: null };
}

export function knownReason(reason: string): SettingRefusalReason {
  return REFUSAL_REASONS.find((r) => r === reason) ?? 'unknown';
}
