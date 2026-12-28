import { describe, expect, it } from 'vitest';

import type { components } from '../../api/generatedFleet';
import koSolution from '../../locales/ko/solution.json';
import enSolution from '../../locales/en/solution.json';
import zhSolution from '../../locales/zh/solution.json';

/**
 * What decided a boot's quarantine, as the fleet's contract names it. Typed as a record of that
 * name, so a value the fleet adds or drops fails the type check here until the words follow.
 */
const BOOT_FROM: Record<components['schemas']['QuarantineFrom'], true> = { policy: true, default: true };

describe('boot quarantine source words', () => {
  for (const [lng, solution] of [
    ['ko', koSolution],
    ['en', enSolution],
    ['zh', zhSolution],
  ] as const) {
    it(`words exactly the sources the fleet names in ${lng}`, () => {
      expect(Object.keys(solution.detail.policies.bootFrom).sort()).toEqual(Object.keys(BOOT_FROM).sort());
    });
  }
});
