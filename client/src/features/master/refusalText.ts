import type { useTranslation } from 'react-i18next';

type SolutionT = ReturnType<typeof useTranslation<'solution'>>['t'];

/**
 * What an error says to the operator. A refusal by the managed software that came with a code
 * is worded in the operator's language, with the retry hint when there is one; anything else
 * reads as the server wrote it.
 */
export function errorText(t: SolutionT, error: Error): string {
  const problem = (error as { problem?: Record<string, unknown> }).problem;
  const code = typeof problem?.reason_code === 'string' ? problem.reason_code : '';
  if (!code) return error.message;
  const params = (problem?.reason_params ?? {}) as Record<string, string>;
  const reason = t(`software.refusal.${code}`, { ...params, defaultValue: '' });
  if (!reason) return error.message;
  const secs = typeof problem?.retry_after_secs === 'number' ? problem.retry_after_secs : 0;
  return secs > 0 ? `${reason} ${t('software.refusal.retry', { secs })}` : reason;
}
