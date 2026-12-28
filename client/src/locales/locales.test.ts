import { describe, expect, it } from 'vitest';

import koCommon from './ko/common.json';
import enCommon from './en/common.json';
import zhCommon from './zh/common.json';
import koFleet from './ko/fleet.json';
import enFleet from './en/fleet.json';
import zhFleet from './zh/fleet.json';
import koAuth from './ko/auth.json';
import enAuth from './en/auth.json';
import zhAuth from './zh/auth.json';
import koSolution from './ko/solution.json';
import enSolution from './en/solution.json';
import zhSolution from './zh/solution.json';
import koSimulation from './ko/simulation.json';
import enSimulation from './en/simulation.json';
import zhSimulation from './zh/simulation.json';

/**
 * Key parity across the three languages.
 *
 * E2E finds screens by default-language (ko) text, so **no test ever goes through en or zh**. A
 * missing key shows the raw key only in that language, and the only way to notice was a person
 * switching languages.
 *
 * This checks only that the **structure matches**, not the wording: people fix translations,
 * machines must catch missing keys.
 */

type Json = Record<string, unknown>;

/** Flattens a nested object into a set of `a.b.c` paths. */
function keyPaths(value: Json, prefix = ''): string[] {
  return Object.entries(value).flatMap(([key, child]) => {
    const path = prefix ? `${prefix}.${key}` : key;
    return child !== null && typeof child === 'object' && !Array.isArray(child)
      ? keyPaths(child as Json, path)
      : [path];
  });
}

const NAMESPACES: Array<[string, Json, Json, Json]> = [
  ['common', koCommon, enCommon, zhCommon],
  ['fleet', koFleet, enFleet, zhFleet],
  ['auth', koAuth, enAuth, zhAuth],
  ['solution', koSolution, enSolution, zhSolution],
  ['simulation', koSimulation, enSimulation, zhSimulation],
];

describe('the words of the Korean screens', () => {
  // People who work where the product runs take the first word badly; the second names no page or group.
  it.each(['현장', '기준정보'])('do not say %s', (word) => {
    for (const [ns, ko] of NAMESPACES) expect(JSON.stringify(ko).includes(word), ns).toBe(false);
  });
});

describe('locale key parity', () => {
  it.each(NAMESPACES)('%s: ko/en/zh have the same keys', (_ns, ko, en, zh) => {
    const koKeys = keyPaths(ko).sort();
    expect(keyPaths(en).sort()).toEqual(koKeys);
    expect(keyPaths(zh).sort()).toEqual(koKeys);
  });

  it.each(NAMESPACES)('%s: no empty-string translations', (_ns, ko, en, zh) => {
    for (const bundle of [ko, en, zh]) {
      const empty = keyPaths(bundle).filter((path) => {
        const value = path
          .split('.')
          .reduce<unknown>((acc, key) => (acc as Json)?.[key], bundle);
        return typeof value === 'string' && value.trim() === '';
      });
      expect(empty).toEqual([]);
    }
  });
});
