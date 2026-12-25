import { describe, expect, it } from 'vitest';

import {
  STATUS_TONE,
  alarmGradeMark,
  gaugeScale,
  loadReading,
  modeIsTrustworthy,
  modeMark,
  poseSource,
  soloModeMark,
  robotTopAlarm,
  speedFraction,
  speedText,
  topAlarmGrades,
} from './robotStatus';
import type { AlarmLive } from './fleetTypes';
import en from '../../locales/en/fleet.json';
import ko from '../../locales/ko/fleet.json';
import zh from '../../locales/zh/fleet.json';

describe('modeMark', () => {
  it('shows no mark for Automatic', () => {
    // Automatic is the default; tagging most rows is noise. Without it, a mark means a person is in control.
    expect(modeMark('Automatic')).toBeNull();
  });

  it('shows Manual and SemiAutomatic with the same purple tag', () => {
    // The screen has four modes: automatic, manual, maintenance, unknown. An unmarked
    // SemiAutomatic would pass for fully automatic; the store still keeps the two apart.
    for (const mode of ['Manual', 'SemiAutomatic']) {
      const mark = modeMark(mode);
      expect(mark?.labelKey).toBe('mode.Manual');
      expect(mark?.color).toBe('#8E24AA');
    }
  });

  it('shows Maintenance in blue-grey, distinct from the Offline grey', () => {
    const mark = modeMark('Maintenance');
    expect(mark?.color).toBe('#546E7A');
    expect(mark?.colorDark).toBe('#546E7A');
  });

  it('never uses condition colors (red, yellow, green) for a mode', () => {
    // IEC 60073 / IEC 60204-1 reserve those for condition, and maintenance is not abnormal
    // (ISO 3691-4). Yellow would make the screen say "abnormal".
    const reserved = ['#f44336', '#ff9800', '#ffc107', '#4caf50', '#ffeb3b'];
    for (const mode of ['Manual', 'SemiAutomatic', 'Maintenance', 'Unknown']) {
      const mark = modeMark(mode);
      if (mark?.color) {
        expect(reserved).not.toContain(mark.color.toLowerCase());
      }
    }
  });

  it('shows Unknown with a dashed outline instead of a color', () => {
    // No fill keeps it apart from Automatic while a non-color cue still states the value.
    const mark = modeMark('Unknown');
    expect(mark?.labelKey).toBe('mode.Unknown');
    expect(mark?.color).toBeNull();
  });

  it('never lets an unrecognized value pass as Automatic', () => {
    // `RobotModeState` is non_exhaustive; a new value must not fall through to no mark (= automatic).
    for (const mode of ['T1', 'T2', '', null, undefined]) {
      expect(modeMark(mode)?.labelKey).toBe('mode.Unknown');
    }
  });
});

describe('soloModeMark', () => {
  it('names Automatic, uncolored and marked as the normal mode', () => {
    // Beside one robot a person has to know whether it moves by itself; the tag is not noise there.
    expect(soloModeMark('Automatic')).toEqual({ labelKey: 'mode.Automatic', color: null, colorDark: null, normal: true });
  });

  it('marks every other mode as the list does', () => {
    for (const mode of ['Manual', 'SemiAutomatic', 'Maintenance', 'Unknown', 'Teach', null]) {
      expect(soloModeMark(mode)).toEqual(modeMark(mode));
    }
  });
});

describe('alarmGradeMark', () => {
  it('yellow (abnormal) = Caution, Warning; red (act now) = Danger, Emergency, Critical', () => {
    // IEC 60204-1: yellow = abnormal, red = fault or emergency. A separate axis from the mode colors.
    expect(alarmGradeMark('Caution')?.tone).toBe('warning');
    expect(alarmGradeMark('Warning')?.tone).toBe('warning');
    expect(alarmGradeMark('Danger')?.tone).toBe('error');
    expect(alarmGradeMark('Emergency')?.tone).toBe('error');
    expect(alarmGradeMark('Critical')?.tone).toBe('error');
  });

  it('carries the grade label key', () => {
    expect(alarmGradeMark('Warning')?.labelKey).toBe('alarm.grade.Warning');
    expect(alarmGradeMark('Critical')?.labelKey).toBe('alarm.grade.Critical');
  });

  it('shows no mark for None, missing or unrecognized grades', () => {
    // `'None'` = no active alarm; undefined = a rewind segment recorded before the axis split.
    // Neither is marked, so the roster stays quiet (normal is not indicated).
    for (const grade of ['None', '', 'Weird', null, undefined]) {
      expect(alarmGradeMark(grade)).toBeNull();
    }
  });
});

describe('modeIsTrustworthy', () => {
  it('does not read mode as a mode in segments recorded before the axis split', () => {
    // Rewind replays old frames whose `mode` is the former eight values mixed with activity.
    // The discriminator is the presence of the other axis, not the value.
    expect(modeIsTrustworthy(undefined)).toBe(false);
    expect(modeIsTrustworthy('Idle')).toBe(true);
  });
});

