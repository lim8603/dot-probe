import { afterEach, describe, expect, it, vi } from 'vitest';

import {
  byGroupThenName,
  consoleUrlsOf,
  loadPickedLive,
  PICKED_LIVE_KEY,
  pickLive,
  savePickedLive,
  type LiveSolution,
} from './useLiveSolutions';

const DEFAULTS = ['ws://default/ws'];

describe('consoleUrlsOf', () => {
  it('uses the floor fleet URLs, main first', () => {
    expect(consoleUrlsOf({ urls: ['ws://main/ws', 'ws://backup/ws'] }, DEFAULTS)).toEqual([
      'ws://main/ws',
      'ws://backup/ws',
    ]);
  });

  it('falls back to the console fleet address when the solution chose no install', () => {
    expect(consoleUrlsOf({ urls: [] }, DEFAULTS)).toEqual(DEFAULTS);
    expect(consoleUrlsOf({ urls: [' '] }, DEFAULTS)).toEqual(DEFAULTS);
  });

  it('knows nothing when the lookup failed, rather than borrowing another floor\'s fleet', () => {
    expect(consoleUrlsOf(null, DEFAULTS)).toBeNull();
  });
});

describe('byGroupThenName', () => {
  it('puts live solutions first, then simulations, by name within each', () => {
    const rows = [
      { lifecycle: 'draft', name: 'a-sim' },
      { lifecycle: 'live', name: 'z-live' },
      { lifecycle: 'draft', name: 'b-sim' },
      { lifecycle: 'live', name: 'b-live' },
    ];
    expect([...rows].sort(byGroupThenName).map((r) => r.name)).toEqual(['b-live', 'z-live', 'a-sim', 'b-sim']);
  });
});

describe('remembered floor pick', () => {
  afterEach(() => vi.unstubAllGlobals());

  function memoryStorage() {
    const data = new Map<string, string>();
    return {
      getItem: (k: string) => data.get(k) ?? null,
      setItem: (k: string, v: string) => void data.set(k, v),
      removeItem: (k: string) => void data.delete(k),
      data,
    };
  }

  const floor = (id: string): LiveSolution => ({
    id,
    name: id,
    lifecycle: 'live',
    mapId: 'm',
    mapVersionId: null,
    consoleUrls: [],
    consoleError: null,
  });

  it('returns to the floor picked last, and falls back when it no longer runs', () => {
    const storage = memoryStorage();
    vi.stubGlobal('localStorage', storage);
    savePickedLive('b');
    expect(storage.data.get(PICKED_LIVE_KEY)).toBe('b');
    expect(pickLive([floor('a'), floor('b')], loadPickedLive())?.id).toBe('b');
    expect(pickLive([floor('a')], loadPickedLive())?.id).toBe('a');
  });

  it('opens on a floor whose fleet address is known before one that would stay offline', () => {
    vi.stubGlobal('localStorage', memoryStorage());
    const unknown: LiveSolution = { ...floor('a'), consoleUrls: null };
    expect(pickLive([unknown, floor('b')], loadPickedLive())?.id).toBe('b');
    // A picked floor stays picked even when its address is unknown: the screen then says so.
    expect(pickLive([unknown, floor('b')], 'a')?.id).toBe('a');
    expect(pickLive([unknown], loadPickedLive())?.id).toBe('a');
  });

  it('forgets the pick when it is cleared', () => {
    vi.stubGlobal('localStorage', memoryStorage());
    savePickedLive('b');
    savePickedLive(null);
    expect(loadPickedLive()).toBeNull();
  });

  it('remembers nothing when storage is blocked', () => {
    const blocked = () => {
      throw new Error('blocked');
    };
    vi.stubGlobal('localStorage', { getItem: blocked, setItem: blocked, removeItem: blocked });
    expect(() => savePickedLive('b')).not.toThrow();
    expect(loadPickedLive()).toBeNull();
  });
});
