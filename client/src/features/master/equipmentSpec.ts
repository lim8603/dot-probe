import type { TFunction } from 'i18next';
import type { SpecFieldDef } from '../../components/CrudForm/schemaSpec';

/**
 * 설비 제원 · 개체 속성 한 값의 읽기 글자 — 숫자는 단위를 붙이고(「7.4 kW」) 선택지는 화면 낱말로
 * 읽는다(원문 `PinContact` 대신 「핀 접점」 · F16). 타입 카드와 설비 속성 카드가 같은 글자를 쓴다.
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

/** 속성 이름 — 타입 제원과 같은 낱말(스키마 `title` → 키 순의 폴백). */
export function specLabel(field: SpecFieldDef | undefined, key: string, t: TFunction<'solution'>): string {
  return t(`equipments.props.${key}`, { defaultValue: field?.title ?? key });
}
