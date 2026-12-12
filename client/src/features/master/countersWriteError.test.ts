import { describe, expect, it } from 'vitest';
import i18n from '../../i18n';
import { ApiError } from '../../api/types';
import { countersWriteError, isAppliedNeedsCheck, isOutcomeUnknown, isRequestEnded } from './countersWriteError';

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
    expect(isOutcomeUnknown(conflict('robot_counters_restore_target_unsupported'))).toBe(false);
    expect(isOutcomeUnknown(conflict('robot_counters_request_outdated'))).toBe(false);
    expect(isOutcomeUnknown(conflict('robot_counters_wrong_controller'))).toBe(false);
    expect(isOutcomeUnknown(new ApiError(422, 'unknown part: wheel'))).toBe(false);
    expect(isOutcomeUnknown(new ApiError(403, 'forbidden'))).toBe(false);
  });
});

describe('isAppliedNeedsCheck', () => {
  const stale = new ApiError(409, 'copy stale', { reason_code: 'robot_counters_copy_stale' });

  it('marks a restore the robot took over a stale copy as done, for a person to check', () => {
    expect(isAppliedNeedsCheck(stale)).toBe(true);
    // Not held to its request: sending it again gives the same answer.
    expect(isOutcomeUnknown(stale)).toBe(false);
    expect(countersWriteError(t, stale)).toContain('누적 기록을 확인하세요');
  });

  it('marks a write whose row the record refused as done, for a person to check, with the reason', () => {
    const refused = new ApiError(409, 'row refused', {
      reason_code: 'robot_counters_row_refused',
      reason_params: { reason: 'prev_hash' },
      retry_after_secs: 0,
    });
    expect(isAppliedNeedsCheck(refused)).toBe(true);
    expect(isOutcomeUnknown(refused)).toBe(false);
    expect(isRequestEnded(refused)).toBe(false);
    expect(countersWriteError(t, refused)).toBe(
      '로봇은 기록했지만, 그 기록이 서버의 누적 기록에 이어지지 않았습니다. 다시 보내도 같습니다. 누적 기록을 확인하세요. ' +
        '사유: 앞 기록과 이어지지 않습니다.',
    );
  });

  it('reads a reason this console does not know as the server named it', () => {
    const refused = new ApiError(409, 'row refused', {
      reason_code: 'robot_counters_row_refused',
      reason_params: { reason: 'something_new' },
    });
    expect(countersWriteError(t, refused)).toContain('사유: something_new.');
  });

  it('is nothing else', () => {
    expect(isAppliedNeedsCheck(new ApiError(409, 'x', { reason_code: 'robot_counters_failed' }))).toBe(false);
    expect(isAppliedNeedsCheck(new ApiError(409, 'x', { reason_code: 'robot_counters_wrong_controller' }))).toBe(false);
    expect(isAppliedNeedsCheck(new ApiError(422, 'robot_counters_copy_stale'))).toBe(false);
    expect(isAppliedNeedsCheck(new TypeError('Failed to fetch'))).toBe(false);
  });
});

describe('isRequestEnded', () => {
  const conflict = (code: string) => new ApiError(409, code, { reason_code: code, retry_after_secs: 0 });

  it('ends a request made the old way, and one the answering controller refused as not its own', () => {
    expect(isRequestEnded(conflict('robot_counters_request_outdated'))).toBe(true);
    expect(isRequestEnded(conflict('robot_counters_wrong_controller'))).toBe(true);
    expect(countersWriteError(t, conflict('robot_counters_wrong_controller'))).toBe(
      '응답한 제어기는 이 복구의 대상이 아니어서 적용하지 않았습니다. 이 요청이 다른 제어기에 먼저 닿았는지는 아직 모릅니다. ' +
        '다시 보내지 않으며, 복구는 새 요청으로 합니다.',
    );
  });

  it('leaves every other answer to the request it was', () => {
    expect(isRequestEnded(conflict('robot_counters_not_connected'))).toBe(false);
    expect(isRequestEnded(conflict('robot_counters_restore_target_unsupported'))).toBe(false);
    expect(isRequestEnded(conflict('robot_counters_copy_stale'))).toBe(false);
    expect(isRequestEnded(new ApiError(422, 'robot_counters_request_outdated'))).toBe(false);
    expect(isRequestEnded(new TypeError('Failed to fetch'))).toBe(false);
  });
});

/** Every code the server sends for the counters is worded in every console language. */
describe('counters words', () => {
  const reasons = [
    'hash', 'body_unreadable', 'seq_differs', 'robot_differs', 'prev_hash', 'chain_restarted',
    'decreased', 'value_invalid', 'part_changed', 'forked', 'copy_stale', 'restores_overlapped',
  ];
  const refusals = [
    'not_connected', 'unsupported', 'failed', 'no_fleet', 'answer_mismatch', 'no_copy', 'no_first_row', 'copy_stale',
    'row_refused', 'request_outdated', 'wrong_controller', 'restore_target_unsupported',
  ];
  const restore = [
    'write.restoreBlocked.not_connected', 'write.restoreBlocked.needs_update', 'write.previousRestoreUnknown',
    'write.refusalReason', 'chain.overlapMissing', 'chain.missingAtLeast', 'chain.missingUnknown',
    'chain.unknownRestores', 'chain.overlapFrom',
  ];
  for (const lng of ['ko', 'en', 'zh']) {
    it(`${lng} words every mismatch reason and write refusal`, () => {
      const missing = [
        ...reasons.map((r) => `robots.instances.counters.chain.reason.${r}`),
        ...refusals.map((r) => `robots.instances.counters.write.refusal.robot_counters_${r}`),
        ...restore.map((k) => `robots.instances.counters.${k}`),
      ].filter((key) => !i18n.exists(key, { lng, ns: 'solution' }));
      expect(missing).toEqual([]);
    });
  }
});
