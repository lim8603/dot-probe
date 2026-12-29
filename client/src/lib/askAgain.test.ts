import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { ASK_AGAIN_AFTER_MS, askAgain } from './askAgain';

describe('askAgain', () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it('asks once for what comes', async () => {
    const load = vi.fn(() => Promise.resolve('here'));
    await expect(askAgain(load)).resolves.toBe('here');
    expect(load).toHaveBeenCalledTimes(1);
  });

  it('rides out one failure, after a pause', async () => {
    const load = vi.fn<() => Promise<string>>().mockRejectedValueOnce(new Error('refused')).mockResolvedValue('here');
    const asked = askAgain(load);
    await vi.advanceTimersByTimeAsync(ASK_AGAIN_AFTER_MS[0] - 1);
    expect(load).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(1);
    await expect(asked).resolves.toBe('here');
    expect(load).toHaveBeenCalledTimes(2);
  });

  it('gives up within seconds on what never comes, with the last failure, and asks no more', async () => {
    let times = 0;
    const load = vi.fn(() => Promise.reject(new Error(`refused ${(times += 1)}`)));
    const asked = askAgain(load).catch((error: Error) => error.message);
    await vi.advanceTimersByTimeAsync(3_000);
    await expect(asked).resolves.toBe('refused 3');
    await vi.advanceTimersByTimeAsync(60_000);
    expect(load).toHaveBeenCalledTimes(3);
  });
});
