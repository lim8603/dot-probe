import { describe, expect, it } from 'vitest';
import { asStringArray, mergeCapabilities, normalizeChips } from './capabilityList';

describe('asStringArray', () => {
  it('문자열 항목만 추린다', () => {
    expect(asStringArray(['lift', 'tow'])).toEqual(['lift', 'tow']);
    expect(asStringArray(['lift', { name: 'tow' }, 3, null])).toEqual(['lift']);
  });

  it('배열이 아니면 빈 배열', () => {
    expect(asStringArray(null)).toEqual([]);
    expect(asStringArray(undefined)).toEqual([]);
    expect(asStringArray({ lift: true })).toEqual([]);
  });
});

describe('normalizeChips', () => {
  it('공백 제거 + 빈 값 제거 + 중복 제거(순서 유지)', () => {
    expect(normalizeChips([' lift ', 'tow', 'lift', '', '  '])).toEqual(['lift', 'tow']);
  });
});

describe('mergeCapabilities', () => {
  it('폼이 못 보는 비문자열 항목은 보존한다 (058D 리뷰 — 데이터 손상 차단)', () => {
    const original = ['lift', { name: 'tow', max_kg: 500 }];
    // 사용자는 문자열 'lift' 만 보고 편집했다 — 객체 항목이 지워지면 안 된다.
    expect(mergeCapabilities(original, ['lift'])).toEqual(['lift', { name: 'tow', max_kg: 500 }]);
  });

  it('문자열 편집 결과를 반영하면서 비문자열은 유지한다', () => {
    const original = ['lift', { name: 'tow' }];
    expect(mergeCapabilities(original, ['lift', 'push'])).toEqual([
      'lift',
      'push',
      { name: 'tow' },
    ]);
  });

  it('문자열을 모두 지워도 비문자열은 남는다', () => {
    expect(mergeCapabilities(['lift', { name: 'tow' }], [])).toEqual([{ name: 'tow' }]);
  });

  it('편집 결과를 정규화한다(중복·공백)', () => {
    expect(mergeCapabilities(null, [' lift ', 'lift'])).toEqual(['lift']);
  });

  it('원본이 배열이 아니면 편집 결과만 쓴다(서버 계약 = 배열)', () => {
    expect(mergeCapabilities(null, ['lift'])).toEqual(['lift']);
    expect(mergeCapabilities({ lift: true }, ['lift'])).toEqual(['lift']);
  });
});
