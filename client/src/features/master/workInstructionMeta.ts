import type { ChipProps } from '@mui/material';
import { type components } from '../../api/types';

type InstructionStep = components['schemas']['InstructionStep'];
type StepInput = components['schemas']['StepInput'];

/**
 * Shared work instruction (`WorkInstructionPack`) helpers: step categories and the rich body codec.
 *
 * Content model: a work instruction is a rich guide the robot reads and interprets. Each step's
 * substance is the natural-language `body`; `step_type` is an optional descriptive category, not
 * a structural driver. The server stores the body in `instruction_steps.parameters` (JSONB) under
 * the `{ body }` convention.
 */

/** Optional descriptive categories; not an enforced enum, and may be left empty. */
export const STEP_CATEGORIES = ['move', 'perceive', 'manipulate', 'verify'] as const;
export type StepCategory = (typeof STEP_CATEGORIES)[number];

/** Editor working copy; new steps have no server id, so a local `key` gives React identity. */
export interface InstructionEditStep {
  key: string;
  /** Category, optional; `''` means uncategorized. */
  step_type: string;
  /** Natural-language instruction body; required. */
  body: string;
}

/** Extracts the rich body from `parameters` (`{ body }` convention); empty string when absent. */
export function stepBody(parameters: unknown): string {
  if (parameters && typeof parameters === 'object' && !Array.isArray(parameters)) {
    const value = (parameters as Record<string, unknown>).body;
    if (typeof value === 'string') return value;
  }
  return '';
}

/** Server steps -> editor working copies. */
export function toEditSteps(steps: InstructionStep[]): InstructionEditStep[] {
  return steps.map((s, i) => {
    const category = stepCategoryOf(s.step_type ?? '');
    return {
      key: s.id ?? `seed-${i}`,
      // A known category in another case opens as that category in the picker; an unknown type
      // stays as written rather than being dropped.
      step_type: (STEP_CATEGORIES as readonly string[]).includes(category) ? category : (s.step_type ?? ''),
      body: stepBody(s.parameters),
    };
  });
}

/** Editor working copies -> server input. Array order is the sequence (the server renumbers). */
export function toStepInputs(steps: InstructionEditStep[]): StepInput[] {
  return steps.map((s) => ({ step_type: s.step_type, parameters: { body: s.body } }));
}

/**
 * A step type as the category key the screen translates and colours by. Packs from files or the API
 * may spell it `Move`; the keys are lower case.
 */
export function stepCategoryOf(stepType: string): string {
  return stepType.trim().toLowerCase();
}

/** Step category -> chip color. */
export function categoryChipColor(category: string): ChipProps['color'] {
  switch (stepCategoryOf(category)) {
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

/** Why a pack file is not a pack; the dialog maps it to a locale key. */
export type PackFileProblem = 'notJson' | 'notPack';
export class PackFileError extends Error {
  readonly problem: PackFileProblem;
  constructor(problem: PackFileProblem) {
    super(problem);
    this.problem = problem;
  }
}

export interface ParsedPackFile {
  /** Name from the file, if any; fills an empty name field in the dialog. */
  name: string | null;
  steps: StepInput[];
}

/**
 * Pack file (JSON) -> create input. Accepts what the server returns, so export and import round-trip:
 * `PackDetail` `{ pack: { name }, steps }`, `UpsertPack` `{ name, steps }`, or a bare step array.
 * Each step must be an object; without `parameters`, a string `body` is wrapped as `{ body }`.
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
