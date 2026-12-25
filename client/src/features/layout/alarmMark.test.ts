import { describe, expect, it } from 'vitest';

import { alarmGradeMark } from '../fleet/robotStatus';
import { alarmGradeRank } from '../fleet/fleetSlice';
import { alarmMarkOf, alarmRingsSvg, alarmTileSrc } from './alarmMark';

const GRADES = ['Caution', 'Warning', 'Danger', 'Emergency', 'Critical'];

describe('alarmMarkOf', () => {
  it('ranks and colours each grade as the alarm list does', () => {
    for (const grade of GRADES) {
      expect(alarmMarkOf(grade)?.rank).toBe(alarmGradeRank(grade));
      expect(alarmMarkOf(grade)?.tone).toBe(alarmGradeMark(grade)?.tone);
    }
  });

  it('names every robot but the ones on a caution', () => {
    expect(GRADES.filter((grade) => !alarmMarkOf(grade)?.named)).toEqual(['Caution']);
  });

  it('rings no two grades alike, colour left out', () => {
    // One colour for all: what is left is the shape. The tag does not count, as it may find no room.
    const shapes = GRADES.map((grade) => alarmRingsSvg({ ...alarmMarkOf(grade)!, tone: '#000000', radius: 14 }, 26));
    expect(new Set(shapes).size).toBe(GRADES.length);
  });

  it('marks nothing without an alarm or for a grade it does not know', () => {
    for (const grade of [null, undefined, 'None', 'Later']) expect(alarmMarkOf(grade)).toBeNull();
  });
});

describe('alarmTileSrc', () => {
  it('tells the two tones apart by shape, not by colour alone', () => {
    const [a, b] = (['warning', 'error'] as const).map((tone) => alarmTileSrc(tone, '#000', '#fff', '#000'));
    expect(a).not.toBe(b);
  });
});
