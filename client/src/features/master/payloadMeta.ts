import type { TFunction } from 'i18next';
import type { components } from '../../api/types';

/**
 * The two closed vocabularies of a payload type (see ADR-074). The server OpenAPI enums are the
 * source of truth: the exhaustive `Record` breaks compilation when the server adds a value. Stored
 * values are codes; the screen shows locale labels.
 */
export type HandlingKind = components['schemas']['HandlingKind'];
export type LabelRuleKind = components['schemas']['LabelRuleKind'];

const ALL_HANDLING: Record<HandlingKind, true> = {
  standard_single: true,
  standard_stacked: true,
  fork_stacked: true,
};
export const HANDLING_KINDS = Object.keys(ALL_HANDLING) as [HandlingKind, ...HandlingKind[]];

const ALL_LABEL_RULES: Record<LabelRuleKind, true> = {
  qr: true,
  barcode: true,
  rfid: true,
  nfc: true,
  none: true,
};
export const LABEL_RULE_KINDS = Object.keys(ALL_LABEL_RULES) as [LabelRuleKind, ...LabelRuleKind[]];

/** Code to label. An unknown value, such as leftover free text, is shown as is rather than hidden. */
export function handlingLabel(t: TFunction<'solution'>, code: string | null | undefined): string | null {
  if (!code) return null;
  return (HANDLING_KINDS as readonly string[]).includes(code) ? t(`payloads.form.handlingKinds.${code as HandlingKind}`) : code;
}

export function labelRuleLabel(t: TFunction<'solution'>, code: string | null | undefined): string | null {
  if (!code) return null;
  return (LABEL_RULE_KINDS as readonly string[]).includes(code) ? t(`payloads.form.labelRuleKinds.${code as LabelRuleKind}`) : code;
}

/** Form string to code. Anything outside the list, including empty, is `null` so the server never receives an unknown value. */
export function asHandling(value: string): HandlingKind | null {
  return (HANDLING_KINDS as readonly string[]).includes(value) ? (value as HandlingKind) : null;
}

export function asLabelRule(value: string): LabelRuleKind | null {
  return (LABEL_RULE_KINDS as readonly string[]).includes(value) ? (value as LabelRuleKind) : null;
}
