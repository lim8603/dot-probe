import { describe, expect, it } from 'vitest';
import { facesText, facesTyped, sideAt, toggledFace } from './robotFaces';

describe('robot faces', () => {
  it('reads the stored angles in degrees, a quarter turn as a whole one', () => {
    expect(facesText([0, 1571, 3142, -1571])).toBe('0, 90, 180, -90');
    expect(facesText([524])).toBe('30');
    expect(facesText([-3142])).toBe('180');
  });

  it('reads what is typed: any of the commas, each side once, straight back either way round', () => {
    expect(facesTyped('0, 90')).toEqual([0, 90]);
    expect(facesTyped('0，90、30.5')).toEqual([0, 90, 30.5]);
    expect(facesTyped('180, -180 90,90')).toEqual([180, 90]);
    expect(facesTyped(' , ')).toEqual([]);
    expect(facesTyped('left')).toEqual([NaN]);
  });

  it('puts a side in and takes it out, and leaves the rest as typed', () => {
    expect(toggledFace('', 90)).toBe('90');
    expect(toggledFace('0', -90)).toBe('0, -90');
    expect(toggledFace('0, 30.5, 90', 0)).toBe('30.5, 90');
    expect(toggledFace('-180', 180)).toBe('');
    expect(toggledFace('4x', 0)).toBe('4x, 0');
  });

  it('names the four sides only', () => {
    expect([0, 90, 180, -90, 30].map(sideAt)).toEqual(['front', 'left', 'back', 'right', null]);
  });
});
