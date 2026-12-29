import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { ASK_AGAIN_AFTER_MS, ASK_ANEW_AFTER_MS, askAgain, askUntilHere, NoUseAskingAgain } from './askAgain';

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

describe('askUntilHere', () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it('goes on now and then until it comes, and stops for what is gone', async () => {
    const failed = vi.fn();
    const load = vi.fn<() => Promise<string>>().mockRejectedValueOnce(new Error('silent')).mockRejectedValueOnce(new Error('silent'));
    load.mockResolvedValue('here');
    const asked = askUntilHere(load, failed);
    await vi.advanceTimersByTimeAsync(2 * ASK_ANEW_AFTER_MS);
    await expect(asked).resolves.toBe('here');
    expect([load.mock.calls.length, failed.mock.calls.length]).toEqual([3, 2]);

    const gone = vi.fn(() => Promise.reject(new NoUseAskingAgain('404')));
    await expect(askUntilHere(gone, failed)).rejects.toThrow('404');
    expect(gone).toHaveBeenCalledTimes(1);
  });
});
