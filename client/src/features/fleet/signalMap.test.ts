import { describe, expect, it } from 'vitest';

import i18n from '../../i18n';
import '../../locales/testSetup';
import { alarmSentence } from './alarmText';
import { mediaOf, mediumShown, nodeNear, rateText, type SignalCells } from './signalMap';

const cellsOf = (...media: string[]) => ({ cells: media.map((medium) => ({ medium })) }) as unknown as SignalCells;

describe('the signal map', () => {
  it('offers the media it has, in one order, and shows one of them at a time', () => {
    expect(mediaOf(null)).toEqual([]);
    const media = mediaOf(cellsOf('unknown', 'cellular', 'wifi', 'cellular'));
    expect(media).toEqual(['wifi', 'cellular', 'unknown']);
    expect(mediumShown(media, null)).toBe('wifi');
    expect(mediumShown(media, 'cellular')).toBe('cellular');
    // Picked before, and gone from the days shown now.
    expect(mediumShown(['wifi'], 'cellular')).toBe('wifi');
    expect(mediumShown([], 'wifi')).toBeNull();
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
