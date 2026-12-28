import { describe, expect, it } from 'vitest';
import i18n from '../../i18n';
import {
  SETTING_FIELDS,
  draftOf,
  nameKey,
  readPath,
  refusedFields,
  settingsToSave,
  shownRange,
  textAt,
} from './robotSettingsForm';
import { REFUSAL_REASONS, SETTING_PATHS, type ModelSettings, type RobotModelSettings, type SettingPath } from './robotSettingsTypes';

/** The limits the servers publish for what the card shows. */
const LIMITS: RobotModelSettings['limits'] = [
  { path: 'start_warning.standstill_ms', min: 0, max: 60_000 },
  { path: 'start_warning.warning_ms', min: 1_000, max: 30_000 },
  { path: 'start_up.first_pose_timeout_ms', min: 10_000, max: 3_600_000 },
  { path: 'after_charge.every_charges', min: 1, max: 1_000 },
  { path: 'docking.position_um', min: 1_000, max: 100_000 },
  { path: 'docking.heading_urad', min: 1_000, max: 175_000 },
  { path: 'fork.leave.within_mm', min: 0, max: 5_000 },
  { path: 'fork.wait_ms', min: 1_000, max: 600_000 },
  { path: 'panel.long_press_ms', min: 5_000, max: 60_000 },
  { path: 'alarms.resume_hold_ms', min: 1_000, max: 60_000 },
  { path: 'battery_temperature.warning_c', min: 30, max: 65 },
  { path: 'battery_temperature.danger_c', min: 30, max: 65 },
  { path: 'battery_temperature.emergency_c', min: 30, max: 65 },
  { path: 'battery_temperature.low_c', min: -20, max: 0 },
  { path: 'fork.under_mm', min: 0, max: 500 },
  { path: 'fork.over_mm', min: 0, max: 500 },
  { path: 'faces.transfer_mrad', min: -3_142, max: 3_142 },
  { path: 'faces.charge_mrad', min: -3_142, max: 3_142 },
  { path: 'precise_drive.align_urad', min: 1_700, max: 87_000 },
  { path: 'precise_drive.depart_urad', min: 17_000, max: 524_000 },
  { path: 'precise_drive.approach_zone_mm', min: 50, max: 2_000 },
  { path: 'precise_drive.creep_mmps', min: 10, max: 300 },
  { path: 'precise_drive.settle_mmps', min: 5, max: 100 },
  { path: 'precise_drive.stop_um', min: 500, max: 20_000 },
  { path: 'precise_drive.node_stop_um', min: 500, max: 50_000 },
  { path: 'precise_drive.arrive_offset_um', min: 1_000, max: 50_000 },
];
const field = (path: SettingPath) => SETTING_FIELDS.find((f) => f.path === path)!;
const save = (stored: ModelSettings, typed: Partial<Record<SettingPath, string>>) =>
  settingsToSave(stored, { ...draftOf(stored), ...typed }, LIMITS);

describe('robot settings words', () => {
  it.each(['ko', 'en', 'zh'])('name every setting and every reason in %s, and explain each field', (lng) => {
    const exists = (key: string) => i18n.exists(key, { lng, ns: 'solution', fallbackLng: [] });
    const missing = [
      ...SETTING_PATHS.map((p) => `robotSettings.name.${nameKey(p)}`),
      ...REFUSAL_REASONS.map((r) => `robotSettings.reason.${r}`),
      ...SETTING_FIELDS.map((f) => `robotSettings.hint.${nameKey(f.path)}`),
      ...SETTING_FIELDS.flatMap((f) => (f.unit ? [`robotSettings.value.${f.unit}`, `robotSettings.unit.${f.unit}`] : [])),
    ].filter((key) => !exists(key));
    expect(missing).toEqual([]);
  });
});

