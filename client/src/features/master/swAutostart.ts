import { useTranslation } from 'react-i18next';
import { type components } from '../../api/types';

export type AutostartValues = components['schemas']['AutostartValues'];
export type AutostartOverride = components['schemas']['AutostartOverride'];
export type AutostartField = keyof AutostartValues;

/** The four start options in screen order; the two numbers carry the server's bounds. */
export const AUTOSTART_FIELDS: readonly { key: AutostartField; max?: number }[] = [
  { key: 'enabled' },
  { key: 'start_delay_secs', max: 3600 },
  { key: 'start_order', max: 9999 },
  { key: 'after_agent_restart' },
];

type NumberField = 'start_delay_secs' | 'start_order';

/**
 * Edit state of the start options. Numbers stay text while typing so a half-typed or out-of-range
 * value can be shown with its range instead of being dropped. `own` marks the fields an install
 * sets for itself; a package draft owns every field.
 */
export interface AutostartDraft {
  values: {
    enabled: boolean;
    start_delay_secs: string;
    start_order: string;
    after_agent_restart: boolean;
  };
  own: Record<AutostartField, boolean>;
}

const ALL_OWN: Record<AutostartField, boolean> = {
  enabled: true,
  start_delay_secs: true,
  start_order: true,
  after_agent_restart: true,
};

/** A draft filled with `values`; `own` defaults to every field (the package case). */
export function draftOf(values: AutostartValues, own: Record<AutostartField, boolean> = ALL_OWN): AutostartDraft {
  return {
    values: {
      enabled: values.enabled,
      start_delay_secs: String(values.start_delay_secs),
      start_order: String(values.start_order),
      after_agent_restart: values.after_agent_restart,
    },
    own: { ...own },
  };
}

/** Which fields an install overrides, from the override the server returns. */
export function ownedFields(overrides: AutostartOverride): Record<AutostartField, boolean> {
  return {
    enabled: overrides.enabled != null,
    start_delay_secs: overrides.start_delay_secs != null,
    start_order: overrides.start_order != null,
    after_agent_restart: overrides.after_agent_restart != null,
  };
}

/** A whole number from 0 to `max`, or `null` when the text is not one. */
export function parseBounded(text: string, max: number): number | null {
  const trimmed = text.trim();
  if (!/^\d+$/.test(trimmed)) return null;
  const n = Number(trimmed);
  return n <= max ? n : null;
}

function maxOf(key: NumberField): number {
  return AUTOSTART_FIELDS.find((f) => f.key === key)?.max ?? 0;
}

/** Whether `key` holds a number the server takes; a field the install does not own always does. */
export function fieldValid(draft: AutostartDraft, key: AutostartField): boolean {
  if (!draft.own[key] || key === 'enabled' || key === 'after_agent_restart') return true;
  return parseBounded(draft.values[key], maxOf(key)) !== null;
}

export function draftValid(draft: AutostartDraft): boolean {
  return AUTOSTART_FIELDS.every((f) => fieldValid(draft, f.key));
}

/**
 * The values the draft stands for: an owned field from the draft, any other from `base` (the
 * package value). `null` while an owned number is invalid.
 */
export function draftValues(draft: AutostartDraft, base: AutostartValues): AutostartValues | null {
  if (!draftValid(draft)) return null;
  const pick = <K extends AutostartField>(key: K, own: AutostartValues[K]): AutostartValues[K] =>
    draft.own[key] ? own : base[key];
  return {
    enabled: pick('enabled', draft.values.enabled),
    start_delay_secs: pick('start_delay_secs', parseBounded(draft.values.start_delay_secs, maxOf('start_delay_secs')) ?? 0),
    start_order: pick('start_order', parseBounded(draft.values.start_order, maxOf('start_order')) ?? 0),
    after_agent_restart: pick('after_agent_restart', draft.values.after_agent_restart),
  };
}

/** The install override the draft stands for: `null` on every field the install does not own. */
export function draftOverride(draft: AutostartDraft, base: AutostartValues): AutostartOverride | null {
  const values = draftValues(draft, base);
  if (!values) return null;
  return {
    enabled: draft.own.enabled ? values.enabled : null,
    start_delay_secs: draft.own.start_delay_secs ? values.start_delay_secs : null,
    start_order: draft.own.start_order ? values.start_order : null,
    after_agent_restart: draft.own.after_agent_restart ? values.after_agent_restart : null,
  };
}

export function changedFields(before: AutostartValues, after: AutostartValues): AutostartField[] {
  return AUTOSTART_FIELDS.map((f) => f.key).filter((key) => before[key] !== after[key]);
}

/** Whether two overrides differ on any field; `undefined` and `null` both mean "follow". */
export function overrideChanged(before: AutostartOverride, after: AutostartOverride): boolean {
  return AUTOSTART_FIELDS.some((f) => (before[f.key] ?? null) !== (after[f.key] ?? null));
}

/** A program that starts on its own next to the one being looked at. */
export interface AutostartNeighbor {
  name: string;
  order: number;
}

/**
 * The programs started just before, together with and just after `order`. Only the nearest number
 * on each side is named: that is the one this program waits for, or the one waiting for it.
 */
export function neighborsOf(
  order: number,
  others: readonly AutostartNeighbor[],
): { before: string[]; together: string[]; after: string[] } {
  const earlier = others.filter((o) => o.order < order);
  const later = others.filter((o) => o.order > order);
  const nearestBefore = Math.max(...earlier.map((o) => o.order));
  const nearestAfter = Math.min(...later.map((o) => o.order));
  return {
    before: earlier.filter((o) => o.order === nearestBefore).map((o) => o.name),
    together: others.filter((o) => o.order === order).map((o) => o.name),
    after: later.filter((o) => o.order === nearestAfter).map((o) => o.name),
  };
}

/** An install row as the save confirmation reads it. */
export interface InstallOverrideRow {
  host_name: string;
  autostart_overridden: string[];
}

/** The installs that keep their own value on a changed field, with those fields. */
export function keptInstalls(
  installs: readonly InstallOverrideRow[],
  changed: readonly AutostartField[],
): { host: string; fields: AutostartField[] }[] {
  return installs.flatMap((row) => {
    const fields = changed.filter((key) => row.autostart_overridden.includes(key));
    return fields.length > 0 ? [{ host: row.host_name, fields }] : [];
  });
}

/** Formats one start option the way every row and the save confirmation read it. */
export function useAutostartFormat() {
  const { t } = useTranslation('solution');
  return (key: AutostartField, value: AutostartValues[AutostartField]): string => {
    if (typeof value === 'boolean') return value ? t('software.autostart.on') : t('software.autostart.off');
    return key === 'start_delay_secs' ? `${value} ${t('software.autostart.seconds')}` : String(value);
  };
}
