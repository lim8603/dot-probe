import { describe, expect, it } from 'vitest';
import { textAt } from '../master/robotSettingsForm';
import type { RobotSettingsLive } from '../master/robotSettingsTypes';
import { settingRows, waitsUntil } from './robotSettingsLive';

const live = (over: Partial<RobotSettingsLive>): RobotSettingsLive => ({
  robot_id: 'r',
  sent: {},
  in_force: {},
  refused: [],
  waiting: [],
  takes_settings: true,
  ...over,
});
const rows = (over: Partial<RobotSettingsLive>) => settingRows(
    live(over),
    (field, settings) => textAt(settings, field),
    (set) => set?.grade ?? 'default',
  );

describe('settingRows', () => {
  it('sets what the model says beside what the robot runs by, the file values after', () => {
    const got = rows({
      sent: { start_warning: { standstill_ms: 20_000 } },
      in_force: { start_warning: { standstill_ms: 20_000, warning_ms: 2_000 } },
    });
    expect(got.map((r) => [r.path, r.sent, r.inForce])).toEqual([
      ['start_warning.standstill_ms', '20', '20'],
      ['start_warning.warning_ms', null, '2'],
    ]);
  });

  it('puts what is refused first, then what waits, each on the value it is about', () => {
    const got = rows({
      sent: {
        start_warning: { standstill_ms: 20_000 },
        after_charge: { contactor: true },
        start_up: { first_pose_timeout_ms: 300_000 },
      },
      in_force: { start_warning: { standstill_ms: 20_000 }, after_charge: { contactor: false }, start_up: { first_pose_timeout_ms: 180_000 } },
      refused: [{ path: 'after_charge.contactor', name: 'after_charge.contactor', reason: 'not_fitted' }],
      waiting: [{ path: 'start_up.first_pose_timeout_ms', name: 'start_up.first_pose_timeout_ms', until: 'next_start' }],
    });
    expect(got.map((r) => [r.path, r.refused, r.waits])).toEqual([
      ['after_charge.contactor', 'not_fitted', null],
      ['start_up.first_pose_timeout_ms', null, 'next_start'],
      ['start_warning.standstill_ms', null, null],
    ]);
  });

  it('says how it works at a dock waits for the payload to be off as well', () => {
    const waiting = (['faces.transfer_mrad', 'fork.under_mm', 'precise_drive.creep_mmps', 'braking.without_regen'] as const).map(
      (path) => ({ path, name: path, until: 'standing' as const }),
    );
    const got = rows({
      sent: { faces: { transfer_mrad: [1_571] }, fork: { under_mm: 20 }, precise_drive: { creep_mmps: 40 }, braking: { without_regen: true } },
      in_force: { faces: { transfer_mrad: [0] }, fork: { under_mm: 30 }, precise_drive: { creep_mmps: 50 }, braking: { without_regen: false } },
      waiting,
    });
    expect(got.map((r) => [r.path, r.sent, r.inForce, r.waits && waitsUntil(r, r.waits)])).toEqual([
      ['braking.without_regen', 'yes', 'no', 'standing'],
      ['fork.under_mm', '20', '30', 'standing_unloaded'],
      ['faces.transfer_mrad', '90', '0', 'standing_unloaded'],
      ['precise_drive.creep_mmps', '40', '50', 'standing_unloaded'],
    ]);
    expect(waitsUntil({ path: 'precise_drive' }, 'next_start')).toBe('next_start');
  });

  it('reads a refusal of a whole group on each value the model sets of it', () => {
    const got = rows({
      sent: { docking: { position_um: 10_000, heading_urad: 20_000 }, panel: { long_press_ms: 8_000 } },
      refused: [{ path: 'docking', name: 'docking', reason: 'conflicts' }],
    });
    expect(got.map((r) => [r.path, r.refused])).toEqual([
      ['docking.position_um', 'conflicts'],
      ['docking.heading_urad', 'conflicts'],
      ['panel.long_press_ms', null],
    ]);
  });

  it('sets each alarm the model sets beside how the robot has it, a refusal on its own alarm alone', () => {
    const got = rows({
      sent: { alarms: { codes: [{ code: 'IMU_COMM_LOSS', grade: 'Danger' }, { code: 'LOCALIZATION_LOST', grade: 'Warning' }] } },
      in_force: { alarms: { codes: [{ code: 'IMU_COMM_LOSS', grade: 'Danger' }] } },
      refused: [{ path: 'alarms.codes.grade', code: 'LOCALIZATION_LOST', name: 'alarms.LOCALIZATION_LOST.grade', reason: 'safety_bound' }],
    });
    // The robot says only the alarms it runs by otherwise than its catalog.
    expect(got.map((r) => [r.code, r.sent, r.inForce, r.refused])).toEqual([
      ['LOCALIZATION_LOST', 'Warning', 'default', 'safety_bound'],
      ['IMU_COMM_LOSS', 'Danger', 'Danger', null],
    ]);
  });

  it('gives a refusal of a value this console has no field for a row of its own', () => {
    const got = rows({
      refused: [
        { path: 'alarms.codes.grade', code: 'MOTOR_STALL', name: 'alarms.MOTOR_STALL.grade', reason: 'stop_lowered' },
        { path: 'unknown', name: 'lights.colour', reason: 'unknown' },
      ],
    });
    expect(got.map((r) => [r.path, r.code, r.written, r.refused])).toEqual([
      ['alarms.codes.grade', 'MOTOR_STALL', 'alarms.MOTOR_STALL.grade', 'stop_lowered'],
      ['unknown', null, 'lights.colour', 'unknown'],
    ]);
  });
});
