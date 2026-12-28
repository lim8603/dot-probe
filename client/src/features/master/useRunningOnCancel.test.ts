import { describe, expect, it } from 'vitest';
import { runningAnswers } from './useRunningOnCancel';

const solution = (state: string, on_cancel?: string) => ({
  state,
  policy_json: on_cancel ? { payload_hold: { on_cancel } } : {},
});

describe('runningAnswers', () => {
  it('says each answer of the running solutions once, a policy that says none by its default', () => {
    expect(runningAnswers([solution('RunningLive', 'refuse_wait'), solution('RunningSimulation', 'refuse_wait')])).toEqual(['refuse_wait']);
    expect(runningAnswers([solution('RunningLive', 'accept_hold'), solution('RunningLive')])).toEqual(['refuse_continue', 'accept_hold']);
  });

  it('leaves out a solution that does not run', () => {
    expect(runningAnswers([solution('Stopped', 'refuse_wait'), solution('Created')])).toEqual([]);
  });
});
