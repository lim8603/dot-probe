import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  DEFAULT_WINDOW_MINUTES,
  clampWindow,
  completionRate,
  storeWindow,
  storedWindow,
  windowParts,
} from './throughputWindow';

describe('throughputWindow', () => {
  const data = new Map<string, string>();
  beforeEach(() => {
    data.clear();
    vi.stubGlobal('localStorage', {
      getItem: (k: string) => data.get(k) ?? null,
      setItem: (k: string, v: string) => void data.set(k, v),
    });
  });
  afterEach(() => vi.unstubAllGlobals());

  it('keeps a window within what the fleet accepts, in whole minutes', () => {
    expect(clampWindow(5)).toBe(10);
    expect(clampWindow(90.4)).toBe(90);
    expect(clampWindow(5000)).toBe(1440);
    expect(clampWindow(Number.NaN)).toBe(DEFAULT_WINDOW_MINUTES);
  });

  it('remembers the chosen window and starts at an hour without one', () => {
    expect(storedWindow()).toBe(60);
    storeWindow(240);
    expect(storedWindow()).toBe(240);
    data.set('probe.fleet.throughputWindowMinutes', 'junk');
    expect(storedWindow()).toBe(DEFAULT_WINDOW_MINUTES);
  });

  it('starts at the default where the browser keeps no storage', () => {
    vi.unstubAllGlobals();
    vi.stubGlobal('localStorage', undefined);
    expect(storedWindow()).toBe(DEFAULT_WINDOW_MINUTES);
    expect(() => storeWindow(120)).not.toThrow();
  });

  it('reads whole hours as hours and the rest as minutes', () => {
    expect(windowParts(120)).toEqual({ unit: 'hours', n: 2 });
    expect(windowParts(90)).toEqual({ unit: 'minutes', n: 90 });
  });

  it('has no rate without orders received, and may pass 1 when earlier orders finish', () => {
    expect(completionRate(0, 3)).toBeNull();
    expect(completionRate(8, 6)).toBe(0.75);
    expect(completionRate(4, 5)).toBe(1.25);
  });
});
