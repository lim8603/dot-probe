/**
 * JSON Schema dynamic form helpers.
 *
 * Turns the server's JSON Schema (plus the extension keywords `x-unit` and `x-field-order`) into
 * form field definitions and converts between form values and JSON objects. The rendering pair
 * is [`SchemaFields`](./SchemaFields.tsx); both are domain-neutral.
 */

export interface SpecFieldDef {
  key: string;
  kind: 'number' | 'boolean' | 'enum' | 'text';
  required: boolean;
  /** Numeric input adornment (`x-unit`). */
  unit?: string;
  /** Display fallback when there is no i18n key (the schema `title`). */
  title?: string;
  /** Enum options (kind === 'enum'). */
  options?: string[];
}

/** Form values of the schema fields: numbers and enums as strings, switches as booleans. */
export type SpecValues = Record<string, string | boolean>;

/** Number check: a non-negative decimal. */
export const SPEC_NUMBER_RE = /^\d+(\.\d+)?$/;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/**
 * JSON Schema to form field definitions. Follows `x-field-order` and appends any key it misses,
 * defensively. A non-object schema gives an empty list (the caller falls back to a JSON editor).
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
 * Seeds form values from an existing JSON value. Stored values are **kept as-is**: an enum value
 * outside the options stays (SchemaFields appends it to the options), so a save that only renamed
 * something does not change the data. Defaults (first enum option, empty string, false) apply
 * only when there is no value.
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
 * Form values to a JSON object. Keys of `base` (the original value) outside the schema are kept,
 * so a save never deletes data the schema mode hid. An empty choice emits no key.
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
