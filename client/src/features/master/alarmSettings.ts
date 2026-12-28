import type { components } from '../../api/generated';
import type { ModelSettings, RobotModelSettings } from './robotSettingsTypes';

type Schemas = components['schemas'];
export type RobotAlarm = Schemas['RobotAlarm'];
export type AlarmChoice = Schemas['AlarmChoice'];
export type AlarmGrade = Schemas['AlarmGrade'];
type AlarmStop = Schemas['AlarmStop'];

/** What the model sets of one alarm; a value left out is the robot's own. */
export interface AlarmSet {
  code: string;
  grade?: AlarmGrade | null;
  debounce_ms?: number | null;
  stop?: AlarmStop | null;
  resume_hold_ms?: number | null;
  slow_permille?: number | null;
  blocks_work?: boolean | null;
}

export function alarmsSet(settings: ModelSettings | null | undefined): AlarmSet[] {
  return (settings?.alarms?.codes ?? []).filter((set): set is AlarmSet => typeof set.code === 'string');
}

/**
 * The steps of one signal exchange have an alarm each, sixteen to an exchange, which nobody tells
 * apart when choosing a grade: they are listed and set as one.
 */
const STEP_CODE = /^(PIO_TIMEOUT_[A-Z]+)_\d\d$/;

/** One line of the list a person picks from: an alarm, or the steps of one exchange. */
export interface AlarmEntry {
  key: string;
  codes: string[];
  /** What may be set, the same for all of `codes`. */
  alarm: RobotAlarm;
}

const rulesOf = (alarm: RobotAlarm) => JSON.stringify({ ...alarm, code: '' });

/** The catalog as a person picks from it, in its order. Steps whose rules differ stay apart. */
export function alarmEntries(catalog: readonly RobotAlarm[]): AlarmEntry[] {
  const steps = new Map<string, RobotAlarm[]>();
  for (const alarm of catalog) {
    const family = STEP_CODE.exec(alarm.code)?.[1];
    if (family) steps.set(family, [...(steps.get(family) ?? []), alarm]);
  }
  const entries: AlarmEntry[] = [];
  for (const alarm of catalog) {
    const family = STEP_CODE.exec(alarm.code)?.[1];
    const all = family ? steps.get(family)! : [alarm];
    if (family && all.every((step) => rulesOf(step) === rulesOf(alarm))) {
      if (alarm === all[0]) entries.push({ key: family, codes: all.map((step) => step.code), alarm });
    } else {
      entries.push({ key: alarm.code, codes: [alarm.code], alarm });
    }
  }
  return entries;
}

/** One line of the table: what is set, of one alarm or of all the steps of an exchange alike. */
export interface AlarmRow {
  key: string;
  codes: string[];
  set: AlarmSet;
  /** `null` for a code the catalog does not hold, or before it is read. */
  alarm: RobotAlarm | null;
}

const VALUE_KEYS = ['grade', 'debounce_ms', 'stop', 'resume_hold_ms', 'slow_permille', 'blocks_work'] as const;

/** Whether two alarms are set alike, whatever their codes. */
export function setAlike(a: AlarmSet | null | undefined, b: AlarmSet | null | undefined): boolean {
  return VALUE_KEYS.every((key) => (a?.[key] ?? null) === (b?.[key] ?? null));
}

/**
 * The alarms set, in the catalog's order. The steps of an exchange are one line only while all of
 * them are set alike: set apart, as by another client, each says its own.
 */
export function alarmRows(sets: readonly AlarmSet[], entries: readonly AlarmEntry[]): AlarmRow[] {
  const byCode = new Map(sets.map((set) => [set.code, set]));
  const rows: AlarmRow[] = [];
  for (const { key, codes, alarm } of entries) {
    const held = codes.flatMap((code) => byCode.get(code) ?? []);
    for (const { code } of held) byCode.delete(code);
    if (held.length === codes.length && held.every((set) => setAlike(set, held[0]))) {
      rows.push({ key, codes, set: held[0], alarm });
    } else {
      rows.push(...held.map((set) => ({ key: set.code, codes: [set.code], set, alarm })));
    }
  }
  return [...rows, ...[...byCode.values()].map((set) => ({ key: set.code, codes: [set.code], set, alarm: null }))];
}

/** What a grade lets be set beside it, as the catalog says; an empty `grade` is the alarm's own. */
export function choiceOf(alarm: RobotAlarm, grade: string): AlarmChoice | null {
  return alarm.choices.find((choice) => choice.grade === (grade || alarm.grade)) ?? null;
}

export type AlarmField = 'debounce' | 'stop' | 'resumeHold' | 'slow' | 'blocksWork';

/**
 * The fields worth showing at a choice: those that may be set, and do something once they are. The
 * way to rest and the hold are saved at a grade that does not pause to no effect, so a person who set
 * them there would wait for what never comes.
 */
