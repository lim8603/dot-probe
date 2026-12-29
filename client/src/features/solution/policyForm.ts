/**
 * The site options of a solution's policy document (`policy_json`) as the console's form reads
 * them: which options there are, how each is entered, and their defaults.
 *
 * The document's one definition is the server's policy contract; this table restates it for the
 * form, and `policyForm.test.ts` holds it to the published OpenAPI schema, so an option added there
 * fails the test until the form has it.
 */

import type { ProblemDetail } from '../../api/types';

/** Dotted path of one option in the document, as the server names it in a refusal. */
export type PolicyKey =
  | 'charge.low_soc'
  | 'charge.target_soc'
  | 'charge.release_for_work_soc'
  | 'charge.release_for_urgent'
  | 'charge.release_for_urgent_soc'
  | 'charge.when_done'
  | 'work.when_done'
  | 'traffic.laden'
  | 'traffic.give_way_to'
  | 'traffic.release_nodes'
  | 'traffic.reroute_after_s'
  | 'traffic.speed_cap'
  | 'order_targets'
  | 'orders.waiting'
  | 'orders.raise_after_s'
  | 'stop.unstarted'
  | 'restart.quarantine'
  | 'payload_hold.min_grade'
  | 'payload_hold.exception_report'
  | 'payload_hold.on_stop'
  | 'payload_hold.on_cancel'
  | 'payload_hold.on_mismatch'
  | 'payload_hold.put_away_at';

/**
 * How an option is entered: one of a closed set of words, a state of charge (stored 0 – 1, shown
 * as a percentage), whole seconds, from 0 unless a range is given, a whole number of route nodes, or the
 * id of a port, empty for none.
 */
export type PolicyInput =
  | { kind: 'choice'; options: readonly string[] }
  | { kind: 'soc' }
  | { kind: 'seconds'; range?: { min: number; max: number } }
  | { kind: 'nodes'; range: { min: number; max: number } }
  | { kind: 'port' };

export interface PolicyOption {
  key: PolicyKey;
  input: PolicyInput;
  def: string | number;
  /** The choices that make the fleet read this option; under any other the form leaves it out. */
  readWhen?: { key: PolicyKey; in: readonly string[] };
}

/** Screen groups of options. They gather related options and do not follow the document's sections. */
export type PolicyGroup = 'charge' | 'traffic' | 'orders' | 'payloadHold';

const choice = (...options: string[]): PolicyInput => ({ kind: 'choice', options });

/** Every option, in screen order within its group. */
export const POLICY_GROUPS: readonly { group: PolicyGroup; options: readonly PolicyOption[] }[] = [
  {
    group: 'charge',
    options: [
      { key: 'charge.low_soc', input: { kind: 'soc' }, def: 0.3 },
      { key: 'charge.target_soc', input: { kind: 'soc' }, def: 0.9 },
      { key: 'charge.release_for_work_soc', input: { kind: 'soc' }, def: 0.8 },
      { key: 'charge.release_for_urgent', input: choice('off', 'urgent', 'high'), def: 'off' },
      {
        key: 'charge.release_for_urgent_soc',
        input: { kind: 'soc' },
        def: 0.5,
        readWhen: { key: 'charge.release_for_urgent', in: ['urgent', 'high'] },
      },
      { key: 'charge.when_done', input: choice('wait_node', 'stay'), def: 'wait_node' },
    ],
  },
  {
    group: 'traffic',
    options: [
      { key: 'work.when_done', input: choice('wait_node', 'stay'), def: 'wait_node' },
      { key: 'traffic.laden', input: choice('gives_way', 'holds'), def: 'gives_way' },
      { key: 'traffic.give_way_to', input: choice('free_node', 'wait_node'), def: 'free_node' },
      { key: 'traffic.release_nodes', input: { kind: 'nodes', range: { min: 1, max: 10 } }, def: 3 },
      { key: 'traffic.reroute_after_s', input: { kind: 'seconds' }, def: 0 },
      { key: 'traffic.speed_cap', input: choice('off', 'on'), def: 'off' },
    ],
  },
  {
    group: 'orders',
    options: [
      { key: 'order_targets', input: choice('auto', 'id'), def: 'auto' },
      { key: 'orders.waiting', input: choice('keep', 'raise'), def: 'keep' },
      {
        key: 'orders.raise_after_s',
        input: { kind: 'seconds', range: { min: 1, max: 86_400 } },
        def: 1800,
        readWhen: { key: 'orders.waiting', in: ['raise'] },
      },
      { key: 'stop.unstarted', input: choice('cancel', 'hold'), def: 'cancel' },
      { key: 'restart.quarantine', input: choice('on', 'off'), def: 'on' },
    ],
  },
  {
    group: 'payloadHold',
    options: [
      { key: 'payload_hold.min_grade', input: choice('L1', 'L2', 'L3'), def: 'L2' },
      { key: 'payload_hold.exception_report', input: choice('silent', 'notify'), def: 'silent' },
      { key: 'payload_hold.on_stop', input: choice('inherit', 'wait'), def: 'inherit' },
      {
        key: 'payload_hold.on_cancel',
        input: choice('refuse_continue', 'refuse_wait', 'accept_hold'),
        def: 'refuse_continue',
      },
      { key: 'payload_hold.on_mismatch', input: choice('wait', 'put_away', 'carry_on'), def: 'wait' },
      // Always shown: a payload type may have a payload put away though the site does not.
      { key: 'payload_hold.put_away_at', input: { kind: 'port' }, def: '' },
    ],
  },
];

