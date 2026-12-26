import { describe, expect, it } from 'vitest';
import solutionApi from '../../../../servers/solution/openapi.json' with { type: 'json' };
import i18n from '../../i18n';
import {
  EMPTY_ALARM_DRAFT,
  alarmDraftOf,
  alarmEntries,
  alarmRows,
  alarmSetOf,
  alarmsSet,
  choiceOf,
  fieldsAt,
  sameAlarms,
  settable,
  withAlarm,
  type AlarmChoice,
  type AlarmDraft,
  type AlarmGrade,
  type AlarmSet,
  type RobotAlarm,
} from './alarmSettings';
import type { RobotModelSettings } from './robotSettingsTypes';

const LIMITS: RobotModelSettings['limits'] = [
  { path: 'alarms.codes.debounce_ms', min: 0, max: 60_000 },
  { path: 'alarms.codes.resume_hold_ms', min: 1_000, max: 60_000 },
  { path: 'alarms.codes.slow_permille', min: 1, max: 1_000 },
];

/** Choices as the server's catalog says them, one grade each. */
const mild = (grade: AlarmGrade, slow: number): AlarmChoice => ({
  grade,
  pauses: false,
  debounce_max_ms: 60_000,
  stops: ['decelerate', 'immediate'],
  resume_hold: true,
  slow: true,
  grade_slow_permille: slow,
  blocks_work: [false, true],
  grade_blocks_work: false,
});
const pause: AlarmChoice = { ...mild('Danger', 200), pauses: true, grade_blocks_work: true };
const stop = (grade: AlarmGrade): AlarmChoice => ({
  grade,
  pauses: false,
  debounce_max_ms: 0,
  stops: [],
  resume_hold: false,
  slow: false,
  grade_slow_permille: 0,
  blocks_work: [true],
  grade_blocks_work: true,
});
const alarm = (code: string, over: Partial<RobotAlarm> = {}): RobotAlarm => ({
  code,
  category: 'power',
  grade: 'Warning',
  debounce_ms: 0,
  stop: 'decelerate',
  resume_hold_ms: 3_000,
  choices: [mild('Caution', 800), mild('Warning', 500), pause, stop('Emergency'), stop('Critical')],
  ...over,
});
const FREE = alarm('HOST_MEMORY_WARNING');
const steps = ['00', '01', '02'].map((n) => alarm(`PIO_TIMEOUT_RECEIVE_${n}`));
const draft = (over: Partial<AlarmDraft>): AlarmDraft => ({ ...EMPTY_ALARM_DRAFT, ...over });
const setOf = (over: Partial<AlarmDraft>, of = FREE) => alarmSetOf(of, draft(over), LIMITS);

describe('what may be set of an alarm', () => {
  it('shows at each grade only what does something there', () => {
    const at = (grade: string) => fieldsAt(FREE, choiceOf(FREE, grade));
    expect(at('')).toEqual(['debounce', 'slow', 'blocksWork']);
    expect(at('Danger')).toEqual(['debounce', 'stop', 'resumeHold', 'slow', 'blocksWork']);
    expect(at('Critical')).toEqual([]);
  });

  it('knows an alarm nothing can be set of', () => {
    expect(settable(FREE)).toBe(true);
    expect(settable(alarm('BRAKE_FAULT', { held: 'safety_bound', choices: [] }))).toBe(false);
    expect(settable(alarm('BMS_INTERNAL_FAULT', { grade: 'Critical', held: 'stop', choices: [stop('Critical')] }))).toBe(false);
    expect(settable(alarm('PATH_DEVIATION', { grade: 'Emergency', held: 'stop', choices: [stop('Emergency'), stop('Critical')] }))).toBe(true);
  });

  /** Saved, they would change nothing the robot does, and nobody would say so. */
  it('leaves out what was typed under a grade that does not use it', () => {
    const typed = { stop: 'immediate', resumeHold: '5', slow: '10', debounce: '200', blocksWork: 'no' };
    expect(setOf({ ...typed, grade: 'Danger' }).set).toEqual({
      grade: 'Danger',
      stop: 'immediate',
      resume_hold_ms: 5_000,
      slow_permille: 100,
      debounce_ms: 200,
      blocks_work: false,
    });
    expect(setOf({ ...typed, grade: 'Caution' }).set).toEqual({
      grade: 'Caution',
      slow_permille: 100,
      debounce_ms: 200,
      blocks_work: false,
    });
    expect(setOf({ ...typed, grade: 'Critical' })).toEqual({ set: { grade: 'Critical' }, problems: {} });
  });

  it('holds a number outside what the grade takes, a speed above the grade itself among them', () => {
    expect(setOf({ slow: '60' }).problems).toEqual({ slow: { min: 0.1, max: 50 } });
    expect(setOf({ slow: '50' }).problems).toEqual({});
    expect(setOf({ grade: 'Danger', resumeHold: '0', slow: '30' }).problems).toEqual({
      resumeHold: { min: 1, max: 60 },
      slow: { min: 0.1, max: 20 },
    });
    const held = alarm('BATTERY_TEMP_WARNING', { choices: [{ ...mild('Warning', 500), debounce_max_ms: 0 }] });
    expect(fieldsAt(held, choiceOf(held, ''))).not.toContain('debounce');
  });

  it('is no setting while nothing is set, and reads back as it was typed', () => {
    expect(setOf({})).toEqual({ set: null, problems: {} });
    const typed = draft({ grade: 'Danger', resumeHold: '2.5', slow: '12.5', stop: 'immediate', blocksWork: 'yes', debounce: '150' });
    expect(alarmDraftOf({ code: 'X', ...alarmSetOf(FREE, typed, LIMITS).set })).toEqual(typed);
  });
});

