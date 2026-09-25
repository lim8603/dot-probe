import type { TFunction } from 'i18next';
import type { SpecFieldDef } from '../../components/CrudForm/schemaSpec';

/**
 * Display text for one equipment spec or instance property value: numbers get their unit
 * ("7.4 kW") and options use display words instead of raw codes such as `PinContact`.
 */
export function formatSpecValue(
  field: SpecFieldDef | undefined,
  key: string,
  value: unknown,
  t: TFunction<'solution'>,
): string {
  if (typeof value === 'boolean') return t(value ? 'equipments.detail.on' : 'equipments.detail.off');
  if (value === null || value === undefined || value === '') return '—';
  if (typeof value === 'object') return JSON.stringify(value);
  const text = String(value);
  if (field?.kind === 'enum') return t(`equipments.propOptions.${key}.${text}`, { defaultValue: text });
  return field?.unit ? `${text} ${field.unit}` : text;
}

/** Property label, the same word as in the type spec (falls back to the schema `title`, then the key). */
export function specLabel(field: SpecFieldDef | undefined, key: string, t: TFunction<'solution'>): string {
  return t(`equipments.props.${key}`, { defaultValue: field?.title ?? key });
}
