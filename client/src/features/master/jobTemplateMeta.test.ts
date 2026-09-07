import { describe, expect, it } from 'vitest';

import {
  type SkeletonStep,
  TemplateFileError,
  isStepValid,
  parseSkeleton,
  parseTemplateFile,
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

describe('parseTemplateFile — 골격 파일(JSON) 왕복', () => {
  const problem = (text: string) => {
    try {
      parseTemplateFile(text);
    } catch (e) {
      return e instanceof TemplateFileError ? e.problem : 'other';
    }
    return 'none';
  };

  it('서버가 주는 JobTemplate 꼴을 되돌린다 (이름 · 설명 · 골격)', () => {
    const parsed = parseTemplateFile(
      JSON.stringify({
        id: 'x',
        name: '야간 반송',
        description: '한 줄',
        mission_skeleton: [
          { kind: 'Primitive', action: 'navigate', target: '{station}' },
          { kind: 'PackRef', pack_id: '11111111-2222-3333-4444-555555555555' },
        ],
        placeholders: ['station'],
      }),
    );
    expect(parsed.name).toBe('야간 반송');
    expect(parsed.description).toBe('한 줄');
    expect(parsed.skeleton).toHaveLength(2);
  });

  it('골격 배열만 있어도 받고, 빈 배열도 유효하다', () => {
    expect(parseTemplateFile('[{"kind":"Primitive","action":"pick"}]').skeleton).toHaveLength(1);
    expect(parseTemplateFile('[]')).toEqual({ name: null, description: null, skeleton: [] });
  });

  it('JSON 아님 · 골격 아님 · 규칙 위반을 가른다', () => {
    expect(problem('nope')).toBe('notJson');
    expect(problem('{"name":"A"}')).toBe('notSkeleton');
    expect(problem('"s"')).toBe('notSkeleton');
    expect(problem('[{"kind":"Weird"}]')).toBe('invalidSkeleton');
    expect(problem('[{"kind":"Primitive","action":""}]')).toBe('invalidSkeleton');
    expect(problem('[{"kind":"PackRef","pack_id":"not-uuid"}]')).toBe('invalidSkeleton');
    expect(problem('[{"kind":"Primitive","action":"go","target":"{}"}]')).toBe('invalidSkeleton');
    expect(problem('[1]')).toBe('invalidSkeleton');
  });
});
