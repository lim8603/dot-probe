import { describe, expect, it } from 'vitest';

import i18n from '../i18n';
import { problemText } from './problemText';

const tOf = (lng: string) => i18n.getFixedT(lng, 'solution');

describe('problemText', () => {
  const busy = {
    error: 'stop refused — fleet: 2 mission(s) under way',
    reason_code: 'fleet_busy',
    reason_params: { missions: '2', charging: '0' },
    retry_after_secs: 10,
  };

  it('words a code in the operator’s language, with the retry hint', () => {
    const ko = problemText(tOf('ko'), busy);
    expect(ko).toContain('2');
    expect(ko).toContain('10');
    expect(ko).not.toContain('under way');
    expect(problemText(tOf('en'), busy)).toContain('2 mission(s) under way');
  });

  it('words the server’s own codes, nested ones too', () => {
    for (const lng of ['ko', 'en', 'zh']) {
      expect(problemText(tOf(lng), { reason_code: 'changed_while_promoting' })).toBeTruthy();
      expect(problemText(tOf(lng), { reason_code: 'solution.simulators_missing' })).toBeTruthy();
      expect(
        problemText(tOf(lng), { reason_code: 'simulation_not_draft', reason_params: { solution: 'line-1' } }),
      ).toContain('line-1');
    }
  });

  it('has no words for a problem without a code, or with one it does not know', () => {
    expect(problemText(tOf('ko'), undefined)).toBeNull();
    expect(problemText(tOf('ko'), { error: 'duplicate serial' })).toBeNull();
    expect(problemText(tOf('ko'), { reason_code: 'vendor_only', reason_params: {} })).toBeNull();
    // A group of messages is no message.
    expect(problemText(tOf('ko'), { reason_code: 'gate' })).toBeNull();
  });
});
