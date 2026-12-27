import type { TFunction } from 'i18next';

import type { ProblemDetail } from './types';

/** The namespaces holding a server's codes: Solution's, the fleet's and the order simulator's. */
type ProblemNamespace = 'solution' | 'fleet' | 'simulation';

/**
 * Codes with words of their own for when a value is `"true"`, named after that value's key
 * (`other_running_by_report`).
 */
const FLAG_VARIANTS: Readonly<Record<string, string>> = {
  'fleet_pair.other_running': 'by_report',
};

/**
 * The words for a problem a server gave a code, in the operator's language, with the wait before
 * asking again when it names one; `null` for a problem without a code, or with one the console has
 * no words for. A server's own codes read under `server`, those of the software Solution passed the
 * request to under `software.refusal`. See ADR-076.
 *
 * @param t - Bound to the namespace of the server that answered.
 */
export function problemText<Ns extends ProblemNamespace>(
  t: TFunction<Ns>,
  problem: ProblemDetail | undefined,
): string | null {
  const code = problem?.reason_code;
  if (typeof code !== 'string' || !code) return null;
  const params = (problem?.reason_params ?? {}) as Record<string, string>;
  const flag = FLAG_VARIANTS[code];
  const context = flag && params[flag] === 'true' ? flag : undefined;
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
