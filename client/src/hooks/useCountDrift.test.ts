import { describe, expect, it } from 'vitest';
import { shouldReportDrift, type CountDriftState } from './useCountDrift';

const settled: CountDriftState = { total: 4, loading: false, narrowed: false, failed: false, known: 3 };

describe('shouldReportDrift', () => {
  it('reports a settled whole-set count that differs from the parent', () => {
    expect(shouldReportDrift(settled, null)).toBe(true);
  });

  it('stays quiet while the counts agree', () => {
    expect(shouldReportDrift({ ...settled, known: 4 }, null)).toBe(false);
  });

  it('stays quiet while loading, narrowed, failed or with no parent count', () => {
    expect(shouldReportDrift({ ...settled, loading: true }, null)).toBe(false);
    expect(shouldReportDrift({ ...settled, narrowed: true }, null)).toBe(false);
    expect(shouldReportDrift({ ...settled, failed: true }, null)).toBe(false);
    expect(shouldReportDrift({ ...settled, known: undefined }, null)).toBe(false);
  });

  it('reports one count once, so a parent that counts differently does not loop', () => {
    expect(shouldReportDrift(settled, 4)).toBe(false);
    expect(shouldReportDrift({ ...settled, total: 5 }, 4)).toBe(true);
  });
});
