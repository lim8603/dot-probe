import { afterEach, describe, expect, it, vi } from 'vitest';

import i18n from '../../i18n';
import '../../locales/testSetup';
import { alarmSentence } from './alarmText';
import { fetchSignalMap, mediumShown, nodeNear, rateText, type MediumMap } from './signalMap';

afterEach(() => vi.unstubAllGlobals());

/** Answers as a fleet that heard the media of `since`, each first at its time, and returns what is asked of it. */
function heardSince(since: Record<string, number>): string[] {
  const asked: string[] = [];
  vi.stubGlobal('fetch', (input: RequestInfo | URL) => {
    const url = new URL(String(input), 'http://fleet');
    asked.push(url.pathname.split('/').at(-1) + url.search);
    const medium = url.searchParams.get('medium');
    const first = medium === null ? Math.min(...Object.values(since)) : (since[medium] ?? null);
    const window = { every_secs: 600, observed_since_ms: first };
    return Promise.resolve(
      Response.json({ window, cells: [], total_cells: first === null ? 0 : 3, zones: [], total_zones: 0, drops: [], more: false }),
    );
  });
  return asked;
}

describe('the signal map', () => {
  it('shows one medium at a time, the one picked while the map has it', () => {
    const [wifi, cellular] = ['wifi', 'cellular'].map((medium) => ({ medium }) as MediumMap);
    expect(mediumShown([wifi, cellular], null)).toBe(wifi);
    expect(mediumShown([wifi, cellular], 'cellular')).toBe(cellular);
    // Picked before, and gone from the days shown now.
    expect(mediumShown([wifi], 'cellular')).toBe(wifi);
    expect(mediumShown([], 'wifi')).toBeNull();
  });

  it('has of each medium what the fleet tells of that one, and offers only those heard, in one order', async () => {
    const asked = heardSince({ cellular: 2_000, wifi: 1_000 });
    const map = await fetchSignalMap(7, false, 'token', new AbortController().signal);
    expect(map.everySecs).toBe(600);
    expect(map.media.map(({ medium, cells }) => [medium, cells.window.observed_since_ms])).toEqual([
      ['wifi', 1_000],
      ['cellular', 2_000],
    ]);
    expect(asked.sort()).toEqual([
      'cells?days=7&medium=cellular',
      'cells?days=7&medium=unknown',
      'cells?days=7&medium=wifi',
      'zones?days=7&medium=cellular',
      'zones?days=7&medium=wifi',
    ]);
  });

  it('asks where reports broke off, of each medium heard, only when that is to be shown', async () => {
    const asked = heardSince({ cellular: 2_000 });
    const map = await fetchSignalMap(30, true, 'token', new AbortController().signal);
    expect(map.media.map(({ drops }) => drops?.more)).toEqual([false]);
    expect(asked.filter((path) => path.startsWith('drops'))).toEqual(['drops?days=30&medium=cellular']);
  });

  it('is an empty map, not a failed one, on a floor nothing was heard on', async () => {
    heardSince({});
    expect(await fetchSignalMap(7, true, 'token', new AbortController().signal)).toEqual({ everySecs: 600, media: [] });
  });

  it('names the place by the nearest node, by its label where it has one', () => {
    const node = (id: string, x: number, label?: string) => ({ id, label, position: { x, y: 0, theta: 0 }, constraints: [] });
    const doc = { nodes: [node('N-1', 0), node('N-2', 10, 'Dock 2')] };
    expect(nodeNear(doc, 2, 1)).toBe('N-1');
    expect(nodeNear(doc, 8, 1)).toBe('Dock 2');
    expect(nodeNear({ nodes: [] }, 0, 0)).toBeNull();
  });

  it('does not show a low rate as none', () => {
    expect([0, 0.04, 0.26, 3, 12.4].map(rateText)).toEqual(['0', '< 0.1', '0.3', '3', '12']);
  });

  it('words a new dead zone in every language, with its medium by name', () => {
    const params = { medium: 'cellular', x: '12.0', y: '4.0', area_m2: '16' };
    for (const lng of ['ko', 'en', 'zh']) {
      const said = alarmSentence(i18n.getFixedT(lng, 'fleet'), 'signal_dead_zone_found', params, 'server words')!;
      expect(said, lng).toMatch(/12\.0.*4\.0.*16/);
      expect(said, lng).not.toMatch(/cellular|\{\{|server words/);
    }
  });
});
