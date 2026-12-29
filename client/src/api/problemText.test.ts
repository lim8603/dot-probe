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

  it('tells a payload a job template holds from one that is gone, and names no constraint', () => {
    for (const lng of ['ko', 'en', 'zh']) {
      const said = (constraint: string, deleting: boolean) =>
        problemText(tOf(lng), { reason_code: 'record.reference_invalid', reason_params: { constraint } }, deleting);
      const [held, gone] = [true, false].map((deleting) => said('job_templates_payload_id_fkey', deleting));
      expect(held, lng).not.toBe(gone);
      for (const text of [held, gone]) {
        expect(text, lng).toBeTruthy();
        expect(text, lng).not.toMatch(/fkey|_|\{\{/);
      }
      expect(said('other_fkey', true), lng).toContain('other_fkey');
    }
  });

  it('sends a person to the host of a fleet that is only reported to run, as no stop reaches it', () => {
    const params = { host: 'fleet-1a', other: 'fleet-1b' };
    for (const lng of ['ko', 'en', 'zh']) {
      const said = (by_report: string) =>
        problemText(tOf(lng), { reason_code: 'fleet_pair.other_running', reason_params: { ...params, by_report } });
      expect(said('true'), lng).toContain('fleet-1b');
      expect(said('true'), lng).toContain('1');
      expect(said('true'), lng).not.toBe(said('false'));
    }
  });

  it('words who holds the last records of a pair, naming both hosts', () => {
    const reason_params = { host: 'fleet-1b', other: 'fleet-1a' };
    for (const lng of ['ko', 'en', 'zh']) {
      for (const reason_code of ['fleet_pair.takes_over', 'fleet_pair.other_held_last']) {
        const saidOf = (last_records: string) =>
          problemText(tOf(lng), { reason_code, reason_params: { ...reason_params, last_records } });
        for (const said of [problemText(tOf(lng), { reason_code, reason_params }), saidOf('other'), saidOf('unknown')]) {
          expect(said, `${lng} ${reason_code}`).toContain('fleet-1a');
          expect(said, `${lng} ${reason_code}`).toContain('fleet-1b');
        }
        // Not known to be there is not said to be there.
        expect(saidOf('unknown'), `${lng} ${reason_code}`).not.toBe(saidOf('other'));
      }
    }
  });
});
