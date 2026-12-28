import { describe, expect, it } from 'vitest';
import i18n from '../../i18n';
import { speedCapMark, speedCapValue } from './speedCap';

type FleetT = Parameters<typeof speedCapValue>[0];
const tOf = (lng: string) => i18n.getFixedT(lng, 'fleet') as unknown as FleetT;

describe('speedCapMark', () => {
  it('marks a robot the fleet slows apart from one its cap stands, and leaves one without a cap unmarked', () => {
    expect(speedCapMark(0.6)).toBe('slowed');
    expect(speedCapMark(0)).toBe('stood');
    expect(speedCapMark(null)).toBeNull();
    expect(speedCapMark(undefined)).toBeNull();
  });
});

describe('speedCapValue', () => {
  it('says the cap in m/s, and a cap of zero as standing rather than as a speed, in every language', () => {
    for (const lng of ['ko', 'en', 'zh']) {
      const t = tOf(lng);
      expect(speedCapValue(t, 0.6)).toContain('0.60');
      const stood = speedCapValue(t, 0);
      expect(stood).not.toContain('m/s');
      expect(stood).not.toContain('popup.');
      expect(t('popup.speedCap')).not.toContain('popup.');
    }
  });
});
