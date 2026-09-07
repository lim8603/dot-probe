import type { ChipProps } from '@mui/material';
import { type components } from '../../api/types';

type InstructionStep = components['schemas']['InstructionStep'];
type StepInput = components['schemas']['StepInput'];

/**
 * 작업지시서(WorkInstructionPack) 공통 메타 — 승인 상태·스텝 카테고리·리치 본문
 * 코덱 (TASK-137, design_decisions_task_command §F).
 *
 * 콘텐츠 모델: 작업지시서 = 로봇이 읽고 해석하는 **해석형 리치 가이드**. 각 스텝의
 * 본체는 자연어 `body` 이고, `step_type` 은 구조 드라이버가 아니라 **선택적 서술
 * 카테고리**다. 서버 스키마(`instruction_steps.parameters` JSONB)에는
 * `{ body }` 컨벤션으로 본문을 담는다.
 */

/** 승인 상태머신 값 (BR-SOL-08). 편집은 Draft 에서만. */
export const APPROVAL_STATES = ['Draft', 'Review', 'Approved', 'Superseded'] as const;

/** 선택적 서술 카테고리 어휘 (§F — 강제 enum 아님, 비워도 됨). */
export const STEP_CATEGORIES = ['move', 'perceive', 'manipulate', 'verify'] as const;
export type StepCategory = (typeof STEP_CATEGORIES)[number];

/** 편집기 작업 사본 — 새 스텝은 서버 id 가 없어 로컬 `key` 로 React 정체성을 준다. */
export interface InstructionEditStep {
  key: string;
  /** 카테고리(선택) — '' 이면 미분류. */
  step_type: string;
  /** 자연어 지시 본문(필수 입력). */
  body: string;
}

/** `parameters`(JSON) 에서 리치 본문을 꺼낸다 — `{ body }` 컨벤션, 없으면 빈 문자열. */
export function stepBody(parameters: unknown): string {
  if (parameters && typeof parameters === 'object' && !Array.isArray(parameters)) {
    const value = (parameters as Record<string, unknown>).body;
    if (typeof value === 'string') return value;
  }
  return '';
}

/** 서버 스텝 → 편집기 작업 사본. */
export function toEditSteps(steps: InstructionStep[]): InstructionEditStep[] {
  return steps.map((s, i) => ({
    key: s.id ?? `seed-${i}`,
    step_type: s.step_type ?? '',
    body: stepBody(s.parameters),
  }));
}

/** 편집기 작업 사본 → 서버 입력. 배열 순서가 곧 sequence(서버가 재배정). */
export function toStepInputs(steps: InstructionEditStep[]): StepInput[] {
  return steps.map((s) => ({ step_type: s.step_type, parameters: { body: s.body } }));
}

/** 승인 상태 → MUI Chip 색/변형. Superseded 는 흐린 중립. */
export function statusChipColor(state: string): ChipProps['color'] {
  switch (state) {
    case 'Approved':
      return 'success';
    case 'Review':
      return 'warning';
    default:
      return 'default';
  }
}

/** 스텝 카테고리 → Chip 색 (읽기뷰/편집기 공용). */
export function categoryChipColor(category: string): ChipProps['color'] {
  switch (category) {
    case 'move':
      return 'info';
    case 'perceive':
      return 'secondary';
    case 'manipulate':
      return 'warning';
    case 'verify':
      return 'success';
    default:
      return 'default';
  }
}

/** 팩 파일이 팩이 아닐 때 — 다이얼로그가 로케일 키로 바꿔 보인다. */
export type PackFileProblem = 'notJson' | 'notPack';
export class PackFileError extends Error {
  readonly problem: PackFileProblem;
  constructor(problem: PackFileProblem) {
    super(problem);
    this.problem = problem;
  }
}

export interface ParsedPackFile {
  /** 파일이 이름을 들고 있으면 — 다이얼로그의 빈 이름 칸을 채운다. */
  name: string | null;
  steps: StepInput[];
}

/**
 * 팩 파일(JSON) → 생성 입력. 서버가 주는 꼴을 그대로 되돌려 받는다(왕복) —
 * `PackDetail` `{ pack: { name }, steps }` · `UpsertPack` `{ name, steps }` · 스텝 배열.
 * 스텝은 객체여야 하고, `parameters` 가 없으면 `{ body }` 컨벤션으로 감싼다.
 */
export function parsePackFile(text: string): ParsedPackFile {
  let json: unknown;
  try {
    json = JSON.parse(text);
  } catch {
    throw new PackFileError('notJson');
  }
  const record = (v: unknown): Record<string, unknown> | null =>
    v && typeof v === 'object' && !Array.isArray(v) ? (v as Record<string, unknown>) : null;
  let name: string | null = null;
  let rawSteps: unknown;
  if (Array.isArray(json)) {
    rawSteps = json;
  } else {
    const root = record(json);
    if (!root) throw new PackFileError('notPack');
    const pack = record(root.pack);
    const nameValue = pack?.name ?? root.name;
    name = typeof nameValue === 'string' && nameValue.trim() ? nameValue.trim() : null;
    rawSteps = root.steps;
  }
  if (!Array.isArray(rawSteps)) throw new PackFileError('notPack');
  const steps = rawSteps.map((raw): StepInput => {
    const step = record(raw);
    if (!step) throw new PackFileError('notPack');
    const parameters =
      record(step.parameters) ?? (typeof step.body === 'string' ? { body: step.body } : {});
    return { step_type: typeof step.step_type === 'string' ? step.step_type : '', parameters };
  });
  return { name, steps };
}