describe('the steps of a signal exchange', () => {
  const catalog = [FREE, ...steps];
  const entries = alarmEntries(catalog);
  const codes = steps.map((s) => s.code);

  it('are picked and set as one', () => {
    expect(entries.map((e) => [e.key, e.codes])).toEqual([
      ['HOST_MEMORY_WARNING', ['HOST_MEMORY_WARNING']],
      ['PIO_TIMEOUT_RECEIVE', codes],
    ]);
    const set = withAlarm([], codes, { grade: 'Danger' });
    expect(set.map((s) => s.code)).toEqual(codes);
    expect(alarmRows(set, entries)).toMatchObject([{ key: 'PIO_TIMEOUT_RECEIVE', codes, set: { grade: 'Danger' } }]);
    expect(withAlarm(set, codes, null)).toEqual([]);
  });

  it('are each a line of their own once set apart, and stay apart where their rules differ', () => {
    const apart: AlarmSet[] = [
      { code: codes[0], grade: 'Danger' },
      { code: codes[1], grade: 'Caution' },
    ];
    expect(alarmRows(apart, entries).map((r) => r.key)).toEqual(codes.slice(0, 2));
    const odd = [...steps.slice(0, 2), alarm(codes[2], { grade: 'Caution' })];
    expect(alarmEntries(odd).map((e) => e.key)).toEqual(codes);
  });

  it('keep a line for a code the catalog does not hold', () => {
    expect(alarmRows([{ code: 'NEWER_ALARM', grade: 'Danger' }], entries)).toMatchObject([{ key: 'NEWER_ALARM', alarm: null }]);
  });
});

describe('alarms set', () => {
  it('compare by what they set, a value left out the same as null, in any order', () => {
    const a: AlarmSet[] = [{ code: 'A', grade: 'Danger' }, { code: 'B', blocks_work: false }];
    expect(sameAlarms(a, [{ code: 'B', blocks_work: false, grade: null }, { code: 'A', grade: 'Danger' }])).toBe(true);
    expect(sameAlarms(a, a.slice(1))).toBe(false);
    expect(sameAlarms(a, [a[0], { code: 'B', blocks_work: true }])).toBe(false);
    expect(alarmsSet({ alarms: { codes: [{ code: 'A' }] } })).toEqual([{ code: 'A' }]);
    expect(alarmsSet(null)).toEqual([]);
  });

  it.each(['ko', 'en', 'zh'])('every word the server may say of an alarm is worded in %s', (lng) => {
    const { AlarmHeld, AlarmStop, AlarmGrade, AlarmCategory } = solutionApi.components.schemas;
    const missing = [
      ...AlarmHeld.enum.map((held) => `solution:robotSettings.alarm.held.${held}`),
      ...AlarmStop.enum.map((stop) => `solution:robotSettings.alarm.stop.${stop}`),
      ...AlarmGrade.enum.map((grade) => `fleet:alarm.grade.${grade}`),
      ...AlarmCategory.enum.map((category) => `fleet:alarm.category.${category}`),
      ...['RECEIVE', 'DELIVER', 'CHARGE', 'DOOR'].map((x) => `solution:robotSettings.alarm.steps.PIO_TIMEOUT_${x}`),
    ].filter((key) => !i18n.exists(key, { lng, fallbackLng: [] }));
    expect(missing).toEqual([]);
  });
});
