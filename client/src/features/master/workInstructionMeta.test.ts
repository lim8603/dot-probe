import { describe, expect, it } from 'vitest';

import { PackFileError, categoryChipColor, parsePackFile, toEditSteps } from './workInstructionMeta';

describe('step categories spelled in another case', () => {
  const step = (step_type: string) => ({ id: 's', step_type, parameters: {} }) as Parameters<typeof toEditSteps>[0][number];

  it('opens a known category in another case as that category', () => {
    expect(toEditSteps([step('Move')])[0].step_type).toBe('move');
    expect(categoryChipColor('Move')).toBe(categoryChipColor('move'));
  });

  it('keeps an unknown step type as written', () => {
    expect(toEditSteps([step('Weld')])[0].step_type).toBe('Weld');
  });
});

describe('parsePackFile: pack file (JSON) round trip', () => {
  it('reads back the PackDetail shape the server returns (name and steps)', () => {
    const detail = {
      pack: { id: 'x', name: '피킹 표준 절차 B', approval_state: 'Approved' },
      steps: [
        { id: 's1', step_type: 'move', parameters: { body: '랙 앞에 정차한다' }, sequence: 1 },
        { id: 's2', step_type: '', parameters: { body: 'QR 을 읽는다' }, sequence: 2 },
      ],
    };
    const parsed = parsePackFile(JSON.stringify(detail));
    expect(parsed.name).toBe('피킹 표준 절차 B');
    expect(parsed.steps).toEqual([
      { step_type: 'move', parameters: { body: '랙 앞에 정차한다' } },
      { step_type: '', parameters: { body: 'QR 을 읽는다' } },
    ]);
  });

  it('also accepts the UpsertPack shape and a bare step array', () => {
    expect(parsePackFile('{"name":"A","steps":[{"step_type":"verify","body":"확인"}]}')).toEqual({
      name: 'A',
      steps: [{ step_type: 'verify', parameters: { body: '확인' } }],
    });
    expect(parsePackFile('[{"parameters":{"body":"b"}}]')).toEqual({
      name: null,
      steps: [{ step_type: '', parameters: { body: 'b' } }],
    });
    expect(parsePackFile('{"steps":[]}')).toEqual({ name: null, steps: [] });
  });

  it('reports notJson for invalid JSON and notPack for a non-pack shape', () => {
    const problem = (text: string) => {
      try {
        parsePackFile(text);
      } catch (e) {
        return e instanceof PackFileError ? e.problem : 'other';
      }
      return 'none';
    };
    expect(problem('{not json')).toBe('notJson');
    expect(problem('"a string"')).toBe('notPack');
    expect(problem('{"name":"A"}')).toBe('notPack');
    expect(problem('{"steps":"nope"}')).toBe('notPack');
    expect(problem('{"steps":[1]}')).toBe('notPack');
  });
});