describe('settingsToSave', () => {
  it('takes each value in the unit shown and stores it in the contract unit, in its own group', () => {
    const cases: [SettingPath, string, ModelSettings][] = [
      ['start_warning.standstill_ms', '20', { start_warning: { standstill_ms: 20_000 } }],
      ['start_warning.warning_ms', '1.5', { start_warning: { warning_ms: 1_500 } }],
      ['after_charge.contactor', 'yes', { after_charge: { contactor: true } }],
      ['after_charge.contactor', 'no', { after_charge: { contactor: false } }],
      ['after_charge.every_charges', '5', { after_charge: { every_charges: 5 } }],
      ['fork.leave', 'at_once', { fork: { leave: 'at_once' } }],
      ['fork.wait_ms', '30', { fork: { wait_ms: 30_000 } }],
      ['start_up.first_pose_timeout_ms', '300', { start_up: { first_pose_timeout_ms: 300_000 } }],
      ['panel.long_press_ms', '8', { panel: { long_press_ms: 8_000 } }],
      ['start_up.block_work_until_tested', 'yes', { start_up: { block_work_until_tested: true } }],
      ['alarms.resume_hold_ms', '5', { alarms: { resume_hold_ms: 5_000 } }],
      ['braking.without_regen', 'yes', { braking: { without_regen: true } }],
      ['after_charge.steer', 'yes', { after_charge: { steer: true } }],
      ['fork.under_mm', '20', { fork: { under_mm: 20 } }],
      ['fork.over_mm', '0', { fork: { over_mm: 0 } }],
      ['faces.transfer_mrad', '0, 90', { faces: { transfer_mrad: [0, 1_571] } }],
      ['faces.charge_mrad', '180', { faces: { charge_mrad: [3_142] } }],
      ['precise_drive.align_urad', '0.5', { precise_drive: { align_urad: 8_727 } }],
      ['precise_drive.depart_urad', '5', { precise_drive: { depart_urad: 87_266 } }],
      ['precise_drive.approach_zone_mm', '250', { precise_drive: { approach_zone_mm: 250 } }],
      ['precise_drive.creep_mmps', '50', { precise_drive: { creep_mmps: 50 } }],
      ['precise_drive.settle_mmps', '10', { precise_drive: { settle_mmps: 10 } }],
      ['precise_drive.stop_um', '2.5', { precise_drive: { stop_um: 2_500 } }],
      ['precise_drive.node_stop_um', '10', { precise_drive: { node_stop_um: 10_000 } }],
      ['precise_drive.arrive_offset_um', '5', { precise_drive: { arrive_offset_um: 5_000 } }],
    ];
    for (const [path, typed, settings] of cases) {
      expect(save({}, { [path]: typed }), path).toEqual({ settings, problems: {}, changed: true });
      expect(textAt(settings, field(path)), path).toBe(typed);
    }
    expect(save({}, { 'docking.position_um': '10', 'docking.heading_urad': '1' }).settings).toEqual({
      docking: { position_um: 10_000, heading_urad: 17_453 },
    });
    expect(save({}, { 'fork.leave': 'within', 'fork.leave.within_mm': '50' }).settings).toEqual({
      fork: { leave: { within_mm: 50 } },
    });
  });

  /** The save replaces everything, so what was not touched must go back as it was. */
  it('keeps a value left alone as it is stored, not as it is rounded', () => {
    const stored: ModelSettings = {
      start_warning: { standstill_ms: 12_345 },
      after_charge: { contactor: true, steer: true },
      docking: { position_um: 10_000, heading_urad: 20_000 },
      battery_temperature: { warning_c: 50, danger_c: 55, emergency_c: 60, low_c: -10 },
      faces: { transfer_mrad: [1_570], charge_mrad: [-3_142] },
      precise_drive: { depart_urad: 100_001 },
      alarms: { codes: [{ code: 'LIFT_HEIGHT_NOT_REACHED', grade: 'Danger' }] },
    };
    expect(save(stored, {})).toEqual({ settings: stored, problems: {}, changed: false });
    expect(save(stored, { 'after_charge.contactor': '' }).settings).toEqual({ ...stored, after_charge: { steer: true } });
  });

  it('gives a value emptied back to the robot file, and leaves no empty group behind', () => {
    const stored = { start_warning: { standstill_ms: 20_000, warning_ms: null }, fork: { leave: { within_mm: 50 } } };
    expect(save(stored, { 'start_warning.standstill_ms': '', 'fork.leave': '' }).settings).toEqual({});
  });

  it('holds the save for a value outside its range, naming the range in the unit shown', () => {
    const range = (path: SettingPath, typed: string) => save({}, { [path]: typed }).problems[path];
    expect(range('start_warning.warning_ms', '0')).toEqual({ kind: 'range', min: 1, max: 30 });
    expect(range('start_warning.standstill_ms', 'soon')).toEqual({ kind: 'range', min: 0, max: 60 });
    expect(range('after_charge.every_charges', '1.5')).toEqual({ kind: 'whole', min: 1, max: 1000 });
    expect(save({}, { 'fork.leave': 'within' }).problems).toEqual({
      'fork.leave.within_mm': { kind: 'whole', min: 0, max: 5000 },
    });
    // Both ends said are ones the server takes.
    const heading = shownRange(field('docking.heading_urad'), LIMITS)!;
    expect(heading).toEqual({ min: 0.1, max: 10 });
    for (const end of [heading.min, heading.max]) {
      expect(save({}, { 'docking.position_um': '10', 'docking.heading_urad': String(end) }).problems).toEqual({});
    }
  });

  it('holds the save for a side that is no angle, and gives the sides emptied back to the robot file', () => {
    const problem = { 'faces.transfer_mrad': { kind: 'faces', min: -180, max: 180 } };
    expect(save({}, { 'faces.transfer_mrad': '0, 270' }).problems).toEqual(problem);
    expect(save({}, { 'faces.transfer_mrad': 'left' }).problems).toEqual(problem);
    expect(save({}, { 'faces.transfer_mrad': ',' }).problems).toEqual(problem);
    // Both ways to say straight back are taken, as one side.
    expect(save({}, { 'faces.transfer_mrad': '180, -180' }).settings).toEqual({ faces: { transfer_mrad: [3_142] } });
    expect(save({ faces: { transfer_mrad: [0] } }, { 'faces.transfer_mrad': '' }).settings).toEqual({});
  });

  it('wants the docking tolerance whole: the distance and the angle, or neither', () => {
    expect(save({}, { 'docking.position_um': '10' }).problems).toEqual({ 'docking.heading_urad': { kind: 'pair' } });
    expect(save({}, { 'docking.heading_urad': '1' }).problems).toEqual({ 'docking.position_um': { kind: 'pair' } });
    const both = { docking: { position_um: 10_000, heading_urad: 20_000 } };
    expect(save(both, { 'docking.position_um': '', 'docking.heading_urad': '' })).toEqual({
      settings: {},
      problems: {},
      changed: true,
    });
  });
});

