import { describe, expect, it } from 'vitest';

import { byGroupThenName, consoleUrlsOf } from './useLiveSolutions';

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
