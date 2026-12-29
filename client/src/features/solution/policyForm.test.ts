import { describe, expect, it } from 'vitest';
import solutionApi from '../../../../servers/solution/openapi.json' with { type: 'json' };
import ko from '../../locales/ko/solution.json' with { type: 'json' };
import en from '../../locales/en/solution.json' with { type: 'json' };
import zh from '../../locales/zh/solution.json' with { type: 'json' };
import {
  POLICY_OPTIONS,
  policyOptionShown,
  policyProblems,
  policyRefusal,
  policyToSave,
  policyValuesOf,
  setPolicyCount,
  unknownPolicyKeys,
} from './policyForm';

interface Schema {
  type?: string;
  enum?: string[];
  default?: unknown;
  properties?: Record<string, Schema>;
  oneOf?: { $ref: string }[];
  $ref?: string;
}

const schemas = (solutionApi as unknown as { components: { schemas: Record<string, Schema> } }).components.schemas;

function deref(schema: Schema): Schema {
  const ref = schema.$ref ?? schema.oneOf?.[0]?.$ref;
  return ref ? schemas[ref.split('/').pop()!] : schema;
}

/** Every leaf of the published policy schema with its default and, for words, its vocabulary. */
function publishedOptions(): Map<string, { def: unknown; vocabulary: string[] | null }> {
  const out = new Map<string, { def: unknown; vocabulary: string[] | null }>();
  for (const [top, prop] of Object.entries(schemas.PolicyDocument.properties ?? {})) {
    const target = deref(prop);
    if (target.type === 'object') {
      for (const [field, inner] of Object.entries(target.properties ?? {})) {
        const leaf = deref(inner);
        out.set(`${top}.${field}`, { def: inner.default, vocabulary: leaf.enum ?? null });
      }
    } else {
      out.set(top, { def: prop.default, vocabulary: target.enum ?? null });
    }
  }
  return out;
}

describe('policy options', () => {
  it('match the published policy schema: every option, its default and its words', () => {
    const published = publishedOptions();
    expect(new Set(POLICY_OPTIONS.map((o) => o.key))).toEqual(new Set(published.keys()));
    for (const option of POLICY_OPTIONS) {
      const p = published.get(option.key)!;
      // The document has no port as nothing, and the form as empty text.
      expect(option.input.kind === 'port' ? null : option.def, option.key).toEqual(p.def ?? null);
      if (option.input.kind === 'choice') {
        expect(new Set(option.input.options), option.key).toEqual(new Set(p.vocabulary));
      } else {
        expect(p.vocabulary, option.key).toBeNull();
      }
    }
  });
});

describe('policy option words', () => {
  // The form looks option words up by dotted key, which the typed translator cannot check.
  it.each([
    ['ko', ko],
    ['en', en],
    ['zh', zh],
  ])('are all in %s: each option has a name, a hint and every value word', (_lang, locale) => {
    const options = (locale as unknown as { detail: { policies: { options: unknown } } }).detail.policies.options;
    const at = (path: string): unknown =>
      path.split('.').reduce<unknown>((node, part) => (node as Record<string, unknown> | undefined)?.[part], options);
    for (const option of POLICY_OPTIONS) {
      expect(typeof at(`${option.key}.label`), `${option.key}.label`).toBe('string');
      expect(typeof at(`${option.key}.hint`), `${option.key}.hint`).toBe('string');
      if (option.input.kind === 'choice') {
        for (const word of option.input.options) {
          expect(typeof at(`${option.key}.values.${word}`), `${option.key}.values.${word}`).toBe('string');
        }
      }
    }
  });
});

describe('policyValuesOf', () => {
  it('fills what a document leaves out with defaults', () => {
    const values = policyValuesOf({ charge: { low_soc: 0.25 }, order_targets: 'id' });
    expect(values['charge.low_soc']).toBe(0.25);
    expect(values['charge.target_soc']).toBe(0.9);
    expect(values.order_targets).toBe('id');
    expect(values['traffic.laden']).toBe('gives_way');
  });

  it('reads a value the form cannot hold, or no document at all, as the default', () => {
    expect(policyValuesOf({ traffic: { laden: 'sometimes' } })['traffic.laden']).toBe('gives_way');
    expect(policyValuesOf(null)['restart.quarantine']).toBe('on');
    expect(policyValuesOf([1, 2])['stop.unstarted']).toBe('cancel');
  });
});

describe('unknownPolicyKeys and setPolicyCount', () => {
  it('names keys that are no option, at either level', () => {
    expect(unknownPolicyKeys({ charge: { low_soc: 0.2, lowsoc: 0.2 }, aging: 3, order_targets: 'id' })).toEqual([
      'charge.lowsoc',
      'aging',
    ]);
    expect(unknownPolicyKeys(null)).toEqual([]);
  });

  it('counts options a document sets, not its top-level keys', () => {
    expect(setPolicyCount({ charge: { low_soc: 0.2, target_soc: 0.8 }, order_targets: 'id', aging: 1 })).toBe(3);
    expect(setPolicyCount({})).toBe(0);
  });
});

describe('policyToSave', () => {
  it('writes only what changed onto what the document already set, dropping keys that are no option', () => {
    const stored = { charge: { low_soc: 0.3 }, aging: 3 };
    const values = { ...policyValuesOf(stored), 'traffic.laden': 'holds' as const };
    expect(policyToSave(stored, values)).toEqual({ charge: { low_soc: 0.3 }, traffic: { laden: 'holds' } });
  });

  it('keeps an empty document empty when nothing changed', () => {
    expect(policyToSave({}, policyValuesOf({}))).toEqual({});
  });

  it('writes a value set back to its default once the document had set it', () => {
    const stored = { order_targets: 'id' };
    expect(policyToSave(stored, { ...policyValuesOf(stored), order_targets: 'auto' })).toEqual({ order_targets: 'auto' });
  });
});

