import { describe, expect, it, vi } from 'vitest';
import { stepListEdits } from './stepListEdits';

describe('stepListEdits', () => {
  const steps = [{ id: 'a' }, { id: 'b' }, { id: 'c' }];

  it('patches, removes and moves one step, leaving the list it was given alone', () => {
    const onChange = vi.fn();
    const edits = stepListEdits(steps, onChange);
    edits.patch(1, { id: 'B' });
    edits.remove(0);
    edits.move(0, 1);
    expect(onChange.mock.calls.map(([next]) => next.map((s: { id: string }) => s.id))).toEqual([
      ['a', 'B', 'c'],
      ['b', 'c'],
      ['b', 'a', 'c'],
    ]);
    expect(steps.map((s) => s.id)).toEqual(['a', 'b', 'c']);
  });

  it('does nothing when a step would move past either end', () => {
    const onChange = vi.fn();
    const edits = stepListEdits(steps, onChange);
    edits.move(0, -1);
    edits.move(2, 1);
    expect(onChange).not.toHaveBeenCalled();
  });
});
