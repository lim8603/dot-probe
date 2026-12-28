import type { components } from '../../api/types';

type EquipmentType = components['schemas']['EquipmentType'];

/** The key of a charger type's `spec` that lists the robot models it can charge. */
const CHARGE_MODELS = 'charge_models';

export function isChargerKind(kind: string): boolean {
  return kind.trim().toLowerCase() === 'charger';
}

/**
 * The robot models a charger type charges, by id. Null = it has no list and charges every model; an
 * empty list charges none. Null as well for another kind, which has none to charge.
 */
export function chargeModelsOf(kind: string, spec: Record<string, unknown>): string[] | null {
  const listed = isChargerKind(kind) ? spec[CHARGE_MODELS] : undefined;
  return Array.isArray(listed) ? listed.filter((id): id is string => typeof id === 'string') : null;
}

/** `spec` with `models` as its list, read as {@link chargeModelsOf} gives it. Another kind's is left as it is. */
export function withChargeModels(
  kind: string,
  spec: Record<string, unknown>,
  models: string[] | null,
): Record<string, unknown> {
  if (!isChargerKind(kind)) return spec;
  const out = { ...spec };
  if (models === null) delete out[CHARGE_MODELS];
  else out[CHARGE_MODELS] = models;
  return out;
}

/** Whether two lists charge the same models, whatever their order. */
export function sameChargeModels(a: string[] | null, b: string[] | null): boolean {
  if (a === null || b === null) return a === b;
  return a.length === b.length && a.every((id) => b.includes(id));
}

/** The charger types among `types` that charge the robot model `modelId`. */
export function chargersOf<T extends Pick<EquipmentType, 'kind' | 'spec'>>(modelId: string, types: readonly T[]): T[] {
  return types.filter((type) => {
    if (!isChargerKind(type.kind)) return false;
    const listed = chargeModelsOf(type.kind, (type.spec ?? {}) as Record<string, unknown>);
    return listed === null || listed.includes(modelId);
  });
}
