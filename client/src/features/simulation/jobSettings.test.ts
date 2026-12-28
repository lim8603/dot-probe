import { describe, expect, it } from 'vitest';
import { cancelPercent, readSettings, settingsDraft } from './jobSettings';

const LEFT = { cancel_destination: null, first_firing: null };
const DRAFT = settingsDraft({ cancel_rate: 0, seed: 1 });

describe('scenario settings', () => {
  it.each([0, 0.07, 0.125, 0.29, 1])('a cancel share of %d survives being shown and read back', (cancel_rate) => {
    expect(readSettings(settingsDraft({ cancel_rate, seed: 7 }))).toEqual({ cancel_rate, seed: 7, ...LEFT });
  });

  it('keeps where a refused cancel goes and when orders start, and leaves either out when emptied', () => {
    const job = { cancel_rate: 0, seed: 1, cancel_destination: 'P-9', first_firing: 'spread' as const };
    expect(readSettings(settingsDraft(job))).toEqual(job);
    expect(readSettings({ ...settingsDraft(job), cancelDestination: ' ', firstFiring: '' })).toEqual({ ...job, ...LEFT });
  });

  it('shows the share in percent without a binary tail', () => {
    expect(cancelPercent(0.07)).toBe('7');
    expect(cancelPercent(0.125)).toBe('12.5');
  });

  it.each(['', '-1', '100.1', 'x'])('refuses a cancel share of "%s" percent', (text) => {
    expect(readSettings({ ...DRAFT, cancelPercent: text }).cancel_rate).toBeNull();
  });

  it.each(['', '-1', '1.5', 'x', '9007199254740993'])('refuses the seed "%s"', (seed) => {
    expect(readSettings({ ...DRAFT, seed }).seed).toBeNull();
  });
});
