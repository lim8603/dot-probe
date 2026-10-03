import { describe, expect, it } from 'vitest';

import i18n from '../../i18n';
import { ApiError } from '../../api/types';
import { errorText } from './refusalText';

type SolutionT = Parameters<typeof errorText>[0];
const tOf = (lng: string) => i18n.getFixedT(lng, 'solution') as unknown as SolutionT;

describe('errorText', () => {
  const refusal = new ApiError(409, 'stop refused — fleet: 2 mission(s) under way', {
    error: 'stop refused — fleet: 2 mission(s) under way',
    reason_code: 'fleet_busy',
    reason_params: { missions: '2', charging: '0' },
    retry_after_secs: 10,
  });

  it('words a coded refusal in the operator’s language, with the retry hint', () => {
    const ko = errorText(tOf('ko'), refusal);
    expect(ko).toContain('2');
    expect(ko).toContain('10');
    expect(ko).not.toContain('under way');
    expect(errorText(tOf('en'), refusal)).toContain('2 mission(s) under way');
  });

  it('reads any other error as the server wrote it', () => {
    expect(errorText(tOf('ko'), new ApiError(409, 'duplicate serial'))).toBe('duplicate serial');
    const unknown = new ApiError(409, 'vendor text', { reason_code: 'vendor_only', reason_params: {} });
    expect(errorText(tOf('ko'), unknown)).toBe('vendor text');
  });

  it('words every promotion and start refusal in every language', () => {
    for (const code of [
      'live_needs_world_pack',
      'rollback_pack_missing',
      'rollback_pack_mismatch',
      'changed_while_promoting',
    ]) {
      const error = new ApiError(409, 'server text', { reason_code: code, reason_params: {} });
      for (const lng of ['ko', 'en', 'zh']) {
        expect(errorText(tOf(lng), error), `${code} in ${lng}`).not.toBe('server text');
      }
    }
  });
});
