import type { TFunction } from 'i18next';

import type { ProblemDetail } from './types';

/**
 * The words for a problem the server gave a code, in the operator's language, with the wait before
 * asking again when it names one; `null` for a problem without a code, or with one the console has
 * no words for. The server's own codes read under `server`, those of the software it passed the
 * request to under `software.refusal`. See ADR-076.
 *
 * @param t - Bound to the `solution` namespace.
 */
export function problemText(t: TFunction<'solution'>, problem: ProblemDetail | undefined): string | null {
  const code = problem?.reason_code;
  if (typeof code !== 'string' || !code) return null;
  const params = (problem?.reason_params ?? {}) as Record<string, string>;
  const words = [`server.${code}`, `software.refusal.${code}`]
    // A code that names a group of messages reads as that group, not as a sentence.
    .map((key): unknown => t(key as 'server.gate', { ...params, defaultValue: '', returnObjects: true }))
    .find((found): found is string => typeof found === 'string' && found !== '');
  if (!words) return null;
  const secs = typeof problem?.retry_after_secs === 'number' ? problem.retry_after_secs : 0;
  return secs > 0 ? `${words} ${t('software.refusal.retry', { secs })}` : words;
}
