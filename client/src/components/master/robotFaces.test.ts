import { describe, expect, it } from 'vitest';
import { FACES_MAX, facesMrad, facesText, facesTyped, sideAt, toggledFace } from './robotFaces';

describe('robot faces', () => {
  it('turns what is typed into the angles saved, one side once however often it is named', () => {
    expect(facesMrad('90, -90')).toEqual([1_571, -1_571]);
    expect(facesMrad('90 90.0, 90.01')).toEqual([1_571]);
    expect(facesMrad('180, -180')).toEqual([3_142]);
    expect(facesMrad(' ')).toEqual([]);
  });

  it('gives no angles for a text half typed, past half a turn, or naming too many', () => {
    for (const text of ['-', ',', '90, left', '270']) expect(facesMrad(text), text).toBeNull();
    const angles = (n: number) => Array.from({ length: n }, (_, i) => i * 10).join(', ');
    expect(facesMrad(angles(FACES_MAX))).toHaveLength(FACES_MAX);
    expect(facesMrad(angles(FACES_MAX + 1))).toBeNull();
  });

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
