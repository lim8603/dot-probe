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
  const parts: string[] = [words];
  // A write the robot took whose row the record refused says why, in the record's own words.
  const params = problem?.reason_params as Record<string, unknown> | undefined;
  const reason = typeof params?.reason === 'string' ? params.reason : '';
  if (reason) {
    const why = t(`robots.instances.counters.chain.reason.${reason}`, { defaultValue: reason });
    parts.push(t('robots.instances.counters.write.refusalReason', { reason: why }));
  }
  const secs = typeof problem?.retry_after_secs === 'number' ? problem.retry_after_secs : 0;
  if (secs > 0) parts.push(t('robots.instances.counters.write.retryIn', { secs }));
  return parts.join(' ');
}

/**
 * Refusals that say for certain the robot was never asked, or refused the input: the write did not
 * happen, so the person may change it and send it as another write. A robot not heard
 * (`robot_counters_not_connected`) is left out on purpose: the server asks it the same request again
 * once it is heard, so that write stays held to its request.
 */
const NOT_APPLIED_CONFLICTS = new Set([
  'robot_counters_unsupported',
  'robot_counters_no_fleet',
  'robot_counters_no_copy',
  'robot_counters_no_first_row',
  'robot_counters_restore_target_unsupported',
  'robot_counters_not_restorable',
]);

/**
 * Refusals of a write the robot did carry out, whose outcome is known but is not what was asked: a
 * restore over a copy that late rows from the old controller made stale, or a write whose row the
 * record would not take. A person checks the counters; sending it again gives the same answer.
 */
const APPLIED_NEEDS_CHECK = new Set(['robot_counters_copy_stale', 'robot_counters_row_refused']);

/**
 * Whether a refused counters write was in fact carried out by the robot, and what is left is for a
 * person to check. It is neither held to its request nor offered for a retry.
 */
export function isAppliedNeedsCheck(error: unknown): boolean {
  if (!(error instanceof ApiError) || error.status !== 409) return false;
  const code = error.problem?.reason_code;
  return typeof code === 'string' && APPLIED_NEEDS_CHECK.has(code);
}

/** Refusals after which the request is never sent again under its id. */
const REQUEST_ENDED = new Set(['robot_counters_request_outdated', 'robot_counters_wrong_controller']);

/**
 * Whether the request is over for this console: one made under the old restore contract, or one the
 * controller that answered refused as not its own. That refusal proves only that this controller did
 * not apply it; the same request may have reached another controller first, so its result stays
 * unknown, and telling it is the counters view's part. Nothing is held to the request here: a restore
 * goes as a new request, aimed at the controller connected then.
 */
export function isRequestEnded(error: unknown): boolean {
  if (!(error instanceof ApiError) || error.status !== 409) return false;
  const code = error.problem?.reason_code;
  return typeof code === 'string' && REQUEST_ENDED.has(code);
}

/**
 * Whether a failed counters write may still have been carried out by the robot: its answer was
 * lost (a network error, a server error), the link dropped around it, the robot reported a failure
 * part way, or it answered for another request. Only the same request may then be sent again, so a
 * write the robot did take is recorded once. Anything not known to be refused counts as unknown.
 */
export function isOutcomeUnknown(error: unknown): boolean {
  if (isAppliedNeedsCheck(error) || isRequestEnded(error)) return false;
  if (!(error instanceof ApiError)) return true;
  if (error.status >= 500) return true;
  if (error.status !== 409) return false;
  const code = error.problem?.reason_code;
  return !(typeof code === 'string' && NOT_APPLIED_CONFLICTS.has(code));
}
