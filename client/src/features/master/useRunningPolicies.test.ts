import { describe, expect, it } from 'vitest';
import { answersOf, LADEN_CANCELS, ON_MISMATCHES, runningPolicies } from './useRunningPolicies';

const solution = (state: string, on_cancel?: string) => ({
  state,
  policy_json: on_cancel ? { payload_hold: { on_cancel } } : {},
});

const runningAnswers = (solutions: Parameters<typeof runningPolicies>[0]) =>
  answersOf(runningPolicies(solutions), 'payload_hold.on_cancel', LADEN_CANCELS);

describe('what the running policies answer', () => {
  it('says each answer of the running solutions once, a policy that says none by its default', () => {
    expect(runningAnswers([solution('RunningLive', 'refuse_wait'), solution('RunningSimulation', 'refuse_wait')])).toEqual(['refuse_wait']);
    expect(runningAnswers([solution('RunningLive', 'accept_hold'), solution('RunningLive')])).toEqual(['refuse_continue', 'accept_hold']);
  });

  it('tells one option from another', () => {
    const running = [{ state: 'RunningLive', policy_json: { payload_hold: { on_mismatch: 'put_away' } } }];
    expect(answersOf(runningPolicies(running), 'payload_hold.on_mismatch', ON_MISMATCHES)).toEqual(['put_away']);
    expect(runningAnswers(running)).toEqual(['refuse_continue']);
  });

  it('leaves out a solution that does not run', () => {
    expect(runningAnswers([solution('Stopped', 'refuse_wait'), solution('Created')])).toEqual([]);
  });
});