describe('the put-away port', () => {
  it('is written as its id, and left out where none is set', () => {
    const base = policyValuesOf({});
    const port = 'payload_hold.put_away_at';
    expect(policyToSave({}, { ...base, [port]: ' P-9 ' })).toEqual({ payload_hold: { put_away_at: 'P-9' } });
    const stored = { payload_hold: { put_away_at: 'P-9' } };
    expect(policyToSave(stored, policyValuesOf(stored))).toEqual(stored);
    expect(policyToSave(stored, { ...policyValuesOf(stored), [port]: '' })).toEqual({});
  });
});

describe('policyProblems', () => {
  it('passes the defaults', () => {
    expect(policyProblems(policyValuesOf({}))).toEqual({});
  });

  it('wants a state of charge within 0 – 1, whole seconds, and the start below the end', () => {
    const base = policyValuesOf({});
    expect(policyProblems({ ...base, 'charge.target_soc': 1.2 })).toEqual({ 'charge.target_soc': 'range' });
    expect(policyProblems({ ...base, 'traffic.reroute_after_s': 1.5 })).toEqual({ 'traffic.reroute_after_s': 'wholeSeconds' });
    expect(policyProblems({ ...base, 'charge.low_soc': 0.9 })).toEqual({ 'charge.low_soc': 'belowTarget' });
  });
});

describe('raising waiting orders', () => {
  const base = policyValuesOf({});
  const raise = { ...base, 'orders.waiting': 'raise' };
  const after = POLICY_OPTIONS.find((o) => o.key === 'orders.raise_after_s')!;

  it('takes 1 – 86400 whole seconds, as the server does', () => {
    for (const ok of [1, 86_400]) expect(policyProblems({ ...raise, 'orders.raise_after_s': ok })).toEqual({});
    for (const bad of [0, 86_401, 1.5]) {
      expect(policyProblems({ ...raise, 'orders.raise_after_s': bad })).toEqual({ 'orders.raise_after_s': 'raiseSeconds' });
    }
  });

  it('shows how long to wait only where waiting raises, or while its value blocks the save', () => {
    expect(policyOptionShown(after, base)).toBe(false);
    expect(policyOptionShown(after, raise)).toBe(true);
    expect(policyOptionShown(after, base, 'raiseSeconds')).toBe(true);
  });
});

describe('how far ahead a way is let on', () => {
  it('takes 1 – 10 whole nodes, as the server does, and places its refusal on the option', () => {
    const base = policyValuesOf({});
    for (const ok of [1, 10]) expect(policyProblems({ ...base, 'traffic.release_nodes': ok })).toEqual({});
    for (const bad of [0, 11, 2.5]) {
      expect(policyProblems({ ...base, 'traffic.release_nodes': bad })).toEqual({ 'traffic.release_nodes': 'releaseNodes' });
    }
    expect(
      policyRefusal({
        error: 'refused',
        reason_code: 'solution.policy_out_of_range',
        reason_params: { key: 'traffic.release_nodes' },
      }),
    ).toEqual({ kind: 'option', key: 'traffic.release_nodes', problem: 'releaseNodes' });
  });
});

describe('letting a charging robot go for an urgent order', () => {
  const urgentSoc = POLICY_OPTIONS.find((o) => o.key === 'charge.release_for_urgent_soc')!;
  const low = { ...policyValuesOf({}), 'charge.release_for_urgent_soc': 0.3 };

  it.each(['urgent', 'high'])('wants it above the charge start under %s, as the server does', (word) => {
    const values = { ...low, 'charge.release_for_urgent': word };
    expect(policyOptionShown(urgentSoc, values)).toBe(true);
    expect(policyProblems(values)).toEqual({ 'charge.release_for_urgent_soc': 'aboveStart' });
    expect(policyProblems({ ...values, 'charge.release_for_urgent_soc': 0.31 })).toEqual({});
  });

  it('asks nothing of it while no order cuts a charge short', () => {
    expect(policyOptionShown(urgentSoc, low)).toBe(false);
    expect(policyProblems(low)).toEqual({});
  });
});

describe('policyRefusal', () => {
  const refused = (reason_code: string, reason_params: Record<string, string> = {}) =>
    policyRefusal({ error: 'refused', reason_code, reason_params });

  it('places a refusal that names an option on that option', () => {
    expect(refused('solution.policy_low_soc_not_below_target')).toEqual({
      kind: 'option',
      key: 'charge.low_soc',
      problem: 'belowTarget',
    });
    expect(refused('solution.policy_out_of_range', { key: 'charge.target_soc' })).toEqual({
      kind: 'option',
      key: 'charge.target_soc',
      problem: 'range',
    });
    // A refusal of seconds says their range, not a percentage's.
    expect(refused('solution.policy_out_of_range', { key: 'orders.raise_after_s' })).toEqual({
      kind: 'option',
      key: 'orders.raise_after_s',
      problem: 'raiseSeconds',
    });
  });

  it('lists unknown keys, and leaves other refusals about the policy whole', () => {
    expect(refused('solution.policy_unknown_keys', { keys: 'charge.lowsoc, aging' })).toEqual({
      kind: 'unknownKeys',
      keys: ['charge.lowsoc', 'aging'],
    });
    expect(refused('solution.policy_invalid', { reason: 'unknown variant `x`' })).toEqual({ kind: 'other' });
    expect(refused('solution.map_version_not_published')).toBeNull();
    expect(policyRefusal(undefined)).toBeNull();
  });
});
