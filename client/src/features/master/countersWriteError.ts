import type { useTranslation } from 'react-i18next';

type SolutionT = ReturnType<typeof useTranslation<'solution'>>['t'];

/**
 * What a refused counters write says to the person: a robot that cannot be asked, does not carry
 * the write, failed at it or answered for another write, in their words and with the wait before a
 * retry when the server gives one. A refusal of the input itself reads as the server wrote it.
 */
export function countersWriteError(t: SolutionT, error: unknown): string {
  const problem = (error as { problem?: Record<string, unknown> } | null)?.problem;
  const code = typeof problem?.reason_code === 'string' ? problem.reason_code : '';
  const words = code ? t(`robots.instances.counters.write.refusal.${code}`, { defaultValue: '' }) : '';
  if (!words) return error instanceof Error ? error.message : String(error);
  const secs = typeof problem?.retry_after_secs === 'number' ? problem.retry_after_secs : 0;
  return secs > 0 ? `${words} ${t('robots.instances.counters.write.retryIn', { secs })}` : words;
}
