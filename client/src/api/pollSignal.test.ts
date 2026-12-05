import { describe, expect, it } from 'vitest';
import { pollSignal, timedOut } from './pollSignal';

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

describe('pollSignal', () => {
  it('stays open within the period', () => {
    expect(pollSignal(1_000).aborted).toBe(false);
  });

  it('aborts a read that outlives its period', async () => {
    const signal = pollSignal(20);
    await wait(60);
    expect(signal.aborted).toBe(true);
    expect((signal.reason as DOMException).name).toBe('TimeoutError');
  });

  it('aborts with the caller, before the period', () => {
    const caller = new AbortController();
    const signal = pollSignal(1_000, caller.signal);
    caller.abort();
    expect(signal.aborted).toBe(true);
    expect(timedOut(signal)).toBe(false);
  });

  it('tells a round cut at its period from a caller that left', async () => {
    const signal = pollSignal(20, new AbortController().signal);
    expect(timedOut(signal)).toBe(false);
    await wait(60);
    expect(timedOut(signal)).toBe(true);
  });
});