export function fieldsAt(alarm: RobotAlarm, choice: AlarmChoice | null): AlarmField[] {
  if (!choice) return [];
  const shown: Record<AlarmField, boolean> = {
    debounce: choice.debounce_max_ms > 0,
    stop: choice.pauses && choice.stops.some((stop) => stop !== alarm.stop),
    resumeHold: choice.pauses && choice.resume_hold,
    slow: choice.slow && choice.grade_slow_permille > 0,
    blocksWork: choice.blocks_work.some((blocks) => blocks !== choice.grade_blocks_work),
  };
  return (Object.keys(shown) as AlarmField[]).filter((field) => shown[field]);
}

/** Whether anything of the alarm may be set. */
export function settable(alarm: RobotAlarm): boolean {
  return alarm.choices.some((choice) => choice.grade !== alarm.grade || fieldsAt(alarm, choice).length > 0);
}

/** The dialog's fields as typed; empty = not set. */
export interface AlarmDraft {
  grade: string;
  /** Milliseconds. */
  debounce: string;
  stop: string;
  /** Seconds. */
  resumeHold: string;
  /** Percent of the robot's speed. */
  slow: string;
  /** `yes` or `no`. */
  blocksWork: string;
}

export const EMPTY_ALARM_DRAFT: AlarmDraft = { grade: '', debounce: '', stop: '', resumeHold: '', slow: '', blocksWork: '' };

const shown = (value: number | null | undefined, per: number) => (value == null ? '' : String(value / per));

export function alarmDraftOf(set: AlarmSet): AlarmDraft {
  return {
    grade: set.grade ?? '',
    debounce: shown(set.debounce_ms, 1),
    stop: set.stop ?? '',
    resumeHold: shown(set.resume_hold_ms, 1000),
    slow: shown(set.slow_permille, 10),
    blocksWork: set.blocks_work == null ? '' : set.blocks_work ? 'yes' : 'no',
  };
}

export type AlarmProblems = Partial<Record<AlarmField, { min: number; max: number }>>;

/** The ranges of a choice's numbers in the units shown. */
export function alarmRanges(choice: AlarmChoice, limits: RobotModelSettings['limits']) {
  const range = (path: string, per: number, most = Infinity) => {
    const limit = limits.find((l) => l.path === path);
    return { min: (limit?.min ?? 0) / per, max: Math.min(limit?.max ?? Infinity, most) / per };
  };
  return {
    debounce: range('alarms.codes.debounce_ms', 1, choice.debounce_max_ms),
    resumeHold: range('alarms.codes.resume_hold_ms', 1000),
    // Above the grade's own share a slowing changes nothing: the stricter of the two holds.
    slow: range('alarms.codes.slow_permille', 10, choice.grade_slow_permille),
  };
}

/**
 * What the dialog sets, and what is wrong with it. Only the fields shown at the chosen grade count: a
 * value typed under another grade is left out, not saved to no effect. `set` is `null` where nothing
 * is set, which is no setting of the alarm at all.
 */
export function alarmSetOf(
  alarm: RobotAlarm,
  draft: AlarmDraft,
  limits: RobotModelSettings['limits'],
): { set: Omit<AlarmSet, 'code'> | null; problems: AlarmProblems } {
  const choice = choiceOf(alarm, draft.grade);
  const set: Omit<AlarmSet, 'code'> = {};
  const problems: AlarmProblems = {};
  if (draft.grade) set.grade = draft.grade as AlarmGrade;
  if (choice) {
    const ranges = alarmRanges(choice, limits);
    const fields = fieldsAt(alarm, choice);
    const number = (field: 'debounce' | 'resumeHold' | 'slow', per: number) => {
      const text = draft[field].trim();
      if (!fields.includes(field) || text === '') return undefined;
      const value = Number(text);
      const { min, max } = ranges[field];
      if (Number.isFinite(value) && value >= min && value <= max) return Math.round(value * per);
      problems[field] = ranges[field];
      return undefined;
    };
    const debounce = number('debounce', 1);
    const resumeHold = number('resumeHold', 1000);
    const slow = number('slow', 10);
    if (debounce !== undefined) set.debounce_ms = debounce;
    if (fields.includes('stop') && draft.stop) set.stop = draft.stop as AlarmStop;
    if (resumeHold !== undefined) set.resume_hold_ms = resumeHold;
    if (slow !== undefined) set.slow_permille = slow;
    if (fields.includes('blocksWork') && draft.blocksWork) set.blocks_work = draft.blocksWork === 'yes';
  }
  return { set: Object.keys(set).length > 0 ? set : null, problems };
}

/** `sets` with those of `codes` replaced by `set`, or taken out with `null`; sorted by code, as the server keeps them. */
export function withAlarm(sets: readonly AlarmSet[], codes: readonly string[], set: Omit<AlarmSet, 'code'> | null): AlarmSet[] {
  const rest = sets.filter((held) => !codes.includes(held.code));
  const added = set ? codes.map((code) => ({ ...set, code })) : [];
  return [...rest, ...added].sort((a, b) => (a.code < b.code ? -1 : 1));
}

/** Whether both hold the same alarms set alike. */
export function sameAlarms(a: readonly AlarmSet[], b: readonly AlarmSet[]): boolean {
  return a.length === b.length && a.every((set) => b.some((other) => other.code === set.code && setAlike(set, other)));
}
