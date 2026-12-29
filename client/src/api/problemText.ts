import type { TFunction } from 'i18next';

import type { ProblemDetail } from './types';

/** The namespaces holding a server's codes: Solution's, the fleet's and the order simulator's. */
type ProblemNamespace = 'solution' | 'fleet' | 'simulation';

/**
 * Codes with words of their own for one value of a parameter, under the code and the suffix `as`; a
 * refused delete reads under `onDelete` where the same code and value mean another thing there.
 */
const VARIANTS: Readonly<Record<string, { param: string; value: string; as: string; onDelete?: string }>> = {
  'fleet_pair.other_running': { param: 'by_report', value: 'true', as: 'by_report' },
  'fleet_pair.takes_over': { param: 'last_records', value: 'unknown', as: 'records_unknown' },
  'fleet_pair.other_held_last': { param: 'last_records', value: 'unknown', as: 'records_unknown' },
  'record.reference_invalid': {
    param: 'constraint',
    value: 'job_templates_payload_id_fkey',
    as: 'payload_gone',
    onDelete: 'payload_held',
  },
};

/**
 * The words for a problem a server gave a code, in the operator's language, with the wait before
 * asking again when it names one; `null` for a problem without a code, or with one the console has
 * no words for. A server's own codes read under `server`, those of the software Solution passed the
 * request to under `software.refusal`. See ADR-076.
 *
 * @param t - Bound to the namespace of the server that answered.
 * @param deleting - Whether a delete was refused.
 */
export function problemText<Ns extends ProblemNamespace>(
  t: TFunction<Ns>,
  problem: ProblemDetail | undefined,
  deleting = false,
): string | null {
  const code = problem?.reason_code;
  if (typeof code !== 'string' || !code) return null;
  const params = (problem?.reason_params ?? {}) as Record<string, string>;
  const variant = VARIANTS[code];
  const applies = variant && params[variant.param] === variant.value;
  const context = applies ? ((deleting && variant.onDelete) || variant.as) : undefined;
  // The key is built from what the server sent, so it is outside the typed key set.
  const word = t as unknown as (key: string, options: Record<string, unknown>) => unknown;
  const words = [`server.${code}`, `software.refusal.${code}`]
    // A code that names a group of messages reads as that group, not as a sentence.
    .map((key) => word(key, { ...params, context, defaultValue: '', returnObjects: true }))
    .find((found): found is string => typeof found === 'string' && found !== '');
  if (!words) return null;
  const secs = typeof problem?.retry_after_secs === 'number' ? problem.retry_after_secs : 0;
  return secs > 0 ? `${words} ${word('solution:software.refusal.retry', { secs })}` : words;
}

/** The JSON error body of a refused response; `undefined` for any other body. */
function problemOf(body: string): ProblemDetail | undefined {
  try {
    const parsed: unknown = JSON.parse(body);
    return typeof parsed === 'object' && parsed !== null ? (parsed as ProblemDetail) : undefined;
  } catch {
    return undefined;
  }
}

/**
 * What a refused response says, as the operator reads it: the words for its code, else the server's
 * sentence, else a body that is not JSON as it stands, else `HTTP <status>`. The problem comes
 * beside them when the body is the JSON error body.
 *
 * @param t - Bound to the namespace of the server that answered.
 */
export async function readRefusal<Ns extends ProblemNamespace>(
  response: Response,
  t: TFunction<Ns>,
): Promise<{ message: string; problem?: ProblemDetail }> {
  let body = '';
  try {
    body = await response.text();
  } catch {
    // A body that cannot be read leaves the status to say it.
  }
  const problem = problemOf(body);
  const sentence = problem ? problem.error : body;
  const message = problemText(t, problem) ?? (typeof sentence === 'string' && sentence ? sentence : null);
  return { message: message ?? `HTTP ${response.status}`, problem };
}
