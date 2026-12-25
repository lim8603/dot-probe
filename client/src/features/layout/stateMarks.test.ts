import { describe, expect, it } from 'vitest';

import { EQUIPMENT_MARKS, PAYLOAD_GLYPHS, payloadBadgeOf } from './stateMarks';

describe('marks told apart with the colour left out', () => {
  it('gives every equipment state a shape of its own', () => {
    const shapes = Object.values(EQUIPMENT_MARKS).map(({ filled, dashed, sign }) => `${filled}|${dashed}|${sign}`);
    expect(new Set(shapes).size).toBe(shapes.length);
  });

  it('puts the word beside every state that says something is wrong', () => {
    const worded = Object.entries(EQUIPMENT_MARKS).filter(([, mark]) => mark.worded).map(([state]) => state);
    expect(worded.sort()).toEqual(['fault', 'leftOpen', 'offline']);
  });

  it('gives every payload badge a glyph of its own, a hold ahead of the rest', () => {
    const glyphs = Object.values(PAYLOAD_GLYPHS).map((paths) => paths.join(' '));
    expect(new Set(glyphs).size).toBe(glyphs.length);
    expect(payloadBadgeOf({ payloadHold: true, payload: 'laden' })).toBe('held');
    expect(payloadBadgeOf({ payload: 'laden' })).toBe('laden');
    expect(payloadBadgeOf({ payload: null })).toBeNull();
  });
});
