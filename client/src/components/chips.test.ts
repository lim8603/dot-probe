import { describe, expect, it } from 'vitest';
import { booleanStateChip, normalizeChips } from './chips';

describe('normalizeChips', () => {
  it('공백 제거 + 빈 값 제거 + 중복 제거(순서 유지)', () => {
    expect(normalizeChips([' lift ', 'tow', 'lift', '', '  '])).toEqual(['lift', 'tow']);
  });
});

describe('booleanStateChip', () => {
  it('켜짐 = filled+success, 꺼짐 = outlined+default', () => {
    expect(booleanStateChip(true)).toEqual({ color: 'success', variant: 'filled' });
    expect(booleanStateChip(false)).toEqual({ color: 'default', variant: 'outlined' });
  });
});
