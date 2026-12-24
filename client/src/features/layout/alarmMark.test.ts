import { describe, expect, it } from 'vitest';

import { alarmGradeMark } from '../fleet/robotStatus';
import { alarmGradeRank } from '../fleet/fleetSlice';
import { alarmMarkOf, alarmTileSrc } from './alarmMark';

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
