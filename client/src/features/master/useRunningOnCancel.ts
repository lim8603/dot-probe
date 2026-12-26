import { useEffect, useState } from 'react';
import { fetchAllPages } from '../../api/pages';
import type { components } from '../../api/generated';
import { policyValuesOf } from '../solution/policyForm';
import { isRunning } from '../solution/solutionMeta';

type Solution = components['schemas']['Solution'];
export type LadenCancel = components['schemas']['LadenCancel'];

export const LADEN_CANCELS: readonly LadenCancel[] = ['refuse_continue', 'refuse_wait', 'accept_hold'];

/** What the policies of `solutions` that run answer a cancel of a loaded order with, each answer once. */
export function runningAnswers(solutions: readonly Pick<Solution, 'state' | 'policy_json'>[]): LadenCancel[] {
  const said = solutions
    .filter((s) => isRunning(String(s.state ?? '')))
    .map((s) => policyValuesOf(s.policy_json)['payload_hold.on_cancel']);
  return LADEN_CANCELS.filter((answer) => said.includes(answer));
}

/**
 * The answers a payload type that sets none of its own gets now: one where the running solutions
 * agree, more where they do not, none while no solution runs or they could not be read.
 */
export function useRunningOnCancel(): LadenCancel[] {
  const [answers, setAnswers] = useState<LadenCancel[]>([]);
  useEffect(() => {
    const left = new AbortController();
    fetchAllPages<Solution>('/solutions', undefined, left.signal)
      .then((rows) => !left.signal.aborted && setAnswers(runningAnswers(rows)))
      // The field says it follows the policy either way; only what that is now goes unsaid.
      .catch(() => undefined);
    return () => left.abort();
  }, []);
  return answers;
}
