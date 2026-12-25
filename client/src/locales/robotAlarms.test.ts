import { describe, expect, it } from 'vitest';
import catalogSource from '../../../core/probe-robot/src/alarm.rs?raw';
import vda5050Source from '../../../plugins/adapters/interfaces/probe-fleet-interface-vda5050/src/link.rs?raw';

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

/** The alarm codes the VDA 5050 interface raises for a robot, from its own constants. */
function vda5050Codes(text: string): string[] {
  return [...withoutComments(text).matchAll(/\bconst [A-Z_]+: &str\s*=\s*"(VDA5050_[A-Z_]+)";/g)].map((m) => m[1]);
}

describe('VDA 5050 alarm wording', () => {
  const codes = vda5050Codes(vda5050Source);

  it('reads every code the source names', () => {
    expect(codes).toContain('VDA5050_NO_FACTSHEET');
    // A code written any other way than as such a constant would go unread.
    const quoted = withoutComments(vda5050Source).match(/"VDA5050_[A-Z_]+"/g) ?? [];
    expect([...new Set(quoted.map((code) => code.slice(1, -1)))].sort()).toEqual([...codes].sort());
  });

  for (const [lng, fleet] of [
    ['ko', koFleet],
    ['en', enFleet],
    ['zh', zhFleet],
  ] as const) {
    it(`words every code in ${lng}`, () => {
      const messages = fleet.alarm.message as Record<string, string>;
      expect(codes.filter((code) => !messages[code])).toEqual([]);
    });
  }
});
