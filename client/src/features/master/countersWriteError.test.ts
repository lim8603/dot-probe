import { describe, expect, it } from 'vitest';
import i18n from '../../i18n';
import { ApiError } from '../../api/types';
import { countersWriteError, isOutcomeUnknown } from './countersWriteError';

const t = i18n.getFixedT('ko', 'solution');

describe('countersWriteError', () => {
  it('words a refusal and adds the wait before a retry', () => {
    const error = new ApiError(409, 'not connected', {
      reason_code: 'robot_counters_not_connected',
      retry_after_secs: 5,
    });
    expect(countersWriteError(t, error)).toBe('로봇과 연결되어 있지 않습니다. 5초 뒤 다시 시도하세요.');
  });

  it('leaves out the wait when the server gives none', () => {
    const error = new ApiError(409, 'unsupported', { reason_code: 'robot_counters_unsupported', retry_after_secs: 0 });
    expect(countersWriteError(t, error)).toBe('이 로봇의 소프트웨어는 이 기록을 지원하지 않습니다.');
  });

  it("reads a refusal of the input, or an unknown code, as the server wrote it", () => {
    expect(countersWriteError(t, new ApiError(422, 'unknown part: wheel'))).toBe('unknown part: wheel');
    expect(countersWriteError(t, new ApiError(409, 'new thing', { reason_code: 'robot_counters_new' }))).toBe('new thing');
  });
});

describe('isOutcomeUnknown', () => {
  const conflict = (code: string) => new ApiError(409, code, { reason_code: code });

  it('holds a write the robot may have carried out to its request', () => {
    expect(isOutcomeUnknown(new TypeError('Failed to fetch'))).toBe(true);
    expect(isOutcomeUnknown(new ApiError(502, 'bad gateway'))).toBe(true);
    expect(isOutcomeUnknown(conflict('robot_counters_not_connected'))).toBe(true);
    expect(isOutcomeUnknown(conflict('robot_counters_failed'))).toBe(true);
    expect(isOutcomeUnknown(conflict('robot_counters_answer_mismatch'))).toBe(true);
    expect(isOutcomeUnknown(conflict('robot_counters_new'))).toBe(true);
  });

  it('lets a write that surely did not happen be changed', () => {
    expect(isOutcomeUnknown(conflict('robot_counters_unsupported'))).toBe(false);
    expect(isOutcomeUnknown(conflict('robot_counters_no_fleet'))).toBe(false);
    expect(isOutcomeUnknown(conflict('robot_counters_no_copy'))).toBe(false);
    expect(isOutcomeUnknown(conflict('robot_counters_no_first_row'))).toBe(false);
    expect(isOutcomeUnknown(new ApiError(422, 'unknown part: wheel'))).toBe(false);
    expect(isOutcomeUnknown(new ApiError(403, 'forbidden'))).toBe(false);
  });
});
