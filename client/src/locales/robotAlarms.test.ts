import { describe, expect, it } from 'vitest';
import catalogSource from '../../../core/probe-robot/src/alarm.rs?raw';

import koFleet from './ko/fleet.json';
import enFleet from './en/fleet.json';
import zhFleet from './zh/fleet.json';
import { withoutComments } from './rustSource';

/**
 * Every code of the robot alarm catalogue has a sentence in every language.
 *
 * The robot sends an alarm as its code with an empty message and leaves the wording to the
 * console, so a code without a sentence reaches the operator as its bare name. The catalogue is
 * the robot's own source, read as text without its comments: a code added there fails here until
 * it is worded, and one in a comment is not read. A source whose catalogue cannot be found throws
 * rather than reading the rest of the file.
 */
function catalogCodes(text: string): string[] {
  const source = withoutComments(text);
  const start = source.indexOf('catalog! {');
  const end = start < 0 ? -1 : source.indexOf('\n}\n', start);
  if (end < 0) throw new Error('catalog! not found in the robot alarm source');
  const body = source.slice(start, end);
  return [...body.matchAll(/^\s*([A-Z0-9_]+)\s*=\s*\w+,\s*\w+,\s*\w+/gm)].map((m) => m[1]);
}

describe('robot alarm wording', () => {
  const codes = catalogCodes(catalogSource);

  it('reads the catalogue', () => {
    expect(codes.length).toBeGreaterThan(100);
    expect(codes).toContain('RT_TICKS_LATE');
  });

  for (const [lng, fleet] of [
    ['ko', koFleet],
    ['en', enFleet],
    ['zh', zhFleet],
  ] as const) {
    it(`words every catalogue code in ${lng}`, () => {
      const messages = fleet.alarm.message as Record<string, string>;
      expect(codes.filter((code) => !messages[code])).toEqual([]);
    });
  }
});
