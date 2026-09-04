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
 * 3개국어 키 정합성.
 *
 * E2E 는 기본 언어(ko) 문구로 화면을 찾는다 — 그래서 **en/zh 는 어떤 테스트도
 * 거치지 않는다**. 키가 하나 빠지면 그 언어에서만 원문 키가 그대로 노출되는데,
 * 그걸 알아채는 유일한 방법이 사람이 언어를 바꿔 보는 것뿐이었다.
 *
 * 여기서는 문구의 내용이 아니라 **구조가 같은지**만 본다: 번역문은 사람이
 * 고치는 것이고, 빠진 키는 기계가 잡아야 한다.
 */

type Json = Record<string, unknown>;

/** 중첩 객체를 `a.b.c` 경로 집합으로 편다. */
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

describe('로케일 키 정합성', () => {
  it.each(NAMESPACES)('%s — ko/en/zh 가 같은 키를 갖는다', (_ns, ko, en, zh) => {
    const koKeys = keyPaths(ko).sort();
    expect(keyPaths(en).sort()).toEqual(koKeys);
    expect(keyPaths(zh).sort()).toEqual(koKeys);
  });

  it.each(NAMESPACES)('%s — 빈 문자열 번역이 없다', (_ns, ko, en, zh) => {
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
