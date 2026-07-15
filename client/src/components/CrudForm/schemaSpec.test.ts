import { describe, expect, it } from 'vitest';
import {
  SPEC_NUMBER_RE,
  seedSpecValues,
  specFieldsOf,
  specsToProperties,
} from './schemaSpec';

const CHARGER_SCHEMA = {
  type: 'object',
  'x-field-order': ['rated_power_kw', 'supported_voltage_v', 'connector_type', 'auto_docking'],
  properties: {
    auto_docking: { type: 'boolean', title: '자동 도킹' },
    connector_type: { type: 'string', title: '커넥터 타입', enum: ['CCS', 'PinContact', 'Wireless'] },
    rated_power_kw: { type: 'number', title: '정격 출력', 'x-unit': 'kW', minimum: 0 },
    supported_voltage_v: { type: 'number', title: '지원 로봇 전압', 'x-unit': 'V', minimum: 0 },
  },
  required: ['rated_power_kw', 'supported_voltage_v', 'connector_type'],
};

describe('specFieldsOf', () => {
  it('x-field-order 순서로 필드 종류·필수·단위를 도출한다', () => {
    const fields = specFieldsOf(CHARGER_SCHEMA);
    expect(fields.map((f) => f.key)).toEqual([
      'rated_power_kw',
      'supported_voltage_v',
      'connector_type',
      'auto_docking',
    ]);
    expect(fields[0]).toMatchObject({ kind: 'number', required: true, unit: 'kW' });
    expect(fields[2]).toMatchObject({
      kind: 'enum',
      options: ['CCS', 'PinContact', 'Wireless'],
    });
    expect(fields[3]).toMatchObject({ kind: 'boolean', required: false });
  });

  it('객체 스키마가 아니면 빈 목록(폴백 JSON 에디터)', () => {
    expect(specFieldsOf(null)).toEqual([]);
    expect(specFieldsOf({ type: 'object' })).toEqual([]);
    expect(specFieldsOf('not a schema')).toEqual([]);
  });
});

describe('seedSpecValues', () => {
  const fields = specFieldsOf(CHARGER_SCHEMA);

  it('기존 properties 값을 폼 값으로 변환한다 (숫자→문자열)', () => {
    const seeded = seedSpecValues(fields, {
      rated_power_kw: 7.5,
      connector_type: 'Wireless',
      auto_docking: true,
    });
    expect(seeded).toEqual({
      rated_power_kw: '7.5',
      supported_voltage_v: '',
      connector_type: 'Wireless',
      auto_docking: true,
    });
  });

  it('빈 properties 는 빈 값 + enum 첫 항목 + 스위치 false 로 시드한다', () => {
    expect(seedSpecValues(fields, {})).toEqual({
      rated_power_kw: '',
      supported_voltage_v: '',
      connector_type: 'CCS',
      auto_docking: false,
    });
  });

  it('스키마 밖 enum 저장값도 원문 그대로 보존한다 (이름만 고친 저장이 값을 안 바꿈)', () => {
    const seeded = seedSpecValues(fields, { connector_type: 'Tesla' });
    expect(seeded.connector_type).toBe('Tesla');
  });
});

describe('specsToProperties', () => {
  const fields = specFieldsOf(CHARGER_SCHEMA);

  it('숫자는 Number 로, 빈 값 키는 생략하고, 스키마 밖 키는 보존한다', () => {
    const out = specsToProperties(
      fields,
      { rated_power_kw: '7.5', supported_voltage_v: '', connector_type: 'CCS', auto_docking: true },
      { legacy_note: 'keep me', supported_voltage_v: 48 },
    );
    expect(out).toEqual({
      legacy_note: 'keep me',
      rated_power_kw: 7.5,
      connector_type: 'CCS',
      auto_docking: true,
    });
  });
});

describe('SPEC_NUMBER_RE', () => {
  it('십진수만 허용한다 (시안 J3 판정)', () => {
    expect(SPEC_NUMBER_RE.test('7.5')).toBe(true);
    expect(SPEC_NUMBER_RE.test('600')).toBe(true);
    expect(SPEC_NUMBER_RE.test('칠')).toBe(false);
    expect(SPEC_NUMBER_RE.test('-1')).toBe(false);
    expect(SPEC_NUMBER_RE.test('1.')).toBe(false);
  });
});
