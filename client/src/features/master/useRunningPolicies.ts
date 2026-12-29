import { useEffect, useState } from 'react';
import { fetchAllPages } from '../../api/pages';
import type { components } from '../../api/generated';
import { policyValuesOf, type PolicyKey, type PolicyValues } from '../solution/policyForm';
import { isRunning } from '../solution/solutionMeta';

type Solution = components['schemas']['Solution'];
export type LadenCancel = components['schemas']['LadenCancel'];
export type OnMismatch = components['schemas']['OnMismatch'];

export const LADEN_CANCELS: readonly LadenCancel[] = ['refuse_continue', 'refuse_wait', 'accept_hold'];
export const ON_MISMATCHES: readonly OnMismatch[] = ['wait', 'put_away', 'carry_on'];

/** The policies of those of `solutions` that run, every option filled in. */
export function runningPolicies(solutions: readonly Pick<Solution, 'state' | 'policy_json'>[]): PolicyValues[] {
  return solutions.filter((s) => isRunning(String(s.state ?? ''))).map((s) => policyValuesOf(s.policy_json));
}

/** Which of `answers` the policies give for option `key`, each once. */
export function answersOf<A extends string>(
  policies: readonly PolicyValues[],
  key: PolicyKey,
  answers: readonly A[],
): A[] {
  return answers.filter((answer) => policies.some((policy) => policy[key] === answer));
}

/**
 * The policies a payload type that sets no answer of its own follows now; none while no solution
 * runs or they could not be read.
 */
export function useRunningPolicies(): PolicyValues[] {
  const [policies, setPolicies] = useState<PolicyValues[]>([]);
  useEffect(() => {
    const left = new AbortController();
    fetchAllPages<Solution>('/solutions', undefined, left.signal)
      .then((rows) => !left.signal.aborted && setPolicies(runningPolicies(rows)))
      // The field says it follows the policy either way; only what that is now goes unsaid.
      .catch(() => undefined);
    return () => left.abort();
  }, []);
  return policies;
}
