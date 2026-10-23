import { describe, expect, it, vi } from 'vitest';

import { createLiveValue } from './liveValue';

describe('createLiveValue', () => {
  it('tells subscribers of a new value and stops after unsubscribing', () => {
    const live = createLiveValue<number[] | undefined>(undefined);
    const listener = vi.fn();
    const unsubscribe = live.subscribe(listener);
    live.set([1, 2]);
    expect(live.get()).toEqual([1, 2]);
    expect(listener).toHaveBeenCalledTimes(1);
    unsubscribe();
    live.set([3, 4]);
    expect(listener).toHaveBeenCalledTimes(1);
  });

  it('keeps set usable as a detached callback', () => {
    const live = createLiveValue(0);
    const { set } = live;
    set(5);
    expect(live.get()).toBe(5);
  });
});
