/**
 * What a robot model sets on its robots beside the deviation limits and the drive, as the Solution
 * keeps it and as the fleet says what a robot made of it. See ADR-088.
 *
 * Declared here until the servers' schemas carry them.
 */

/** Where a setting sits: `group.value`, or a whole group. The list is closed. */
export const SETTING_PATHS = [
  'start_warning.standstill_ms',
  'start_warning.warning_ms',
  'start_up.block_work_until_tested',
  'start_up.first_pose_timeout_ms',
  'after_charge.contactor',
  'after_charge.steer',
  'after_charge.every_charges',
  'docking.position_um',
  'docking.heading_urad',
  'fork.leave',
  'fork.leave.within_mm',
  'fork.wait_ms',
  'fork.under_mm',
  'fork.over_mm',
  'panel.long_press_ms',
  'battery_temperature.warning_c',
  'battery_temperature.danger_c',
  'battery_temperature.emergency_c',
  'battery_temperature.low_c',
  'alarms.codes',
  'alarms.codes.grade',
  'alarms.codes.debounce_ms',
  'alarms.codes.stop',
  'alarms.codes.resume_hold_ms',
  'alarms.codes.slow_permille',
  'alarms.codes.blocks_work',
  'alarms.resume_hold_ms',
  'faces.transfer_mrad',
  'faces.charge_mrad',
  'braking.without_regen',
  'precise_drive.align_urad',
  'precise_drive.depart_urad',
  'precise_drive.approach_zone_mm',
  'precise_drive.creep_mmps',
  'precise_drive.settle_mmps',
  'precise_drive.stop_um',
  'precise_drive.node_stop_um',
  'precise_drive.arrive_offset_um',
  'start_warning',
  'start_up',
  'after_charge',
  'docking',
  'fork',
  'panel',
  'battery_temperature',
  'alarms',
  'faces',
  'braking',
  'precise_drive',
  'drive',
  'settings',
  'unknown',
] as const;
export type SettingPath = (typeof SETTING_PATHS)[number];

/** Why a setting is refused; `unknown` for a reason the server does not know. */
export const REFUSAL_REASONS = [
  'not_fitted',
  'out_of_range',
  'conflicts',
  'stop_lowered',
  'safety_bound',
  'unknown_alarm',
  'unsupported',
  'unknown',
] as const;
export type SettingRefusalReason = (typeof REFUSAL_REASONS)[number];

/**
 * The settings by group. A value left out or `null` is one the model does not set: the robot runs by
 * its own file's. Every number is in the unit its name ends in.
 */
export type ModelSettings = Partial<Record<string, unknown>>;

/** `GET` and `PUT /robot-models/{id}/robot-settings`. */
export interface RobotModelSettings {
  robot_model_id: string;
  settings: ModelSettings;
  /** The numbers a value may be set to, both ends included. */
  limits: { path: SettingPath; min: number; max: number }[];
  /** What a robot runs by where its file says nothing either. */
  defaults: ModelSettings;
  updated_at: string;
}

/** One setting refused, as a console words it. */
export interface NamedRefusal {
  path: SettingPath;
  /** The alarm code, for a value of one code's. */
  code?: string | null;
  /** The setting as whoever refused it wrote it: what to show for `unknown`. */
  name: string;
  reason: SettingRefusalReason;
}

/** One setting the robot holds and does not run by yet. */
export interface NamedWait {
  path: SettingPath;
  code?: string | null;
  name: string;
  until: 'standing' | 'next_start';
}

/** `GET /robots/{id}/settings` of the fleet. */
export interface RobotSettingsLive {
  robot_id: string;
  /** What the fleet hands the robot; `null` while it has not been told what its robots are set. */
  sent?: ModelSettings | null;
  /** What the robot runs by, its file's values among them; `null` until it has said so of `sent`. */
  in_force?: ModelSettings | null;
  refused: NamedRefusal[];
  waiting: NamedWait[];
  /** Whether it takes its model's settings at all; `null` before it has announced itself. */
  takes_settings?: boolean | null;
}
