import { describe, expect, it } from 'vitest';
import eventSource from '../../../core/probe-event/src/event.rs?raw';

import koFleet from './ko/fleet.json';
import enFleet from './en/fleet.json';
import zhFleet from './zh/fleet.json';
import { withoutComments } from './rustSource';

/**
 * The event kinds the fleet sends, read from `ProbeEvent::type_name` in its own source: the name
 * each variant goes out under. A source where that match cannot be found throws rather than
 * reading no kinds.
 */
function eventKinds(text: string): string[] {
  const source = withoutComments(text);
  const start = source.indexOf('pub fn type_name(&self)');
  const end = start < 0 ? -1 : source.indexOf('\n    }\n', start);
  if (end < 0) throw new Error('ProbeEvent::type_name not found in the event source');
  return [...source.slice(start, end).matchAll(/=>\s*"([A-Za-z]+)"/g)].map((m) => m[1]);
}

/** Headlines the console words for itself: an alarm the server files outside the alarm lane. */
const CONSOLE_ONLY = ['AlarmNoted'];

/**
 * Every event kind the fleet sends has a headline in every language, and no headline is left for a
 * kind the fleet no longer sends. A kind without one reads as its bare name; a headline without a
 * kind is a key nothing reads.
 */
describe('fleet event headlines', () => {
  const kinds = eventKinds(eventSource);

  it('reads the kinds', () => {
    expect(kinds.length).toBeGreaterThan(15);
    expect(kinds).toContain('AlarmRaised');
  });

  for (const [lng, fleet] of [
    ['ko', koFleet],
    ['en', enFleet],
    ['zh', zhFleet],
  ] as const) {
    it(`words exactly the kinds the fleet sends in ${lng}`, () => {
      const keys = Object.keys(fleet.event);
      expect(kinds.filter((kind) => !keys.includes(kind))).toEqual([]);
      expect(keys.filter((key) => !kinds.includes(key) && !CONSOLE_ONLY.includes(key))).toEqual([]);
    });
  }
});
