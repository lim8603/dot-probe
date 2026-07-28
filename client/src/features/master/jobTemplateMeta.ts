/**
 * 작업 템플릿(JobTemplate) 미션 골격 편집 모델 (TASK-137 후속 잔여, ADR-021).
 *
 * `mission_skeleton` 은 서버에서 JSONB 배열(`unknown`)로 온다. 편집기는 순차
 * 스텝만 다루는 tracer — 각 스텝의 `kind` 는 Primitive(VDA5050 표준 action) 또는
 * PackRef(Approved 작업지시서 참조)다. 폼이 편집하지 못하는 필드(예: Primitive 의
 * `params`)는 원본을 보존한다(058D `capabilityList` 와 동형 규칙).
 */

const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

export type StepKind = 'Primitive' | 'PackRef';

export interface SkeletonStep {
  /** 안정적 React 키 — 재정렬/삭제에도 입력 포커스가 튀지 않게 한다. */
  key: string;
  kind: StepKind;
  /** Primitive 전용 — VDA5050 표준 action 이름. */
  action: string;
  /** PackRef 전용 — 참조하는 작업지시서(Approved) id. */
  pack_id: string;
  /** 폼이 못 보는 원본 필드(params 등) 보존용. */
  raw: Record<string, unknown>;
}

function asRecord(value: unknown): Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : {};
}

/** 서버 skeleton(JSONB 배열) → 편집 스텝. 알 수 없는 모양은 Primitive 로 관대하게 흡수. */
export function parseSkeleton(value: unknown): SkeletonStep[] {
  if (!Array.isArray(value)) return [];
  return value.map((step, i) => {
    const raw = asRecord(step);
    const kind: StepKind = raw.kind === 'PackRef' ? 'PackRef' : 'Primitive';
    return {
      key: `existing-${i}`,
      kind,
      action: typeof raw.action === 'string' ? raw.action : '',
      pack_id: typeof raw.pack_id === 'string' ? raw.pack_id : '',
      raw,
    };
  });
}

/** 편집 스텝 → 서버 skeleton. 활성 kind 의 필드만 쓰고 원본의 여분 필드는 보존. */
export function serializeSkeleton(steps: SkeletonStep[]): unknown[] {
  return steps.map((step) => {
    const base: Record<string, unknown> = { ...step.raw };
    if (step.kind === 'Primitive') {
      base.kind = 'Primitive';
      base.action = step.action.trim();
      delete base.pack_id;
    } else {
      base.kind = 'PackRef';
      base.pack_id = step.pack_id;
      delete base.action;
      delete base.params;
    }
    return base;
  });
}

/** 개별 스텝 유효성 — Primitive 는 action 필수, PackRef 는 UUID pack_id 필수. */
export function isStepValid(step: SkeletonStep): boolean {
  return step.kind === 'Primitive'
    ? step.action.trim().length > 0
    : UUID_RE.test(step.pack_id);
}

/** 모든 스텝이 유효한지 — 빈 골격(스텝 0)도 유효(서버가 허용). */
export function isSkeletonValid(steps: SkeletonStep[]): boolean {
  return steps.every(isStepValid);
}