describe('STATUS_TONE', () => {
  it('holds activity and fault only, no operating mode', () => {
    expect(Object.keys(STATUS_TONE).sort()).toEqual([
      'Charging',
      'Fault',
      'Offline',
      'Ready',
      'Starting',
      'Working',
    ]);
  });

  it('does not tone a robot still starting up as one ready for work, nor as a fault', () => {
    expect(STATUS_TONE.Starting).not.toBe(STATUS_TONE.Ready);
    expect(STATUS_TONE.Starting).not.toBe(STATUS_TONE.Fault);
  });

  it('names every status in each language', () => {
    for (const [lang, bundle] of Object.entries({ ko, en, zh })) {
      for (const status of Object.keys(STATUS_TONE)) {
        expect(bundle.status, `${lang} status.${status}`).toHaveProperty(status);
      }
    }
  });
});

describe('robotTopAlarm', () => {
  const alarm = (source: string, grade: string, raised: number, code = 'c'): AlarmLive => ({
    source,
    code,
    grade,
    message: code,
    recovery: 'Manual',
    origin: 'Robot',
    raised_at_ms: raised,
    params: {},
  });

  it("returns the robot's highest-grade active alarm, the earliest on a tie", () => {
    const alarms = [
      alarm('r1', 'Warning', 10, 'w'),
      alarm('r2', 'Critical', 5, 'other'),
      alarm('r1', 'Emergency', 30, 'e-late'),
      alarm('r1', 'Emergency', 20, 'e-early'),
    ];
    expect(robotTopAlarm(alarms, 'r1')?.code).toBe('e-early');
  });

  it('returns null when the robot has no alarm', () => {
    expect(robotTopAlarm([alarm('r2', 'Critical', 5)], 'r1')).toBeNull();
  });

  it('grades every source by its highest alarm, whatever the order they came in', () => {
    const alarms = [alarm('r1', 'Caution', 1), alarm('r1', 'Emergency', 2), alarm('r1', 'Warning', 3), alarm('r2', 'Warning', 4)];
    expect([...topAlarmGrades(alarms)]).toEqual([['r1', 'Emergency'], ['r2', 'Warning']]);
  });
});

describe('poseSource', () => {
  const pose = { x: 1, y: 2, theta: 0 };

  it('reads a measured pose as localized, even with a seed still stored', () => {
    expect(poseSource({ livePose: pose, seedPose: pose })).toBe('localized');
  });

  it('reads a seed alone as a seed, never as localized', () => {
    expect(poseSource({ livePose: null, seedPose: pose })).toBe('seed');
  });

  it('reads neither as unknown', () => {
    expect(poseSource({ livePose: null, seedPose: null })).toBe('unknown');
  });
});

describe('speedFraction', () => {
  it('fills the arc by speed over the gauge end', () => {
    expect(speedFraction(0.6, 1.2)).toBeCloseTo(0.5);
  });

  it('reads reverse driving by its magnitude', () => {
    expect(speedFraction(-0.3, 1.2)).toBeCloseTo(0.25);
  });

  it('clamps a speed above the limit to a full arc', () => {
    expect(speedFraction(1.5, 1.2)).toBe(1);
  });

  it('draws nothing without a speed or a usable limit', () => {
    expect(speedFraction(null, 1.2)).toBeNull();
    expect(speedFraction(0.5, null)).toBeNull();
    expect(speedFraction(0.5, 0)).toBeNull();
  });
});

describe('gaugeScale', () => {
  it('ends at the hardware ceiling and marks the limit below it', () => {
    const scale = gaugeScale(0.4, 1.6);
    expect(scale.end).toBe(1.6);
    expect(scale.mark).toBeCloseTo(0.25);
  });

  it('ends at the limit with no mark when the robot announced no ceiling', () => {
    expect(gaugeScale(1.2, null)).toEqual({ end: 1.2, mark: null });
  });

  it('draws no mark when the limit is the ceiling', () => {
    expect(gaugeScale(1.6, 1.6)).toEqual({ end: 1.6, mark: null });
  });

  it('stretches the end to a limit above the ceiling rather than overflowing the arc', () => {
    expect(gaugeScale(2, 1.6)).toEqual({ end: 2, mark: null });
  });

  it('ends at the ceiling alone when no speed limit is reported', () => {
    expect(gaugeScale(null, 1.6)).toEqual({ end: 1.6, mark: null });
    expect(gaugeScale(0, 1.6)).toEqual({ end: 1.6, mark: null });
  });

  it('has no scale when neither is known', () => {
    expect(gaugeScale(null, null)).toEqual({ end: null, mark: null });
    expect(gaugeScale(0, 0)).toEqual({ end: null, mark: null });
  });
});

describe('loadReading', () => {
  it('reads the fleet judgement first, whatever the memory between orders says', () => {
    // Work picked a payload up: the memory is false, the judgement present.
    expect(loadReading('present', false)).toBe('aboard');
    expect(loadReading('absent', true)).toBe('empty');
  });

  it('reads a pick or a drop in hand as handling, never as empty', () => {
    expect(loadReading('unknown', false)).toBe('handling');
  });

  it('falls back to the memory or the sensor on a frame without the judgement', () => {
    expect(loadReading(undefined, true)).toBe('aboard');
    expect(loadReading(undefined, false)).toBe('empty');
    expect(loadReading(undefined, null)).toBeNull();
  });
});

describe('speedText', () => {
  it('prints two decimals without a sign', () => {
    expect(speedText(0.8)).toBe('0.80');
    expect(speedText(-0.25)).toBe('0.25');
  });

  it('prints a dash for an unknown speed', () => {
    expect(speedText(null)).toBe('—');
  });
});
