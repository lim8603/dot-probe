import { color } from '../../theme/tokens';
import { alarmGradeRank } from './fleetSlice';
import type { AlarmLive, RobotStatus } from './fleetTypes';

/**
 * Roster status to palette tone, the single table for every robot status chip.
 *
 * This axis covers **activity and fault** only. Operating mode has its own mark (stripe and tag,
 * {@link modeMark}) because both are true at once: "manual and moving" cannot fit in one chip.
 */
export const STATUS_TONE: Record<RobotStatus, 'success' | 'primary' | 'warning' | 'error' | 'disabled'> = {
  Ready: 'success',
  Working: 'primary',
  Charging: 'warning',
  Fault: 'error',
  Offline: 'disabled',
};

/** Mode mark: fill color for the stripe and tag, plus the label key. */
export interface ModeMark {
  /** i18n key of the tag label (`fleet:mode.*`); a union so `t()` type-checks it. */
  labelKey: 'mode.Manual' | 'mode.Maintenance' | 'mode.Unknown';
  /** Fill color; `null` = dashed outline only (Unknown). */
  color: string | null;
  /** Fill color in the dark theme. */
  colorDark: string | null;
}

/**
 * Operating mode to screen mark; `null` means no mark.
 *
 * ## Why these colors
 *
 * IEC 60073 (coding principles for indicators, including on-screen ones) and IEC 60204-1 reserve
 * red, yellow and green for **condition**: red = fault or emergency, yellow = abnormal,
 * green = normal. An operating mode is not a condition; ISO 3691-4 states that maintenance is not
 * abnormal, and neither is manual. A yellow mode would make the screen say "abnormal" (maintenance
 * read as a fault). Purple and blue-grey avoid the reserved meanings and do not collide with the
 * activity palette (blue = moving, teal = charging, red = error, grey = offline).
 * Details: `docs/hmi/indicator_colour_requirements.md`.
 *
 * ## Automatic has no mark
 *
 * It is the default, so tagging most rows would be noise. Leaving it unmarked makes "marked"
 * mean "a person is in control", which matches IEC 60073: indication draws attention, and normal
 * is not indicated.
 *
 * ## SemiAutomatic shows as Manual
 *
 * The screen has four modes: automatic, manual, maintenance, unknown. The store keeps
 * `SemiAutomatic` as VDA5050 sends it, but the screen groups it with manual: moving under human
 * confirmation is still in human hands, and no mark would pass it off as fully automatic.
 */
export function modeMark(mode: string | null | undefined): ModeMark | null {
  switch (mode) {
    case 'Automatic':
      return null;
    case 'Manual':
    case 'SemiAutomatic':
      return { labelKey: 'mode.Manual', color: color['mode-manual'].light, colorDark: color['mode-manual'].dark };
    case 'Maintenance':
      return {
        labelKey: 'mode.Maintenance',
        color: color['mode-maintenance'].light,
        colorDark: color['mode-maintenance'].dark,
      };
    default:
      // `Unknown` and unrecognized values: tagged so they never read as automatic, but uncolored;
      // the dashed outline is the non-color cue (WCAG 1.4.1).
      return { labelKey: 'mode.Unknown', color: null, colorDark: null };
  }
}

/** Alarm grade mark: palette tone plus the grade label key. */
export interface AlarmGradeMark {
  /** MUI palette key: `warning` = yellow (abnormal), `error` = red (act now). */
  tone: 'warning' | 'error';
  /** i18n key of the grade label (`fleet:alarm.grade.*`); a union so `t()` type-checks it. */
  labelKey:
    | 'alarm.grade.Caution'
    | 'alarm.grade.Warning'
    | 'alarm.grade.Danger'
    | 'alarm.grade.Emergency'
    | 'alarm.grade.Critical';
}

/**
 * Robot alarm grade to roster row mark (ADR-054).
 *
 * ## A different axis from mode
 *
 * Mode colors avoid the reserved condition colors, but an alarm **is** a condition, so it uses
 * the IEC 60204-1 colors directly: yellow = abnormal (`Caution`, `Warning`), red = fault or
 * emergency, act now (`Danger`, `Emergency`, `Critical`). It therefore must not share the mode
 * mark's place (left stripe, tag beside the id) or colors.
 * Details: `docs/hmi/indicator_colour_requirements.md`.
 *
 * ## `None` has no mark
 *
 * The server sends `'None'` when no alarm is active, and segments recorded before the axis split
 * read the same. Neither is marked: normal is not indicated.
 *
 * ## Not by color alone
 *
 * The grade label (`fleet:alarm.grade.*`) carries the meaning in text (WCAG 1.4.1); color only
 * helps a scanning eye.
 */
export function alarmGradeMark(grade: string | null | undefined): AlarmGradeMark | null {
  switch (grade) {
    case 'Caution':
    case 'Warning':
      return { tone: 'warning', labelKey: `alarm.grade.${grade}` };
    case 'Danger':
    case 'Emergency':
    case 'Critical':
      return { tone: 'error', labelKey: `alarm.grade.${grade}` };
    default:
      // `None`, `undefined` (segment recorded before the axis split) and unrecognized values.
      return null;
  }
}

/**
 * Whether a frame's `mode` may be read as an operating mode.
 *
 * Rewind can replay segments recorded before mode and activity were split. Their `mode` holds the
 * former eight values mixed with activity, so tagging it would present "moving" as an operating
 * mode. The discriminator is the presence of the other axis: a frame without `runState` predates
 * the split.
 */
export function modeIsTrustworthy(runState: string | undefined): boolean {
  return runState !== undefined;
}

/** The robot's highest-grade active alarm (earliest raised on a tie), or null. */
export function robotTopAlarm(alarms: readonly AlarmLive[], robotId: string): AlarmLive | null {
  let top: AlarmLive | null = null;
  for (const alarm of alarms) {
    if (alarm.source !== robotId) continue;
    const rank = alarmGradeRank(alarm.grade);
    const topRank = top ? alarmGradeRank(top.grade) : -1;
    if (rank > topRank || (rank === topRank && top && alarm.raised_at_ms < top.raised_at_ms)) top = alarm;
  }
  return top;
}
