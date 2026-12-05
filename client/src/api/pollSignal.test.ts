import { afterEach, describe, expect, it, vi } from 'vitest';
import { pollEvery, pollSignal, readDeadlineMs, timedOut } from './pollSignal';

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

/**
 * A read that answers after `ms` (never, when `ms` is `Infinity`), or rejects with the signal's
 * reason once it aborts.
 */
function answerAfter(ms: number, signal: AbortSignal): Promise<void> {
  return new Promise<void>((resolve, reject) => {
    // A delay past 2^31 - 1 ms fires at once, so a read that never answers sets no timer.
    const timer = Number.isFinite(ms) ? setTimeout(resolve, ms) : undefined;
    signal.addEventListener('abort', () => {
      clearTimeout(timer);
      reject(signal.reason as Error);
    });
  });
}

describe('pollSignal', () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it('stays open within the period', () => {
    expect(pollSignal(1_000).aborted).toBe(false);
  });

  it('lets a read that answers a little after its period land', async () => {
    const signal = pollSignal(100);
    await wait(150);
    expect(signal.aborted).toBe(false);
  });

  it('keeps the deadline apart from the period, with a floor', () => {
    expect(readDeadlineMs(3_000)).toBe(10_000);
    expect(readDeadlineMs(15_000)).toBe(30_000);
  });

  it('aborts a read still open at its deadline', async () => {
    vi.useFakeTimers();
    const signal = pollSignal(3_000);
    await vi.advanceTimersByTimeAsync(readDeadlineMs(3_000) - 1);
    expect(signal.aborted).toBe(false);
    await vi.advanceTimersByTimeAsync(1);
    expect(signal.aborted).toBe(true);
    expect(timedOut(signal)).toBe(true);
  });

  it('aborts with the caller, before the deadline', () => {
    const caller = new AbortController();
    const signal = pollSignal(1_000, caller.signal);
    caller.abort();
    expect(signal.aborted).toBe(true);
    expect(timedOut(signal)).toBe(false);
  });
});

describe('pollEvery', () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it('lands a read slower than its period every round, one read at a time', async () => {
    vi.useFakeTimers();
    const left = new AbortController();
    let open = 0;
    let most = 0;
    let landed = 0;
    let cut = 0;
    pollEvery(3_000, left.signal, async (signal) => {
      open += 1;
      most = Math.max(most, open);
      try {
        await answerAfter(3_200, signal);
        landed += 1;
      } catch {
        cut += 1;
      } finally {
        open -= 1;
      }
    });
    await vi.advanceTimersByTimeAsync(32_000);
    left.abort();
    expect(most).toBe(1);
    expect(cut).toBe(0);
    // Back to back at 3.2 s each: ten rounds in 32 s.
    expect(landed).toBe(10);
  });

  it('keeps the period when reads answer quickly', async () => {
    vi.useFakeTimers();
    const left = new AbortController();
    const starts: number[] = [];
    pollEvery(3_000, left.signal, async (signal) => {
      starts.push(Date.now());
      await answerAfter(500, signal);
    });
    await vi.advanceTimersByTimeAsync(9_100);
    left.abort();
    expect(starts.map((at) => at - starts[0])).toEqual([0, 3_000, 6_000, 9_000]);
  });

  it('cuts a read the server never answers at its deadline, and only then asks again', async () => {
    vi.useFakeTimers();
    const left = new AbortController();
    const starts: number[] = [];
    let open = 0;
    let most = 0;
    let timeouts = 0;
    pollEvery(3_000, left.signal, async (signal) => {
      starts.push(Date.now());
      open += 1;
      most = Math.max(most, open);
      try {
        await answerAfter(Infinity, signal);
      } catch {
        if (timedOut(signal)) timeouts += 1;
      } finally {
        open -= 1;
      }
    });
    await vi.advanceTimersByTimeAsync(25_000);
    left.abort();
    expect(most).toBe(1);
    expect(timeouts).toBe(2);
    expect(starts.map((at) => at - starts[0])).toEqual([0, 10_000, 20_000]);
  });

  it('keeps its pace when the wall clock is set back between rounds', async () => {
    vi.useFakeTimers();
    const left = new AbortController();
    const round = vi.fn((signal: AbortSignal) => answerAfter(1_000, signal));
    pollEvery(3_000, left.signal, round);
    await vi.advanceTimersByTimeAsync(500);
    // The PC's clock is set back an hour while the first read is out.
    vi.setSystemTime(Date.now() - 3_600_000);
    await vi.advanceTimersByTimeAsync(2_600);
    left.abort();
    expect(round).toHaveBeenCalledTimes(2);
  });

  it('waits a period before the first read when asked to', async () => {
    vi.useFakeTimers();
    const left = new AbortController();
    const round = vi.fn(() => Promise.resolve());
    pollEvery(5_000, left.signal, round, { now: false });
    await vi.advanceTimersByTimeAsync(4_999);
    expect(round).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(round).toHaveBeenCalledTimes(1);
    left.abort();
  });

  it('stops asking once the caller leaves, and aborts the read in flight', async () => {
    vi.useFakeTimers();
    const left = new AbortController();
    const signals: AbortSignal[] = [];
    pollEvery(3_000, left.signal, async (signal) => {
      signals.push(signal);
      await answerAfter(1_000, signal).catch(() => undefined);
    });
    await vi.advanceTimersByTimeAsync(500);
    left.abort();
    expect(signals[0].aborted).toBe(true);
    expect(timedOut(signals[0])).toBe(false);
    await vi.advanceTimersByTimeAsync(30_000);
    expect(signals).toHaveLength(1);
  });

  it('brings the next read forward when asked soon, never beside one still open', async () => {
    vi.useFakeTimers();
    const left = new AbortController();
    const starts: number[] = [];
    let open = 0;
    let most = 0;
    const poll = pollEvery(10_000, left.signal, async (signal) => {
      starts.push(Date.now());
      open += 1;
      most = Math.max(most, open);
      try {
        await answerAfter(4_000, signal);
      } finally {
        open -= 1;
      }
    });
    // Three asks while the first read is out: one more read, as soon as it lands.
    await vi.advanceTimersByTimeAsync(1_000);
    poll.soon();
    poll.soon();
    await vi.advanceTimersByTimeAsync(1_000);
    poll.soon();
    await vi.advanceTimersByTimeAsync(2_000);
    expect(starts.map((at) => at - starts[0])).toEqual([0, 4_000]);
    // An ask between reads starts one at once, and the pace runs on from it.
    await vi.advanceTimersByTimeAsync(5_000);
    poll.soon();
    await vi.advanceTimersByTimeAsync(10_100);
    left.abort();
    expect(most).toBe(1);
    expect(starts.map((at) => at - starts[0])).toEqual([0, 4_000, 9_000, 19_000]);
  });

  it('starts nothing when asked soon after the caller left', async () => {
    vi.useFakeTimers();
    const left = new AbortController();
    const round = vi.fn(() => Promise.resolve());
    const poll = pollEvery(3_000, left.signal, round);
    left.abort();
    poll.soon();
    await vi.advanceTimersByTimeAsync(10_000);
    expect(round).toHaveBeenCalledTimes(1);
  });

  it('keeps asking after a round that throws', async () => {
    vi.useFakeTimers();
    const left = new AbortController();
    const round = vi.fn(() => Promise.reject(new Error('down')));
    pollEvery(1_000, left.signal, round);
    await vi.advanceTimersByTimeAsync(2_100);
    left.abort();
    expect(round).toHaveBeenCalledTimes(3);
  });
});
