import type { components } from '../../api/generated';
import type { components as fleetComponents } from '../../api/generatedFleet';

/**
 * What a robot model sets on its robots beside the deviation limits and the drive, as the Solution
 * keeps it and as the fleet says what a robot made of it. See ADR-088.
 */
type Solution = components['schemas'];
type Fleet = fleetComponents['schemas'];

/** Where a setting sits: `group.value`, or a whole group. The list is closed. */
export type SettingPath = Solution['SettingPath'];
export type SettingRefusalReason = Solution['SettingRefusalReason'];
export type NamedRefusal = Solution['NamedRefusal'];
export type NamedWait = Fleet['NamedWait'];

// Written as records so that a name the contract gains or drops fails the type check here.
const PATHS: Record<SettingPath, true> = {
  'start_warning.standstill_ms': true,
  'start_warning.warning_ms': true,
  'start_up.block_work_until_tested': true,
  'start_up.first_pose_timeout_ms': true,
  'after_charge.contactor': true,
  'after_charge.steer': true,
  'after_charge.every_charges': true,
  'docking.position_um': true,
  'docking.heading_urad': true,
  'fork.leave': true,
  'fork.leave.within_mm': true,
  'fork.wait_ms': true,
  'fork.under_mm': true,
  'fork.over_mm': true,
  'panel.long_press_ms': true,
  'battery_temperature.warning_c': true,
  'battery_temperature.danger_c': true,
  'battery_temperature.emergency_c': true,
  'battery_temperature.low_c': true,
  'alarms.codes': true,
  'alarms.codes.grade': true,
  'alarms.codes.debounce_ms': true,
  'alarms.codes.stop': true,
  'alarms.codes.resume_hold_ms': true,
  'alarms.codes.slow_permille': true,
  'alarms.codes.blocks_work': true,
  'alarms.resume_hold_ms': true,
  'faces.transfer_mrad': true,
  'faces.charge_mrad': true,
  'braking.without_regen': true,
  'precise_drive.align_urad': true,
  'precise_drive.depart_urad': true,
  'precise_drive.approach_zone_mm': true,
  'precise_drive.creep_mmps': true,
  'precise_drive.settle_mmps': true,
  'precise_drive.stop_um': true,
  'precise_drive.node_stop_um': true,
  'precise_drive.arrive_offset_um': true,
  start_warning: true,
  start_up: true,
  after_charge: true,
  docking: true,
  fork: true,
  panel: true,
  battery_temperature: true,
  alarms: true,
  faces: true,
  braking: true,
  precise_drive: true,
  drive: true,
  settings: true,
  unknown: true,
};
const REASONS: Record<SettingRefusalReason, true> = {
  not_fitted: true,
  out_of_range: true,
  conflicts: true,
  stop_lowered: true,
  safety_bound: true,
  unknown_alarm: true,
  unsupported: true,
  unknown: true,
};
export const SETTING_PATHS = Object.keys(PATHS) as SettingPath[];
export const REFUSAL_REASONS = Object.keys(REASONS) as SettingRefusalReason[];

type Sparse<T> = T extends (infer Item)[]
  ? Sparse<Item>[]
  : T extends object
    ? { [K in keyof T]?: Sparse<T[K]> | null }
    : T;
/**
 * The settings by group. The servers leave a value that is not set out rather than write it as
 * `null`, which the published schema does not say, so every one of them may be missing here.
 */
export type ModelSettings = Sparse<Solution['ModelSettings']>;

/** `GET` and `PUT /robot-models/{id}/robot-settings`. */
export type RobotModelSettings = Omit<Solution['RobotModelSettings'], 'settings' | 'defaults'> & {
  settings: ModelSettings;
  defaults: ModelSettings;
};

/** `GET /robots/{id}/settings` of the fleet. */
export type RobotSettingsLive = Omit<Fleet['RobotSettingsLive'], 'sent' | 'in_force'> & {
  /** What the fleet hands the robot; `null` while it has not been told what its robots are set. */
  sent?: ModelSettings | null;
  /** What the robot runs by, its file's values among them; `null` until it has said so of `sent`. */
  in_force?: ModelSettings | null;
};