export const POLICY_OPTIONS: readonly PolicyOption[] = POLICY_GROUPS.flatMap((g) => g.options);

const OPTION_BY_KEY = new Map(POLICY_OPTIONS.map((o) => [o.key, o]));

/** Every option's value as the fleet acts on it: the document's where it says, the default where not. */
export type PolicyValues = Record<PolicyKey, string | number>;

type Doc = Record<string, unknown>;

function asObject(value: unknown): Doc | null {
  return value !== null && typeof value === 'object' && !Array.isArray(value) ? (value as Doc) : null;
}

/** The value a document holds at a dotted path, or `undefined` where it says nothing. */
function at(doc: unknown, key: string): unknown {
  let node: unknown = doc;
  for (const part of key.split('.')) {
    const obj = asObject(node);
    if (!obj || !(part in obj)) return undefined;
    node = obj[part];
  }
  return node;
}

function fits(option: PolicyOption, value: unknown): value is string | number {
  switch (option.input.kind) {
    case 'choice':
      return typeof value === 'string' && option.input.options.includes(value);
    case 'soc':
    case 'seconds':
    case 'nodes':
      return typeof value === 'number' && Number.isFinite(value);
    case 'port':
      return typeof value === 'string';
  }
}

/**
 * Reads a stored document into every option's value. A key it does not set, or sets to a value
 * this form cannot hold, reads as the default: a stored document is shown, not judged; the server
 * judges a document as it is saved.
 */
export function policyValuesOf(doc: unknown): PolicyValues {
  const values = {} as PolicyValues;
  for (const option of POLICY_OPTIONS) {
    const value = at(doc, option.key);
    values[option.key] = fits(option, value) ? value : option.def;
  }
  return values;
}

/** Dotted paths a stored document holds that are no option, which the fleet leaves unread. */
export function unknownPolicyKeys(doc: unknown): string[] {
  const obj = asObject(doc);
  if (!obj) return [];
  const sections = new Set(POLICY_OPTIONS.map((o) => o.key.split('.')[0]));
  const unknown: string[] = [];
  for (const [top, value] of Object.entries(obj)) {
    if (!sections.has(top)) {
      unknown.push(top);
      continue;
    }
    if (OPTION_BY_KEY.has(top as PolicyKey)) continue;
    const inner = asObject(value);
    if (!inner) continue;
    for (const field of Object.keys(inner)) {
      if (!OPTION_BY_KEY.has(`${top}.${field}` as PolicyKey)) unknown.push(`${top}.${field}`);
    }
  }
  return unknown;
}

/** How many options a stored document sets itself, the rest being defaults. */
export function setPolicyCount(doc: unknown): number {
  return POLICY_OPTIONS.filter((o) => at(doc, o.key) !== undefined).length;
}

/**
 * The document to save from the form's values.
 *
 * Only what changed is written: an option the stored document leaves to its default stays left
 * out unless the form now sets another value, so saving another tab does not freeze every default
 * into the solution. Keys that are no option are dropped, since saving refuses them.
 */
