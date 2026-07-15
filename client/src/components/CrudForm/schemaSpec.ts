/**
 * JSON Schema 동적 폼 해석 유틸 (TASK-058C).
 *
 * 서버가 주는 JSON Schema(+확장 키워드 `x-unit`, `x-field-order`)를 폼 필드
 * 정의로 변환하고, 폼 값 ↔ JSON 오브젝트를 오간다. 렌더링 짝은
 * [`SchemaFields`](./SchemaFields.tsx) — 도메인 무관 공용 모듈이라
 * `components/CrudForm/` 에 함께 둔다 (첫 소비자 = 장비 제원, 058C 리뷰 반영).
 */

export interface SpecFieldDef {
  key: string;
  kind: 'number' | 'boolean' | 'enum' | 'text';
  required: boolean;
  /** 숫자 입력 어도먼트 (`x-unit`). */
  unit?: string;
  /** i18n 키가 없을 때의 표시 폴백 (스키마 `title`). */
  title?: string;
  /** enum 선택지 (kind === 'enum'). */
  options?: string[];
}

/** 폼의 스키마 필드 값 — 숫자/enum 은 문자열, 스위치는 boolean. */
export type SpecValues = Record<string, string | boolean>;

/** 시안(J3)과 동일한 숫자 판정 — 음수 없는 십진수. */
export const SPEC_NUMBER_RE = /^\d+(\.\d+)?$/;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/**
 * JSON Schema → 폼 필드 정의 목록. `x-field-order` 순서를 따르고, 누락된
 * 키는 뒤에 잇는다(서버가 정합 테스트로 전량 커버를 보장하지만 방어적으로).
 * 객체 스키마가 아니면 빈 목록(=폴백 JSON 에디터).
 */
export function specFieldsOf(schema: unknown): SpecFieldDef[] {
  if (!isRecord(schema) || !isRecord(schema.properties)) return [];
  const props = schema.properties;
  const required = new Set(
    Array.isArray(schema.required) ? schema.required.filter((r) => typeof r === 'string') : [],
  );
  const declared = Array.isArray(schema['x-field-order'])
    ? schema['x-field-order'].filter((k): k is string => typeof k === 'string')
    : [];
  const order = [...declared, ...Object.keys(props).filter((k) => !declared.includes(k))];

  return order
    .filter((key) => isRecord(props[key]))
    .map((key) => {
      const prop = props[key] as Record<string, unknown>;
      const options = Array.isArray(prop.enum)
        ? prop.enum.filter((o): o is string => typeof o === 'string')
        : undefined;
      const kind: SpecFieldDef['kind'] =
        prop.type === 'boolean'
          ? 'boolean'
          : options
            ? 'enum'
            : prop.type === 'number' || prop.type === 'integer'
              ? 'number'
              : 'text';
      return {
        key,
        kind,
        required: required.has(key),
        unit: typeof prop['x-unit'] === 'string' ? prop['x-unit'] : undefined,
        title: typeof prop.title === 'string' ? prop.title : undefined,
        options,
      };
    });
}

/**
 * 기존 JSON 값으로 폼 필드 값을 시드한다. 저장값은 **원문 보존**이 원칙 —
 * enum 은 선택지 밖 값이라도 그대로 유지해(SchemaFields 가 해당 값을 선택지에
 * 추가 표시) 이름만 고친 저장이 데이터를 바꾸지 않게 한다(058C 리뷰 반영).
 * 값이 없을 때만 기본값(enum 첫 항목 / 빈 문자열 / false)을 쓴다.
 */
export function seedSpecValues(fields: SpecFieldDef[], properties: Record<string, unknown>): SpecValues {
  const out: SpecValues = {};
  for (const f of fields) {
    const v = properties[f.key];
    if (f.kind === 'boolean') out[f.key] = typeof v === 'boolean' ? v : false;
    else if (f.kind === 'enum') {
      out[f.key] = typeof v === 'string' ? v : (f.options?.[0] ?? '');
    } else out[f.key] = v == null ? '' : String(v);
  }
  return out;
}

/**
 * 폼 필드 값 → JSON 오브젝트. `base`(원본 값)의 스키마 밖 키는 보존한다 —
 * 스키마 모드가 숨긴 데이터를 저장이 지우지 않도록. 빈 선택 항목은 키를
 * 내보내지 않는다.
 */
export function specsToProperties(
  fields: SpecFieldDef[],
  values: SpecValues,
  base: Record<string, unknown>,
): Record<string, unknown> {
  const out: Record<string, unknown> = { ...base };
  for (const f of fields) {
    const v = values[f.key];
    if (f.kind === 'boolean') {
      out[f.key] = v === true;
      continue;
    }
    const s = typeof v === 'string' ? v.trim() : '';
    if (!s) delete out[f.key];
    else out[f.key] = f.kind === 'number' ? Number(s) : s;
  }
  return out;
}
