import { describe, expect, it } from 'vitest';

import { consoleUrlsOf } from './useLiveSolutions';

const DEFAULTS = ['ws://default/ws'];

describe('consoleUrlsOf', () => {
  it('uses the floor fleet URLs, main first', () => {
    expect(consoleUrlsOf({ urls: ['ws://main/ws', 'ws://backup/ws'] }, DEFAULTS)).toEqual([
      'ws://main/ws',
      'ws://backup/ws',
    ]);
  });

  it('falls back to the default fleet when the solution chose no install', () => {
    expect(consoleUrlsOf({ urls: [] }, DEFAULTS)).toEqual(DEFAULTS);
    expect(consoleUrlsOf({ urls: [' '] }, DEFAULTS)).toEqual(DEFAULTS);
  });

  it('knows nothing when the lookup failed, rather than borrowing another floor\'s fleet', () => {
    expect(consoleUrlsOf(null, DEFAULTS)).toBeNull();
  });
});
