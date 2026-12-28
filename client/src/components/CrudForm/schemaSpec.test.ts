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
  it('derives field kind, required and unit in x-field-order order', () => {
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

  it('a non-object schema gives an empty list (fallback JSON editor)', () => {
    expect(specFieldsOf(null)).toEqual([]);
    expect(specFieldsOf({ type: 'object' })).toEqual([]);
    expect(specFieldsOf('not a schema')).toEqual([]);
  });
});

describe('seedSpecValues', () => {
  const fields = specFieldsOf(CHARGER_SCHEMA);

  it('converts existing properties to form values (number to string)', () => {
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

  it('seeds empty properties with empty values, the first enum option and false switches', () => {
    expect(seedSpecValues(fields, {})).toEqual({
      rated_power_kw: '',
      supported_voltage_v: '',
      connector_type: 'CCS',
      auto_docking: false,
    });
  });

  it('keeps a stored enum value outside the schema as-is (a rename-only save does not change it)', () => {
    const seeded = seedSpecValues(fields, { connector_type: 'Tesla' });
    expect(seeded.connector_type).toBe('Tesla');
  });
});

describe('specsToProperties', () => {
  const fields = specFieldsOf(CHARGER_SCHEMA);

  it('numbers become Number, empty keys are omitted, keys outside the schema are kept', () => {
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
  it('accepts decimals only', () => {
    expect(SPEC_NUMBER_RE.test('7.5')).toBe(true);
    expect(SPEC_NUMBER_RE.test('600')).toBe(true);
    expect(SPEC_NUMBER_RE.test('칠')).toBe(false);
    expect(SPEC_NUMBER_RE.test('-1')).toBe(false);
    expect(SPEC_NUMBER_RE.test('1.')).toBe(false);
  });
});