export function policyToSave(stored: unknown, values: PolicyValues): Doc {
  const before = policyValuesOf(stored);
  const out: Doc = {};
  const put = (key: string, value: unknown) => {
    const [top, field] = key.split('.');
    if (field === undefined) {
      out[top] = value;
      return;
    }
    const section = asObject(out[top]) ?? {};
    section[field] = value;
    out[top] = section;
  };
  for (const option of POLICY_OPTIONS) {
    const value = values[option.key];
    const had = at(stored, option.key) !== undefined && fits(option, at(stored, option.key));
    if (option.input.kind === 'port') {
      // The document says no port by leaving it out.
      const port = String(value).trim();
      if (port) put(option.key, port);
      continue;
    }
    if (had || value !== before[option.key]) put(option.key, value);
  }
  return out;
}

/** What is wrong with one option's value, as a translation key under `detail.policies.invalid`. */
export type PolicyProblem = 'range' | 'belowTarget' | 'wholeSeconds' | 'raiseSeconds' | 'releaseNodes' | 'aboveStart';

/** The problem that says what an option's range is. */
function rangeProblem(input: PolicyInput): PolicyProblem {
  if (input.kind === 'nodes') return 'releaseNodes';
  if (input.kind !== 'seconds') return 'range';
  return input.range ? 'raiseSeconds' : 'wholeSeconds';
}

/** Whether the fleet reads an option under the values beside it. */
function isRead(option: PolicyOption, values: PolicyValues): boolean {
  return !option.readWhen || option.readWhen.in.includes(String(values[option.readWhen.key]));
}

/**
 * Whether the form shows an option: always, unless the fleet reads it under another choice only. One
 * whose value cannot be saved stays, as the save waits on it.
 */
export function policyOptionShown(option: PolicyOption, values: PolicyValues, problem?: PolicyProblem): boolean {
  return isRead(option, values) || problem !== undefined;
}

/** Problems the form can see before saving, by option; empty when the values can be saved. */
export function policyProblems(values: PolicyValues): Partial<Record<PolicyKey, PolicyProblem>> {
  const problems: Partial<Record<PolicyKey, PolicyProblem>> = {};
  for (const option of POLICY_OPTIONS) {
    const value = values[option.key];
    if (option.input.kind === 'soc' && (typeof value !== 'number' || value < 0 || value > 1)) {
      problems[option.key] = 'range';
    }
    if (option.input.kind === 'seconds' || option.input.kind === 'nodes') {
      const { min, max } = option.input.range ?? { min: 0, max: Infinity };
      if (typeof value !== 'number' || !Number.isInteger(value) || value < min || value > max) {
        problems[option.key] = rangeProblem(option.input);
      }
    }
  }
  const low = values['charge.low_soc'];
  const target = values['charge.target_soc'];
  if (!problems['charge.low_soc'] && !problems['charge.target_soc'] && Number(low) >= Number(target)) {
    problems['charge.low_soc'] = 'belowTarget';
  }
  const urgent = OPTION_BY_KEY.get('charge.release_for_urgent_soc');
  if (urgent && !problems[urgent.key] && isRead(urgent, values) && Number(values[urgent.key]) <= Number(low)) {
    problems[urgent.key] = 'aboveStart';
  }
  return problems;
}

/**
 * Where a save refusal about the policy belongs, read from its code: a value out of range names its
 * option, unknown keys are listed, and anything else about the policy (a word outside an option's
 * vocabulary) stays as the server worded it. `null` = the refusal is not about the policy.
 */
export function policyRefusal(
  problem: ProblemDetail | undefined,
): { kind: 'option'; key: PolicyKey; problem: PolicyProblem } | { kind: 'unknownKeys'; keys: string[] } | { kind: 'other' } | null {
  const code = problem?.reason_code;
  const params = (problem?.reason_params ?? {}) as Record<string, string>;
  if (code === 'solution.policy_low_soc_not_below_target') {
    return { kind: 'option', key: 'charge.low_soc', problem: 'belowTarget' };
  }
  if (code === 'solution.policy_unknown_keys') {
    return { kind: 'unknownKeys', keys: (params.keys ?? '').split(',').map((k) => k.trim()).filter(Boolean) };
  }
  if (code === 'solution.policy_invalid') return { kind: 'other' };
  if (code !== 'solution.policy_out_of_range') return null;
  const option = OPTION_BY_KEY.get(params.key as PolicyKey);
  return option ? { kind: 'option', key: option.key, problem: rangeProblem(option.input) } : { kind: 'other' };
}
