import type { useTranslation } from 'react-i18next';
import { ApiError } from '../../api/types';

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

/**
 * Refusals that say for certain the robot was never asked, or refused the input: the write did not
 * happen, so the person may change it and send it as another write.
 */
const NOT_APPLIED_CONFLICTS = new Set([
  'robot_counters_unsupported',
  'robot_counters_no_fleet',
  'robot_counters_no_copy',
  'robot_counters_no_first_row',
]);

/**
 * Whether a failed counters write may still have been carried out by the robot: its answer was
 * lost (a network error, a server error), the link dropped around it, the robot reported a failure
 * part way, or it answered for another request. Only the same request may then be sent again, so a
 * write the robot did take is recorded once. Anything not known to be refused counts as unknown.
 */
export function isOutcomeUnknown(error: unknown): boolean {
  if (!(error instanceof ApiError)) return true;
  if (error.status >= 500) return true;
  if (error.status !== 409) return false;
  const code = error.problem?.reason_code;
  return !(typeof code === 'string' && NOT_APPLIED_CONFLICTS.has(code));
}
