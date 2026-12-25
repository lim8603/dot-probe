import { color } from '../../theme/tokens';
import { alarmGradeRank } from './fleetSlice';
import type { AlarmLive, CarryingLive, Robot, RobotStatus } from './fleetTypes';

/**
 * Roster status to palette tone, the single table for every robot status chip.
 *
 * This axis covers **activity and fault** only. Operating mode has its own mark (stripe and tag,
 * {@link modeMark}) because both are true at once: "manual and moving" cannot fit in one chip.
 *
 * A robot still starting up is neutral, as an out-of-service one is on the map: it takes no work
 * until its boot self-checks finish, so the green of Ready would offer it, and it is not abnormal,
 * so no condition colour fits. Its word, not its colour, tells it from Offline.
 */
export const STATUS_TONE: Record<RobotStatus, 'success' | 'primary' | 'warning' | 'error' | 'disabled'> = {
  Ready: 'success',
  Working: 'primary',
  Charging: 'warning',
  Fault: 'error',
  Offline: 'disabled',
  Starting: 'disabled',
};

/** Mode mark: fill color for the stripe and tag, plus the label key. */
export interface ModeMark {
  /** i18n key of the tag label (`fleet:mode.*`); a union so `t()` type-checks it. */
  labelKey: 'mode.Automatic' | 'mode.Manual' | 'mode.Maintenance' | 'mode.Unknown';
  /** Fill color; `null` = an outline only, dashed unless `normal`. */
  color: string | null;
  /** Fill color in the dark theme. */
  colorDark: string | null;
  /** The normal mode (automatic), named only where one robot is in view: a plain solid outline. */
  normal?: true;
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

/**
 * Mode mark for a view of one robot, which names automatic as well.
 *
 * Beside the robot a person has to know whether it moves by itself, and with one robot in view the
 * tag is not the noise it would be on every row of a list. Automatic stays uncolored, as the normal
 * mode: color is kept for a person being in control ({@link modeMark}).
 */
export function soloModeMark(mode: string | null | undefined): ModeMark | null {
  if (mode === 'Automatic') return { labelKey: 'mode.Automatic', color: null, colorDark: null, normal: true };
  return modeMark(mode);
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

/**
 * Where the screen's knowledge of a robot's position comes from: the robot's own localization, a
 * seed a person placed, or nothing.
 *
 * A seed is drawn where a person put it, so the map alone cannot tell it from a measured pose; the
 * popup states which one it is. Only a measurement counts as localized, because only the robot's own
 * pose lets the fleet send it work.
 */
export type PoseSource = 'localized' | 'seed' | 'unknown';

/** The pose source of `robot`; a measurement wins over a seed. */
export function poseSource(robot: Pick<Robot, 'livePose' | 'seedPose'>): PoseSource {
  if (robot.livePose) return 'localized';
  return robot.seedPose ? 'seed' : 'unknown';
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

/** Each alarm source's highest standing grade, for a view that marks every robot at once. */
export function topAlarmGrades(alarms: readonly AlarmLive[]): Map<string, string> {
  const grades = new Map<string, string>();
  for (const { source, grade } of alarms) {
    if (alarmGradeRank(grade) > alarmGradeRank(grades.get(source))) grades.set(source, grade);
  }
  return grades;
}

/**
 * How full the gauge's arc is: the reported speed over the gauge's end ({@link gaugeScale}), clamped
 * to the arc.
 *
 * `null` = nothing to measure against (no speed, or no end known). The arc then stays an empty track
 * rather than measuring against a scale made up here.
 */
export function speedFraction(velocity: number | null, end: number | null): number | null {
  if (velocity === null || end === null || !(end > 0)) return null;
  return Math.min(1, Math.abs(velocity) / end);
}

/**
 * The gauge's scale: its end is what the robot's hardware can do when it announced that, else the
 * limit it drives by now; the limit stands as a mark on the arc only when it sits below the end.
 *
 * `end` = `null` when neither is known. `mark` = the limit's place along the arc, 0 – 1, or `null`.
 * A limit above the announced ceiling stretches the end rather than overflowing the arc.
 */
export function gaugeScale(limit: number | null, ceiling: number | null): { end: number | null; mark: number | null } {
  const known = (value: number | null): value is number => value !== null && value > 0;
  const end = known(ceiling) ? (known(limit) ? Math.max(ceiling, limit) : ceiling) : known(limit) ? limit : null;
  const mark = end !== null && known(limit) && limit < end ? limit / end : null;
  return { end, mark };
}

/**
 * What the dashboard's load cell says. The fleet's judgement of what the robot carries now comes
 * first: its memory between orders turns false the moment work picks a payload up, so reading the
 * memory alone showed a loaded robot as empty. `handling` = a pick or a drop in hand, where neither
 * word is true yet. A frame recorded before the judgement reads the memory, else the robot's sensor
 * (`fallback`); `null` = nothing known.
 */
export function loadReading(
  carrying: CarryingLive | undefined,
  fallback: boolean | null,
): 'aboard' | 'empty' | 'handling' | null {
  if (carrying === 'present') return 'aboard';
  if (carrying === 'absent') return 'empty';
  if (carrying === 'unknown') return 'handling';
  return fallback === null ? null : fallback ? 'aboard' : 'empty';
}

/** Speed in m/s with two decimals, unsigned: the dial reads how fast, not which way. */
export function speedText(velocity: number | null): string {
  return velocity === null ? '—' : Math.abs(velocity).toFixed(2);
}
