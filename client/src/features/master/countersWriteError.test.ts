import { describe, expect, it } from 'vitest';
import writeSource from '../../../../servers/solution/src/entities/robot_instances.rs?raw';
import i18n from '../../i18n';
import { ApiError } from '../../api/types';
import { withoutComments } from '../../locales/rustSource';
import { countersWriteError, isAppliedNeedsCheck, isOutcomeUnknown, isRequestEnded } from './countersWriteError';

const t = i18n.getFixedT('ko', 'solution');

describe('countersWriteError', () => {
  it('tells a robot too old for a write aimed at its controller to update its software first', () => {
    const error = new ApiError(409, 'unsupported', { reason_code: 'robot_counters_unsupported', retry_after_secs: 0 });
    const update = { ko: '업데이트', en: 'Update', zh: '更新' } as const;
    for (const [lng, word] of Object.entries(update)) {
      expect(countersWriteError(i18n.getFixedT(lng, 'solution'), error)).toContain(word);
    }
  });

  it('words a refusal and adds the wait before a retry', () => {
    const error = new ApiError(409, 'not connected', {
      reason_code: 'robot_counters_not_connected',
      retry_after_secs: 5,
    });
    expect(countersWriteError(t, error)).toBe('로봇과 연결되어 있지 않습니다. 5초 뒤 다시 시도하세요.');
  });

  it('leaves out the wait when the server gives none', () => {
    const error = new ApiError(409, 'unsupported', { reason_code: 'robot_counters_unsupported', retry_after_secs: 0 });
    expect(countersWriteError(t, error)).not.toMatch(/초 뒤/);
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
    // Refused before the request is recorded or sent: the connected controller waits for no restore.
    expect(isOutcomeUnknown(conflict('robot_counters_not_restorable'))).toBe(false);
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

  it('words a row kept apart until the restore it follows is confirmed', () => {
    const held = new ApiError(409, 'row refused', {
      reason_code: 'robot_counters_row_refused',
      reason_params: { reason: 'held' },
      retry_after_secs: 0,
    });
    expect(isAppliedNeedsCheck(held)).toBe(true);
    expect(countersWriteError(t, held)).toContain('사유: 앞선 복구가 확인될 때까지');
    expect(countersWriteError(t, held)).not.toContain('held');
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
  });

  // A part replacement and a baseline name their controller too, so the words fit any of the three writes.
  it('words a write refused by the wrong controller for any write, not a restore alone', () => {
    const restore = { ko: '복구', en: 'restore', zh: '恢复' } as const;
    for (const [lng, word] of Object.entries(restore)) {
      const said = countersWriteError(i18n.getFixedT(lng, 'solution'), conflict('robot_counters_wrong_controller'));
      expect(said).not.toContain(word);
    }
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
    'decreased', 'value_invalid', 'part_changed', 'forked', 'copy_stale', 'restores_overlapped', 'identity_missing',
    // Not a chain reason: a refused write's row the robot wrote, kept apart until its restore is confirmed.
    'held',
  ];
  // Read from the server's write routes, without their comments, so a code added there is worded
  // and classed here too, and one only in a comment is not asked for.
  const sent = [...new Set(withoutComments(writeSource).match(/"robot_counters_[a-z_]+"/g)?.map((c) => c.slice(1, -1)))];
  const refusals = [...new Set([...sent.map((c) => c.replace('robot_counters_', '')), 'no_first_row'])];

  it('finds the codes in the server source', () => {
    expect(sent).toContain('robot_counters_not_restorable');
    expect(sent.length).toBeGreaterThanOrEqual(12);
  });

  // Only these leave the result unknown: a new code is held to its request until it is classed here.
  it('holds only a write the robot may have taken, of every code the server sends', () => {
    const conflict = (code: string) => new ApiError(409, code, { reason_code: code });
    const held = sent.filter((code) => isOutcomeUnknown(conflict(code))).sort();
    expect(held).toEqual(['robot_counters_answer_mismatch', 'robot_counters_failed', 'robot_counters_not_connected']);
  });
  const restore = [
    'write.restoreBlocked.not_connected', 'write.restoreBlocked.needs_update', 'write.previousRestoreUnknown',
    'write.refusalReason', 'chain.unknownRestores', 'chain.overlappedRestores',
    'chain.unverifiedReason.controller_replaced',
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

  // The reason stands as its own paragraph under the chain line, so it reads as whole sentences.
  // The server sends it for rows missing below a restored row, which no controller is asked for, and
  // while a controller other than the chain's writer is connected, whose rows are filled once the
  // writer is back. Only what holds in both is said: the robot cannot be asked for them now, and the
  // stretch stays unchecked while that lasts. Neither a replacement for good nor a remedy. The first
  // case holds with the robot offline too, so no controller connected now is assumed.
  it('words why a chain cannot be completed as whole sentences true of both cases the server sends it for', () => {
    const key = 'robots.instances.counters.chain.unverifiedReason.controller_replaced';
    const words = {
      ko: { stop: '.', now: '지금은 로봇에 물을 수 없습니다', connected: /연결/ },
      en: { stop: '.', now: 'cannot be asked of the robot now', connected: /connect/i },
      zh: { stop: '。', now: '目前无法向机器人索取', connected: /连接/ },
    } as const;
    for (const [lng, { stop, now, connected }] of Object.entries(words)) {
      const text = i18n.getFixedT(lng, 'solution')(key);
      expect(text.endsWith(stop), `${lng}: ${text}`).toBe(true);
      expect(text, lng).not.toContain(' · ');
      expect(text, lng).toContain(now);
      expect(text, lng).not.toMatch(connected);
    }
    expect(i18n.getFixedT('en', 'solution')(key)).not.toMatch(/connected again/);
    expect(i18n.getFixedT('ko', 'solution')(key)).not.toMatch(/다시 연결/);
    expect(i18n.getFixedT('zh', 'solution')(key)).not.toMatch(/重新连接/);
    const en = i18n.getFixedT('en', 'solution')(key);
    expect(en[0]).toBe(en[0].toUpperCase());
    expect(en).not.toMatch(/was replaced/);
    expect(i18n.getFixedT('ko', 'solution')(key)).not.toMatch(/교체되어/);
    expect(i18n.getFixedT('zh', 'solution')(key)).not.toMatch(/已更换/);
  });
});
