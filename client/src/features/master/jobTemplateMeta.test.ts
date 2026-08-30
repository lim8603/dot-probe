import { describe, expect, it } from 'vitest';

import {
  type SkeletonStep,
  isStepValid,
  parseSkeleton,
  serializeSkeleton,
  targetHasEmptyPlaceholder,
} from './jobTemplateMeta';

const step = (over: Partial<SkeletonStep>): SkeletonStep => ({
  key: 'k',
  kind: 'Primitive',
  action: 'navigate',
  pack_id: '',
  target: '',
  raw: {},
  ...over,
});

describe('parseSkeleton', () => {
  it('reads a step target (literal id or {slot}) from the server skeleton', () => {
    const steps = parseSkeleton([
      { kind: 'Primitive', action: 'navigate', target: '{station}' },
      { kind: 'Primitive', action: 'drop', target: 'N-DOCK' },
    ]);
    expect(steps.map((s) => s.target)).toEqual(['{station}', 'N-DOCK']);
  });

  it('treats a missing target as an empty string', () => {
    const steps = parseSkeleton([{ kind: 'Primitive', action: 'navigate' }]);
    expect(steps[0].target).toBe('');
  });
});

describe('serializeSkeleton', () => {
  it('writes a trimmed target and omits it when empty', () => {
    const out = serializeSkeleton([
      step({ target: '  {station}  ' }),
      step({ action: 'drop', target: '' }),
    ]) as Record<string, unknown>[];
    expect(out[0].target).toBe('{station}');
    expect('target' in out[1]).toBe(false);
  });

  // 편집기가 안 보는 원본 필드(params 등)는 target 을 넣어도 그대로 살아 남는다.
  it('preserves untouched raw fields alongside the target', () => {
    const out = serializeSkeleton([
      step({ target: '{a}', raw: { kind: 'Primitive', action: 'navigate', params: { speed: 1 } } }),
    ]) as Record<string, unknown>[];
    expect(out[0].params).toEqual({ speed: 1 });
    expect(out[0].target).toBe('{a}');
  });
});

describe('empty-slot validation (mirrors the server 422)', () => {
  it('flags an empty {} placeholder in a target', () => {
    expect(targetHasEmptyPlaceholder('{}')).toBe(true);
    expect(targetHasEmptyPlaceholder('{station}')).toBe(false);
    expect(targetHasEmptyPlaceholder('N-DOCK')).toBe(false);
    expect(targetHasEmptyPlaceholder('a{')).toBe(false); // 짝 없는 '{' 는 리터럴
  });

  it('makes a step invalid when its target has an empty slot', () => {
    expect(isStepValid(step({ target: '{station}' }))).toBe(true);
    expect(isStepValid(step({ target: '{}' }))).toBe(false);
  });
});
