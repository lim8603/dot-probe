import { describe, expect, it } from 'vitest';
import i18n from '../i18n';
import { equipmentTypeName, systemName, systemNamesMatching, systemStageName, withNameSearch } from './systemNames';

type SolutionT = Parameters<typeof systemName>[0];
const tOf = (lng: string) => i18n.getFixedT(lng, 'solution') as unknown as SolutionT;

describe('systemName', () => {
  it('shows a seeded row in the viewer language and a row people made as they wrote it', () => {
    expect(systemName(tOf('ko'), 'Probe standard transfer RF', true)).toBe('프로브 표준 이재 RF');
    expect(systemName(tOf('en'), 'Probe standard transfer RF', true)).toBe('Probe standard transfer RF');
    expect(systemName(tOf('ko'), 'Probe standard transfer RF', false)).toBe('Probe standard transfer RF');
    expect(systemName(tOf('ko'), 'A row no locale knows', true)).toBe('A row no locale knows');
    expect(systemStageName(tOf('zh'), 'Pass', true)).toBe('通过');
    expect(systemStageName(tOf('ko'), 'Pass', false)).toBe('Pass');
  });
});

describe('equipmentTypeName', () => {
  it('names an unlabelled unit by its type, a seeded type by its label, else by its kind', () => {
    expect(equipmentTypeName(tOf('ko'), { type_name: 'Charger', type_is_system: true, equipment_type: 'Charger' })).toBe('충전기');
    expect(equipmentTypeName(tOf('ko'), { type_name: 'Charger', type_is_system: false, equipment_type: 'Charger' })).toBe('Charger');
    expect(equipmentTypeName(tOf('ko'), { equipment_type: 'Conveyor' })).toBe('컨베이어');
  });
});

describe('withNameSearch', () => {
  it('sends the seeded names whose label matched beside the typed search', () => {
    expect(systemNamesMatching(tOf('ko'), '이재 rf')).toEqual(['Probe standard transfer RF']);
    expect(systemNamesMatching(tOf('ko'), '충전기')).toEqual(expect.arrayContaining(['Probe standard charger', 'Charger']));
    // A label equal to its name is found by the stored name already.
    expect(systemNamesMatching(tOf('en'), 'transfer')).toEqual([]);

    const filters = { medium: 'IR' };
    expect(withNameSearch(tOf('ko'), filters, '이재 RF')).toEqual({
      medium: 'IR',
      name: '이재 RF',
      name_in: JSON.stringify(['Probe standard transfer RF']),
    });
    expect(withNameSearch(tOf('ko'), filters, 'own name')).toEqual({ medium: 'IR', name: 'own name' });
    const searched = withNameSearch(tOf('ko'), filters, '이재 RF');
    expect(withNameSearch(tOf('ko'), searched, '이재 RF')).toBe(searched);
    expect(withNameSearch(tOf('ko'), searched, '')).toEqual({ medium: 'IR' });
  });
});
