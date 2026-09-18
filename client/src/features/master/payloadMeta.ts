import type { TFunction } from 'i18next';
import type { components } from '../../api/types';

/**
 * 운반물 타입의 닫힌 어휘 둘 (ADR-074 · 0072) — 서버 OpenAPI enum 이 SSOT 다. `swPackageMeta` 와 같은
 * 전수성 규율: 서버가 값을 늘리면 여기서 컴파일이 깨진다. 저장값은 코드, 화면은 로케일 라벨.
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

/** 코드 → 라벨. 모르는 값(옛 자유 텍스트가 남았다면)은 그대로 보인다 — 숨기지 않는다. */
export function handlingLabel(t: TFunction<'solution'>, code: string | null | undefined): string | null {
  if (!code) return null;
  return (HANDLING_KINDS as readonly string[]).includes(code) ? t(`payloads.form.handlingKinds.${code as HandlingKind}`) : code;
}

export function labelRuleLabel(t: TFunction<'solution'>, code: string | null | undefined): string | null {
  if (!code) return null;
  return (LABEL_RULE_KINDS as readonly string[]).includes(code) ? t(`payloads.form.labelRuleKinds.${code as LabelRuleKind}`) : code;
}

/** 폼 문자열 → 코드. 목록 밖(빈 값 포함)은 `null` — 서버가 모르는 값을 보내지 않는다. */
export function asHandling(value: string): HandlingKind | null {
  return (HANDLING_KINDS as readonly string[]).includes(value) ? (value as HandlingKind) : null;
}

export function asLabelRule(value: string): LabelRuleKind | null {
  return (LABEL_RULE_KINDS as readonly string[]).includes(value) ? (value as LabelRuleKind) : null;
}
