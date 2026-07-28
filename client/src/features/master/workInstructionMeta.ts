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
