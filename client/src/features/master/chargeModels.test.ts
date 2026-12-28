import { describe, expect, it } from 'vitest';

import { seedSpecValues, specFieldsOf, specsToProperties } from '../../components/CrudForm/schemaSpec';
import { chargeModelsOf, chargersOf, sameChargeModels, withChargeModels } from './chargeModels';

describe('the robot models a charger type charges', () => {
  it('tells a type without a list, which charges every model, from one with an empty list, which charges none', () => {
    expect(chargeModelsOf('Charger', {})).toBeNull();
    expect(chargeModelsOf('Charger', { charge_models: [] })).toEqual([]);
    expect(chargeModelsOf('charger', { charge_models: ['m-1'] })).toEqual(['m-1']);
    expect(chargeModelsOf('Conveyor', { charge_models: ['m-1'] })).toBeNull();
  });

  it('writes the list as a list, keeps an empty one, and leaves out the one it never had', () => {
    expect(withChargeModels('Charger', { rated_power_kw: 7 }, ['m-1'])).toEqual({ rated_power_kw: 7, charge_models: ['m-1'] });
    expect(withChargeModels('Charger', {}, [])).toEqual({ charge_models: [] });
    expect(withChargeModels('Charger', { charge_models: ['m-1'] }, null)).toEqual({});
    expect(withChargeModels('Door', {}, ['m-1'])).toEqual({});
  });

  it('survives the schema form around it, which knows only numbers, words and switches', () => {
    const fields = specFieldsOf({ properties: { rated_power_kw: { type: 'number' } } });
    const stored = { rated_power_kw: 7, charge_models: ['m-1', 'm-2'] };
    const saved = specsToProperties(fields, seedSpecValues(fields, stored), stored);
    expect(withChargeModels('Charger', saved, chargeModelsOf('Charger', stored))).toEqual(stored);
  });

  it('compares lists whatever their order, and none with none only', () => {
    expect(sameChargeModels(['a', 'b'], ['b', 'a'])).toBe(true);
    expect(sameChargeModels(['a'], ['a', 'b'])).toBe(false);
    expect(sameChargeModels(null, null)).toBe(true);
    expect(sameChargeModels(null, [])).toBe(false);
  });

  it('finds the chargers of a model: those that list it and those that ask nothing', () => {
    const type = (name: string, kind: string, spec: Record<string, unknown>) => ({ name, kind, spec });
    const types = [
      type('lists it', 'Charger', { charge_models: ['m-1', 'm-2'] }),
      type('lists another', 'Charger', { charge_models: ['m-2'] }),
      type('takes none', 'Charger', { charge_models: [] }),
      type('asks nothing', 'Charger', {}),
      type('no charger', 'Conveyor', {}),
    ];
    expect(chargersOf('m-1', types).map((found) => found.name)).toEqual(['lists it', 'asks nothing']);
  });
});