describe('the alarms and the temperatures', () => {
  const temperatures = (warning: string, danger: string, emergency: string, low: string) => ({
    'battery_temperature.warning_c': warning,
    'battery_temperature.danger_c': danger,
    'battery_temperature.emergency_c': emergency,
    'battery_temperature.low_c': low,
  });

  it('wants the four temperatures whole, in whole degrees', () => {
    expect(save({}, temperatures('50', '55', '60', '-10')).settings).toEqual({
      battery_temperature: { warning_c: 50, danger_c: 55, emergency_c: 60, low_c: -10 },
    });
    expect(save({}, temperatures('50', '', '', '')).problems).toEqual({
      'battery_temperature.danger_c': { kind: 'four' },
      'battery_temperature.emergency_c': { kind: 'four' },
      'battery_temperature.low_c': { kind: 'four' },
    });
    expect(save({}, temperatures('50.5', '55', '60', '-10')).problems).toEqual({
      'battery_temperature.warning_c': { kind: 'whole', min: 30, max: 65 },
    });
  });

  it('saves the alarms beside their common hold, and lets go of the group with the last of them', () => {
    const stored: ModelSettings = { alarms: { resume_hold_ms: 5_000, codes: [{ code: 'IMU_COMM_LOSS', grade: 'Danger' }] } };
    const typed = (over: Partial<Record<SettingPath, string>>, alarms: { code: string; grade: 'Danger' }[]) =>
      settingsToSave(stored, { ...draftOf(stored), ...over }, LIMITS, alarms);
    expect(typed({}, [{ code: 'IMU_COMM_LOSS', grade: 'Danger' }])).toEqual({ settings: stored, problems: {}, changed: false });
    expect(typed({}, []).settings).toEqual({ alarms: { resume_hold_ms: 5_000 } });
    expect(typed({ 'alarms.resume_hold_ms': '' }, [{ code: 'EQUIPMENT_PAUSED', grade: 'Danger' }]).settings).toEqual({
      alarms: { codes: [{ code: 'EQUIPMENT_PAUSED', grade: 'Danger' }] },
    });
    expect(typed({ 'alarms.resume_hold_ms': '' }, [])).toEqual({ settings: {}, problems: {}, changed: true });
  });
});

describe('refusedFields', () => {
  it('places a refusal on its field, one of a group on all of it, and tells of one the card does not show', () => {
    const refusal = (path: SettingPath) => ({ path, name: path, reason: 'conflicts' });
    expect(refusedFields([refusal('panel.long_press_ms')])).toEqual({
      problems: { 'panel.long_press_ms': { kind: 'refused', reason: 'conflicts' } },
      alarms: [],
      elsewhere: [],
    });
    const ofAlarm = { ...refusal('alarms.codes.grade'), code: 'IMU_COMM_LOSS' };
    expect(refusedFields([ofAlarm], ['IMU_COMM_LOSS'])).toEqual({ problems: {}, alarms: [ofAlarm], elsewhere: [] });
    expect(refusedFields([ofAlarm], [])).toEqual({ problems: {}, alarms: [], elsewhere: [ofAlarm] });
    expect(Object.keys(refusedFields([refusal('docking')])!.problems)).toEqual(['docking.position_um', 'docking.heading_urad']);
    expect(refusedFields([refusal('drive')])).toEqual({ problems: {}, alarms: [], elsewhere: [refusal('drive')] });
    expect(refusedFields(undefined)).toBeNull();
  });
});

describe('readPath', () => {
  it('reads a name of the closed list, an alarm value with its code, and anything newer as unknown', () => {
    expect(readPath('fork')).toEqual({ path: 'fork', code: null });
    expect(readPath('alarms.MOTOR_STALL.grade')).toEqual({ path: 'alarms.codes.grade', code: 'MOTOR_STALL' });
    expect(readPath('alarms.MOTOR_STALL')).toEqual({ path: 'alarms.codes', code: 'MOTOR_STALL' });
    expect(readPath('lights.colour')).toEqual({ path: 'unknown', code: null });
  });
});
