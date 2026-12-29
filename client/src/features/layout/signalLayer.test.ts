import { describe, expect, it } from 'vitest';

import { GRADE_MARK, paintSignal, type SignalGrade, type SignalMarks } from './signalLayer';

/** A pen that notes what it drew and where. */
function pen() {
  const drawn: { what: string; at: number[]; style: unknown }[] = [];
  const note = (what: string) => (...at: number[]) => void drawn.push({ what, at, style: state.strokeStyle });
  const state = {
    globalAlpha: 1,
    fillStyle: '',
    strokeStyle: '',
    lineWidth: 1,
    beginPath: () => undefined,
    stroke: () => undefined,
    setLineDash: () => undefined,
    fillRect: note('square'),
    arc: note('ring'),
    moveTo: note('move'),
    lineTo: note('line'),
    strokeRect: note('box'),
  };
  return { drawn, state: state as unknown as Parameters<typeof paintSignal>[0] };
}

const INKS = { ink: 'ink', paper: 'paper', pick: 'pick' };
const marks = (over: Partial<SignalMarks>): SignalMarks => ({ cellM: 2, cells: [], drops: [], picked: null, ...over });
/** Paints on 20 × 10 m at 10 px to the metre. */
const paint = (over: Partial<SignalMarks>) => {
  const { drawn, state } = pen();
  paintSignal(state, marks(over), [0, 0, 20, 10], 10, 1, INKS);
  return drawn;
};

describe('the signal layer', () => {
  it('draws a worse grade larger, so the grades differ without a colour', () => {
    const order: SignalGrade[] = ['good', 'weak', 'bad', 'dead'];
    const sides = order.map((grade) => paint({ cells: [{ x: 5, y: 5, grade }] })[0].at[2]);
    expect(sides).toEqual([...sides].sort((a, b) => a - b));
    expect(new Set(sides).size).toBe(4);
    expect(GRADE_MARK.dead.side).toBeLessThanOrEqual(1);
  });

  it('draws a cell nobody spoke of as a ring, never as a weak one, and nothing where no robot was', () => {
    const drawn = paint({ cells: [{ x: 5, y: 5, grade: 'unknown' }] });
    expect(drawn.map((d) => d.what)).toEqual(['ring']);
    expect(paint({})).toEqual([]);
  });

  it('puts a cell where it lies, north up, and leaves out one off the picture', () => {
    const [square] = paint({ cells: [{ x: 3, y: 9, grade: 'dead' }, { x: 40, y: 5, grade: 'dead' }] });
    const [left, top, side] = square.at;
    expect([left + side / 2, top + side / 2]).toEqual([30, 10]);
    expect(paint({ cells: [{ x: 40, y: 5, grade: 'dead' }] })).toEqual([]);
  });

  it('draws where reports broke off, and frames the zone picked', () => {
    const drop = paint({ drops: [{ from: [1, 1], to: [4, 1] }] });
    expect(drop[0]).toMatchObject({ what: 'move', at: [10, 90] });
    expect(drop[1]).toMatchObject({ what: 'line', at: [40, 90] });
    const [box] = paint({ picked: { min_x: 2, min_y: 2, max_x: 6, max_y: 4 } });
    expect(box).toMatchObject({ what: 'box', at: [17, 57, 46, 26], style: 'pick' });
  });
});
