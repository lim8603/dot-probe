/**
 * Editing model for a job template's mission skeleton (ADR-021).
 *
 * `mission_skeleton` arrives from the server as a JSONB array (`unknown`). The editor handles a
 * sequential step list only; each step's `kind` is Primitive (a standard VDA5050 action) or PackRef
 * (a reference to a work instruction). Fields the form cannot edit (such as a Primitive's `params`)
 * are preserved from the original, as `capabilityList` does.
 */

const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

export type StepKind = 'Primitive' | 'PackRef';

export interface SkeletonStep {
  /** Stable React key, so reordering or deleting does not move input focus. */
  key: string;
  kind: StepKind;
  /** Primitive only: the standard VDA5050 action name. */
  action: string;
  /** PackRef only: id of the referenced work instruction (head). */
  pack_id: string;
  /**
   * Node the step stands at: a literal id or a `{placeholder}` token the order fills in. The server
   * derives the template's placeholders from this target.
   */
  target: string;
  /** Original fields the form cannot see (such as `params`), preserved on save. */
  raw: Record<string, unknown>;
}

/**
 * Whether the target contains an empty placeholder `{}` that nothing can fill. Same rule as the
 * server's `validate_skeleton` (an empty name is a 422); the editor catches it before saving.
 */
export function targetHasEmptyPlaceholder(target: string): boolean {
  let rest = target;
  for (;;) {
    const open = rest.indexOf('{');
    if (open < 0) return false;
    const after = rest.slice(open + 1);
    const close = after.indexOf('}');
    if (close < 0) return false; // An unpaired '{' is literal; stop scanning.
    if (close === 0) return true; // `{}` is an empty placeholder.
    rest = after.slice(close + 1);
  }
}

function asRecord(value: unknown): Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : {};
}

/** Server skeleton (JSONB array) to editor steps. Unknown shapes are leniently read as Primitive. */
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

/**
 * Editor steps to server skeleton. Writes only the active kind's fields and keeps other original
 * fields (a PackRef drops `action` and `params`).
 */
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
    // The node is a literal id or a `{placeholder}`; an empty one is left out of the skeleton.
    const target = step.target.trim();
    if (target) base.target = target;
    else delete base.target;
    return base;
  });
}

/**
 * Validity of one step: a Primitive needs an action, a PackRef a UUID `pack_id`. Either kind is
 * invalid when its target has an empty placeholder `{}` (which the server rejects with 422).
 */
export function isStepValid(step: SkeletonStep): boolean {
  const kindOk =
    step.kind === 'Primitive' ? step.action.trim().length > 0 : UUID_RE.test(step.pack_id);
  return kindOk && !targetHasEmptyPlaceholder(step.target);
}

/** Whether every step is valid; an empty skeleton (no steps) is valid, as the server allows. */
export function isSkeletonValid(steps: SkeletonStep[]): boolean {
  return steps.every(isStepValid);
}

/** Why a template file is not a usable skeleton; the dialog maps it to a locale key. */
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
  /** `mission_skeleton` sent to the server as is. */
  skeleton: unknown[];
  /** The payload type the file says, by its name or its id; `null` = none said. */
  payload: string | null;
}

/**
 * The registered payload type a template file says ({@link ParsedTemplateFile.payload}); `null` where
 * none is. An export names it, as an id means nothing on another server.
 */
export function payloadSaid<P extends { id: string; name: string }>(said: string, payloads: readonly P[]): P | null {
  return payloads.find((p) => p.name === said) ?? payloads.find((p) => p.id === said) ?? null;
}

/**
 * Template file (JSON) to create input. Accepts an export or a `JobTemplate` as the server returns it
 * (`{ name, description, mission_skeleton }`, with the payload type as `payload`, its name, or as
 * `payload_id`) or a bare skeleton array. Steps
 * must be objects whose `kind` is Primitive or PackRef (the server's `validate_skeleton` rule) and
 * must pass the editor rules (`isSkeletonValid`), so a server 422 is caught when the file is picked.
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
  let payload: string | null = null;
  let skeleton: unknown;
  if (Array.isArray(json)) {
    skeleton = json;
  } else {
    const root = asRecord(json);
    if (!json || typeof json !== 'object') throw new TemplateFileError('notSkeleton');
    name = typeof root.name === 'string' && root.name.trim() ? root.name.trim() : null;
    description = typeof root.description === 'string' ? root.description : null;
    payload = [root.payload, root.payload_id].find((v): v is string => typeof v === 'string' && v !== '') ?? null;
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
  return { name, description, skeleton, payload };
}
