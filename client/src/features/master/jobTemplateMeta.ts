/**
 * 작업양식(JobTemplate) 임무 골격 편집 모델 (TASK-137 후속 잔여, ADR-021).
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
  /** 스텝이 서는 노드 — 리터럴 id 이거나 `{자리}` 토큰을 담는다(오더가 채운다).
   * 서버가 이 target 에서 자리(placeholder)를 파생한다(TASK-060 작업 탭). */
  target: string;
  /** 폼이 못 보는 원본 필드(params 등) 보존용. */
  raw: Record<string, unknown>;
}

/** target 에 채울 수 없는 빈 자리 `{}` 가 있는가 — 서버 `validate_skeleton` 과
 * 같은 규칙(빈 이름은 422). 편집기가 저장 전에 먼저 잡는다. */
export function targetHasEmptyPlaceholder(target: string): boolean {
  let rest = target;
  for (;;) {
    const open = rest.indexOf('{');
    if (open < 0) return false;
    const after = rest.slice(open + 1);
    const close = after.indexOf('}');
    if (close < 0) return false; // 짝 없는 '{' 는 리터럴 — 스캔 종료
    if (close === 0) return true; // `{}` = 빈 자리
    rest = after.slice(close + 1);
  }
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
      target: typeof raw.target === 'string' ? raw.target : '',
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
    // 노드는 리터럴 id 이거나 `{자리}` — 비었으면 스켈레톤에 남기지 않는다.
    const target = step.target.trim();
    if (target) base.target = target;
    else delete base.target;
    return base;
  });
}

/** 개별 스텝 유효성 — Primitive 는 action 필수, PackRef 는 UUID pack_id 필수.
 * 어느 kind든 target 에 빈 자리 `{}` 가 있으면 무효(서버가 422 로 막는 것). */
export function isStepValid(step: SkeletonStep): boolean {
  const kindOk =
    step.kind === 'Primitive' ? step.action.trim().length > 0 : UUID_RE.test(step.pack_id);
  return kindOk && !targetHasEmptyPlaceholder(step.target);
}

/** 모든 스텝이 유효한지 — 빈 골격(스텝 0)도 유효(서버가 허용). */
export function isSkeletonValid(steps: SkeletonStep[]): boolean {
  return steps.every(isStepValid);
}

/** 골격 파일이 골격이 아닐 때 — 다이얼로그가 로케일 키로 바꿔 보인다. */
export type TemplateFileProblem = 'notJson' | 'notSkeleton' | 'invalidSkeleton';
export class TemplateFileError extends Error {
  readonly problem: TemplateFileProblem;
  constructor(problem: TemplateFileProblem) {
    super(problem);
    this.problem = problem;
  }
}

export interface ParsedTemplateFile {
  name: string | null;
  description: string | null;
  /** 서버에 그대로 싣는 `mission_skeleton`. */
  skeleton: unknown[];
}

/**
 * 골격 파일(JSON) → 생성 입력. 서버가 주는 `JobTemplate` `{ name, description,
 * mission_skeleton }` 을 되돌려 받거나(왕복) 골격 배열만 받는다. 스텝은 객체이고
 * `kind` 는 Primitive | PackRef 여야 하며(서버 `validate_skeleton` 과 같은 규칙),
 * 편집기 규칙(`isSkeletonValid`)도 통과해야 한다 — 서버 422 를 파일 고를 때 잡는다.
 */
export function parseTemplateFile(text: string): ParsedTemplateFile {
  let json: unknown;
  try {
    json = JSON.parse(text);
  } catch {
    throw new TemplateFileError('notJson');
  }
  let name: string | null = null;
  let description: string | null = null;
  let skeleton: unknown;
  if (Array.isArray(json)) {
    skeleton = json;
  } else {
    const root = asRecord(json);
    if (!json || typeof json !== 'object') throw new TemplateFileError('notSkeleton');
    name = typeof root.name === 'string' && root.name.trim() ? root.name.trim() : null;
    description = typeof root.description === 'string' ? root.description : null;
    skeleton = root.mission_skeleton;
  }
  if (!Array.isArray(skeleton)) throw new TemplateFileError('notSkeleton');
  const shaped = skeleton.every((step) => {
    const kind = asRecord(step).kind;
    return typeof step === 'object' && step !== null && (kind === 'Primitive' || kind === 'PackRef');
  });
  if (!shaped || !isSkeletonValid(parseSkeleton(skeleton))) {
    throw new TemplateFileError('invalidSkeleton');
  }
  return { name, description, skeleton };
}
