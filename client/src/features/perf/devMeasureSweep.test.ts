import { afterEach, describe, expect, it, vi } from 'vitest';

import { DEV_MEASURE_SWEEP_MS, startDevMeasureSweep } from './devMeasureSweep';

describe('development measure sweep', () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it('clears the timing measures every interval until stopped', () => {
    vi.useFakeTimers();
    const perf = { clearMeasures: vi.fn() };
    const stop = startDevMeasureSweep(perf);
    expect(perf.clearMeasures).not.toHaveBeenCalled();
    vi.advanceTimersByTime(DEV_MEASURE_SWEEP_MS);
    expect(perf.clearMeasures).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(DEV_MEASURE_SWEEP_MS * 2);
    expect(perf.clearMeasures).toHaveBeenCalledTimes(3);
    stop();
    vi.advanceTimersByTime(DEV_MEASURE_SWEEP_MS * 2);
    expect(perf.clearMeasures).toHaveBeenCalledTimes(3);
  });
});
