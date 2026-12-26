import { describe, expect, it } from 'vitest';
import { cancelPercent, readSettings, settingsDraft } from './jobSettings';

describe('scenario settings', () => {
  it.each([0, 0.07, 0.125, 0.29, 1])('a cancel share of %d survives being shown and read back', (cancel_rate) => {
    expect(readSettings(settingsDraft({ cancel_rate, seed: 7 }))).toEqual({ cancel_rate, seed: 7 });
  });

  it('shows the share in percent without a binary tail', () => {
    expect(cancelPercent(0.07)).toBe('7');
    expect(cancelPercent(0.125)).toBe('12.5');
  });

  it.each(['', '-1', '100.1', 'x'])('refuses a cancel share of "%s" percent', (text) => {
    expect(readSettings({ cancelPercent: text, seed: '1' }).cancel_rate).toBeNull();
  });

  it.each(['', '-1', '1.5', 'x', '9007199254740993'])('refuses the seed "%s"', (seed) => {
    expect(readSettings({ cancelPercent: '0', seed }).seed).toBeNull();
  });
});
