import { describe, expect, it } from 'vitest';

import i18n from '../../i18n';
import { formatDateTime } from '../../lib/dateFormat';
import ko from '../../locales/ko/fleet.json';
import { alarmSentence, alarmSubject, eventDetail, eventHeadline, rejectionSentence, standingAlarmSentence } from './alarmText';

type FleetT = Parameters<typeof alarmSentence>[0];
const tOf = (lng: string) => i18n.getFixedT(lng, 'fleet') as unknown as FleetT;

describe('alarmSentence', () => {
  const offGraph = { distance: '3.2', tolerance: '1.5', nearest: 'N-C3' };

  it('words the counters rows piling up with every count the fleet sends', () => {
    const counts = { robots: '7', most: '4321', at_cap: '3' };
    for (const lng of ['ko', 'en', 'zh']) {
      const text = alarmSentence(tOf(lng), 'fleet_counters_untaken', counts, 'server text');
      expect(text).not.toBe('server text');
      for (const n of Object.values(counts)) expect(text).toContain(n);
    }
  });

  it('says the counters rows cannot be counted now only when the fleet marks them stale', () => {
    const counts = { robots: '7', most: '4321', at_cap: '3' };
    const said = { ko: '셀 수 없어', en: 'cannot count the rows', zh: '无法统计' } as const;
    for (const [lng, words] of Object.entries(said)) {
      const t = tOf(lng);
      const stale = alarmSentence(t, 'fleet_counters_untaken', { ...counts, stale: 'true' }, 'server text');
      expect(stale, lng).toContain(words);
      for (const n of Object.values(counts)) expect(stale, lng).toContain(n);
      for (const fresh of ['false', undefined]) {
        const params = fresh === undefined ? counts : { ...counts, stale: fresh };
        const text = alarmSentence(t, 'fleet_counters_untaken', params, 'server text');
        expect(text, lng).not.toBe('server text');
        expect(text, lng).not.toContain(words);
      }
    }
  });

  it('says what becomes of a payload that is not the order’s where the site has it put away', () => {
    // The words of `NotPutAway` in the fleet, and that it is on its way.
    const variants = [
      'put_away', 'no_port', 'unknown_port', 'port_unusable', 'cannot_put_down', 'no_way', 'not_one_drop', 'not_aboard',
      'held_otherwise', 'stopped_on_the_way',
    ];
    const values = { order: 'W-1', robot: 'AMR-1', expected: 'C-1', read: 'C-2' };
    for (const lng of ['ko', 'en', 'zh']) {
      const said = variants.map((variant) => {
        const params = { ...values, variant, put_away_at: variant === 'no_port' ? '' : 'P-9' };
        return alarmSentence(tOf(lng), 'order_payload_id_mismatch', params, 'server text');
      });
      const plain = alarmSentence(tOf(lng), 'order_payload_id_mismatch', values, 'server text');
      expect(new Set([...said, plain, 'server text']).size, lng).toBe(variants.length + 2);
      const unread = { ...values, read: '' };
      const carried = alarmSentence(tOf(lng), 'order_payload_id_unread', { ...unread, variant: 'carried_on' }, 'server text');
      expect(new Set([carried, alarmSentence(tOf(lng), 'order_payload_id_unread', unread, 'x'), 'server text']).size).toBe(3);
    }
  });

  it('asks nothing of a person for a payload that is not the order’s once it is settled where it goes', () => {
    const asks = { ko: /정해 주세요|정리해 주세요|정하거나/, en: /send it|settle it/, zh: /请/ } as const;
    const values = { order: 'W-1', robot: 'AMR-1', expected: 'C-1', read: 'C-2' };
    for (const lng of ['ko', 'en', 'zh'] as const) {
      const said = (more: Record<string, string>) =>
        alarmSentence(tOf(lng), 'order_payload_id_mismatch', { ...values, ...more }, 'server text')!;
      const [carried, sent] = [said({ variant: 'carried_on' }), said({ variant: 'sent_on', goes_to: 'P-9' })];
      expect(said({}), lng).toMatch(asks[lng]);
      expect(sent, lng).toContain('P-9');
      expect(carried, lng).not.toBe(sent);
      for (const text of [carried, sent]) {
        expect(text, lng).toMatch(/W-1.*C-1.*C-2/);
        expect(text, lng).not.toMatch(asks[lng]);
        expect(text, lng).not.toMatch(/server text|\{\{/);
      }
    }
  });

  it('has a payload of an order of several settled first, and sent elsewhere only where that can be pressed', () => {
    for (const lng of ['ko', 'en', 'zh'] as const) {
      const t = tOf(lng);
      const params = { order: 'W-1', expected: 'C-1', read: 'C-2', variant: 'not_one_drop', put_away_at: 'P-9' };
      const said = alarmSentence(t, 'order_payload_id_mismatch', params, 'server text')!;
      const [settle, send] = [{ ko: '정리해 주세요', en: 'settle it', zh: '中处理' }[lng], t('held.redirect.action')];
      expect(said.indexOf(settle), lng).toBeGreaterThan(-1);
      expect(said.indexOf(send), lng).toBeGreaterThan(said.indexOf(settle));
      expect(said, lng).toContain({ ko: '여럿', en: 'several payloads', zh: '多个载荷' }[lng]);
    }
  });

  it('says a robot is still at an earlier cancel, whoever sent it and whenever', () => {
    const restart = { ko: /다시 켜|재시작/, en: /restart/, zh: /重新启动/ } as const;
    for (const lng of ['ko', 'en', 'zh'] as const) {
      const said = (more: Record<string, string>) => alarmSentence(tOf(lng), 'VDA5050_CANCEL_UNANSWERED', more, 'server text');
      const ours = said({ variant: 'before_restart', task: 't-1' });
      expect(ours, lng).toBe(said({ variant: 'before_restart', cancel: 'theirs.7' }));
      expect(ours, lng).not.toMatch(restart[lng]);
      expect(new Set([ours, said({}), 'server text']).size, lng).toBe(3);
    }
  });

  it('words an alarm in the viewer’s language from its code and values', () => {
    expect(alarmSentence(tOf('ko'), 'off_graph', offGraph, 'server text')).toContain('경로망에서 3.2 m');
    expect(alarmSentence(tOf('en'), 'off_graph', offGraph, 'server text')).toContain('3.2 m off the route network');
  });

  it('words a robot whose position is not known apart from one off the network', () => {
    const said = { ko: '관제가 믿지 않습니다', en: 'is not believed', zh: '未被采信' } as const;
    for (const [lng, words] of Object.entries(said)) {
      const t = tOf(lng);
      const lost = alarmSentence(t, 'off_graph', { variant: 'not_localized', limit_s: '30' }, 'server text');
      expect(lost, lng).toContain(words);
      expect(lost, lng).toContain('30');
      expect(alarmSentence(t, 'off_graph', offGraph, 'server text'), lng).not.toContain(words);
    }
  });

  it('words a robot that stands on another map apart from one whose map is not switched on, naming both maps', () => {
    // Its place is kept from the others until it is taken out of the robot assignment.
    const freed = { ko: '로봇 배정에서 빼십시오', en: 'Robot assignment', zh: '机器人分配中移除' } as const;
    for (const [lng, words] of Object.entries(freed)) {
      const said = (params: Record<string, string>) =>
        alarmSentence(tOf(lng), 'VDA5050_MAP_NOT_ENABLED', { map: 'floor-1', ...params }, 'server text')!;
      const away = said({ variant: 'elsewhere', stands_on: 'floor-2' });
      expect(away, lng).toContain('floor-1');
      expect(away, lng).toContain('floor-2');
      expect(away, lng).toContain(words);
      const off = said({});
      expect(off, lng).not.toBe('server text');
      expect(off, lng).not.toBe(away);
    }
  });

  it('sends a person to the dock and the robot that halted in it, which nothing here lets go of', () => {
    const said = { ko: '로봇에서 푸십시오', en: 'reset it on the robot', zh: '在机器人上解除' } as const;
    for (const [lng, words] of Object.entries(said)) {
      expect(alarmSentence(tOf(lng), 'PIO_HALTED_IN_DOCK', null, 'server text'), lng).toContain(words);
    }
  });

  it('words a robot stranded on a link, naming the node nearest it, in every language', () => {
    for (const lng of ['ko', 'en', 'zh']) {
      const text = alarmSentence(tOf(lng), 'robot_stranded_on_link', { nearest: 'N-C3' }, 'server text');
      expect(text).toContain('N-C3');
      expect(text).not.toBe('server text');
    }
  });

  it('says which two hosts drive together, and to stop one', () => {
    const stop = { ko: '정지하십시오', en: 'stop one of them', zh: '停止其中一个' };
    for (const lng of ['ko', 'en', 'zh'] as const) {
      const said = alarmSentence(tOf(lng), 'fleet_pair_both_drive', { host: 'fleet-1b', other_host: 'fleet-1a' }, 'server words');
      for (const part of ['fleet-1a', 'fleet-1b', stop[lng]]) expect(said, lng).toContain(part);
    }
  });

  it('names the slot a payload is gone from or came to, where the robot works by slots, in every language', () => {
    for (const lng of ['ko', 'en', 'zh']) {
      const say = (params: Record<string, string>) =>
        alarmSentence(i18n.getFixedT(lng, 'fleet'), 'robot_payload_mismatch', params, 'server words')!;
      for (const variant of ['missing', 'unexpected']) {
        const ofSlot = say({ variant, slot: 'A1' });
        expect(ofSlot, `${lng} ${variant}`).toMatch(/A1/);
        expect(ofSlot, `${lng} ${variant}`).not.toMatch(/\{\{|server words/);
        // A robot of one slot reads as before.
        const whole = say({ variant });
        expect(whole, `${lng} ${variant}`).not.toMatch(/\{\{|server words/);
        expect(whole, `${lng} ${variant}`).not.toBe(ofSlot);
      }
    }
  });

  it('picks the worded variant a value names', () => {
    expect(
      alarmSentence(tOf('ko'), 'order_payload_held', { order: 'W-1', variant: 'restart_suspect' }, 'x'),
    ).toContain('직전 관제 실행들');
    expect(alarmSentence(tOf('ko'), 'order_payload_held', { order: 'W-1' }, 'x')).toContain('운반물을 실었을');
  });

  it('words a stop waiting on held missions with their count and where a person settles them', () => {
    const waits = { minutes: '12', missions: '2', charging: '1', moving: '0' };
    const where = { ko: '운영 현황의 주문 · 예외 대기', en: 'Operations, Orders · Held', zh: '运营状况的订单 · 异常等待' };
    for (const lng of ['ko', 'en', 'zh'] as const) {
      const held = alarmSentence(tOf(lng), 'fleet_stop_waiting', { ...waits, held: '3' }, 'server text')!;
      const plain = alarmSentence(tOf(lng), 'fleet_stop_waiting', { ...waits, held: '0' }, 'server text')!;
      expect(held).toContain(' 3');
      expect(held).toContain(where[lng]);
      // A stop that does not wait on held missions reads as it did before the count.
      expect(plain).toBe(alarmSentence(tOf(lng), 'fleet_stop_waiting', waits, 'server text'));
      expect(plain).not.toContain(where[lng]);
      expect(plain).not.toBe('server text');
    }
  });

  it('says what to do about a robot gone quiet only when a reserved world waits on robots', () => {
    const waits = { minutes: '12', missions: '2', charging: '1', held: '0' };
    const where = { ko: '솔루션의 로봇 배정에서', en: "the solution's Robot assignment tab", zh: '解决方案的机器人分配' };
    for (const lng of ['ko', 'en', 'zh'] as const) {
      const robots = alarmSentence(tOf(lng), 'fleet_world_swap_waiting', { ...waits, moving: '3' }, 'server text')!;
      const none = alarmSentence(tOf(lng), 'fleet_world_swap_waiting', { ...waits, moving: '0' }, 'server text')!;
      expect(robots, lng).toContain(' 3');
      expect(robots, lng).toContain(where[lng]);
      expect(none, lng).not.toContain(where[lng]);
      expect(none, lng).not.toBe('server text');
    }
  });

  it('shows a time value in local time rather than the database UTC text', () => {
    const local = formatDateTime(new Date('2026-11-16T10:19:22.689Z'));
    const text = alarmSentence(
      tOf('ko'),
      'fleet_unclean_stop',
      { host: 'H1', started_at: '2026-11-16 10:19:22.689634+00' },
      'x',
    );
    expect(text).toContain(local);
    expect(text).not.toContain('+00');
    // A value that is not a time stays as sent.
    expect(alarmSentence(tOf('ko'), 'fleet_unclean_stop', { host: 'H1', started_at: 'unknown' }, 'x')).toContain(
      'unknown',
    );
  });

  it('promises no wait for a failed charge while the robot stands on its own alarm', () => {
    const failed = { charger: 'CH-1', reason: 'handshake', wait_s: '30' };
    for (const lng of ['ko', 'en', 'zh']) {
      const held = alarmSentence(tOf(lng), 'robot_charge_failed', { ...failed, variant: 'held' }, 'x');
      expect(held).not.toContain('30');
      expect(held).not.toBe(alarmSentence(tOf(lng), 'robot_charge_failed', failed, 'x'));
    }
    expect(alarmSentence(tOf('ko'), 'robot_charge_failed', { ...failed, variant: 'held' }, 'x')).toContain(
      '알람이 풀리면',
    );
    expect(alarmSentence(tOf('ko'), 'robot_charge_stopped', { charger: 'CH-1', wait_s: '30', variant: 'held' }, 'x')).toContain(
      '알람이 풀리면',
    );
  });

  it('words a failed charge by its reason: a known value, a handshake cause, a known start, or the reason as sent', () => {
    const failed = (reason: string, lng = 'ko') =>
      alarmSentence(tOf(lng), 'robot_charge_failed', { charger: 'CH-1', reason, wait_s: '30' }, 'x')!;
    expect(failed('soc_not_rising')).toContain('충전량이 오르지 않음');
    expect(failed('soc_not_rising')).toContain('충전기 출력');
    expect(failed('soc_not_rising')).not.toContain('신호 교환 중 무엇이');
    expect(failed('charge_ended')).toContain('충전을 스스로 끝냄');
    expect(failed('handshake:pose_tolerance')).toContain('허용 오차');
    expect(failed('handshake:door_jam')).toContain('door_jam');
    expect(failed('no route reaches the charger: blocked at N-4')).toContain('경로가 없음');
    expect(failed('equipment.protocol: no body for PIO-2')).toContain('도크 설정');
    // A reason the console does not know reads as sent, with the general places to look.
    expect(failed('lift_timeout')).toContain('lift_timeout');
    expect(failed('lift_timeout')).toContain('신호 교환 중 무엇이');
    for (const lng of ['ko', 'en', 'zh']) {
      expect(failed('charge_ended', lng)).not.toContain('charge_ended');
      const worded = failed('path_failed', lng);
      expect(worded).not.toContain('path_failed');
      expect(worded).not.toContain('{{');
      // The held variant takes the reason without its own places to look.
      const held = alarmSentence(tOf(lng), 'robot_charge_failed', { charger: 'CH-1', reason: 'path_failed', variant: 'held' }, 'x')!;
      expect(held).not.toContain('path_failed');
      expect(held).not.toContain('{{');
    }
  });

  it('words a charge reading that rose faster than a charger delivers, with both readings and how fast', () => {
    const params = { charger: 'CH-1', from_pct: '42', to_pct: '71', within_s: '60' };
    for (const lng of ['ko', 'en', 'zh']) {
      const text = alarmSentence(tOf(lng), 'robot_charge_soc_jump', params, 'server words')!;
      expect(text).not.toBe('server words');
      expect(text).toContain('42%');
      expect(text).toContain('71%');
      expect(text).toContain('60');
    }
  });

  it('words a robot late on its way to charge by why it is late, and reads an unknown reason as late alone', () => {
    const params = { charger: 'CH-1', eta_s: '240', arrive_pct: '6', drain_pct_h: '41' };
    for (const lng of ['ko', 'en', 'zh']) {
      const t = tOf(lng);
      const short = alarmSentence(t, 'robot_charge_trip_late', { ...params, reason: 'short' }, 'server words')!;
      const stalled = alarmSentence(t, 'robot_charge_trip_late', { ...params, reason: 'stalled' }, 'server words')!;
      const unknown = alarmSentence(t, 'robot_charge_trip_late', { ...params, reason: 'new' }, 'server words')!;
      for (const text of [short, stalled, unknown]) {
        expect(text).not.toBe('server words');
        expect(text).toContain('CH-1');
        expect(text).toContain('6%');
        expect(text).toContain('240');
      }
      // Only the drain rate says why the charge falls short.
      expect(short).toContain('41%');
      expect(stalled).not.toContain('41%');
      expect(new Set([short, stalled, unknown]).size).toBe(3);
    }
  });

  it('says the standing drain a short charge trip was judged with beside the driving one', () => {
    const params = { charger: 'CH-1', eta_s: '240', arrive_pct: '6', drain_pct_h: '41', reason: 'short' };
    const standing = { ko: '서 있을 때 시간당 3200%', en: '3200% an hour standing', zh: '停止时每小时 3200%' };
    for (const lng of ['ko', 'en', 'zh'] as const) {
      const t = tOf(lng);
      const both = alarmSentence(t, 'robot_charge_trip_late', { ...params, stand_pct_h: '3200' }, 'server words')!;
      const one = alarmSentence(t, 'robot_charge_trip_late', params, 'server words')!;
      expect(both).toContain(standing[lng]);
      expect(both).toContain('41%');
      // An alarm without the standing rate reads one rate, and leaves no slot unfilled.
      expect(one).toContain('41%');
      expect(one).not.toContain(standing[lng]);
      expect(one).not.toMatch(/\{\{|undefined/);
    }
    // A late trip for another reason does not name the drain at all.
    const stalled = alarmSentence(tOf('ko'), 'robot_charge_trip_late', { ...params, stand_pct_h: '3200', reason: 'stalled' }, 'x')!;
    expect(stalled).not.toContain('3200');
  });

  it('reads the server sentence rather than a slot left unfilled', () => {
    for (const lng of ['ko', 'en', 'zh']) {
      const t = tOf(lng);
      expect(alarmSentence(t, 'robot_soc_fell', { from_pct: '80' }, 'server words')).toBe('server words');
      expect(alarmSentence(t, 'off_graph', { tolerance: '1.5', nearest: 'N-C3' }, 'server words')).toBe('server words');
    }
  });

  it('reads an empty value as none, and a percent slot holds only a number, on every code', () => {
    const jump = { charger: 'CH-1', within_s: '30', to_pct: '80' };
    for (const lng of ['ko', 'en', 'zh']) {
      const t = tOf(lng);
      const said = (from: string | undefined) =>
        alarmSentence(t, 'robot_charge_soc_jump', from === undefined ? jump : { ...jump, from_pct: from }, 'server words');
      expect(said(undefined)).toBe('server words');
      expect(said('')).toBe('server words');
      expect(said('unknown')).toBe('server words');
      // Zero is a level like any other.
      expect(said('0')).not.toBe('server words');
      expect(said('0')).toContain('0%');
      // A slot without a unit takes an empty value as none too.
      expect(alarmSentence(t, 'off_graph', { distance: '', tolerance: '1.5', nearest: 'N-C3' }, 'server words')).toBe(
        'server words',
      );
      // The drain a late trip names is a percent as well.
      const late = { charger: 'CH-1', eta_s: '240', arrive_pct: '6', reason: 'short' };
      expect(alarmSentence(t, 'robot_charge_trip_late', { ...late, drain_pct_h: 'fast' }, 'server words')).toBe(
        'server words',
      );
      expect(alarmSentence(t, 'robot_charge_trip_late', { ...late, drain_pct_h: '41', stand_pct_h: '' }, 'x')).toBe(
        alarmSentence(t, 'robot_charge_trip_late', { ...late, drain_pct_h: '41' }, 'x'),
      );
    }
  });

  it('reads the server sentence for a fall of charge whose levels are not numbers', () => {
    for (const lng of ['ko', 'en', 'zh']) {
      expect(alarmSentence(tOf(lng), 'robot_soc_fell', { from_pct: '80', to_pct: 'n/a' }, 'server words')).toBe(
        'server words',
      );
    }
  });

  it('words a fall of charge off the charger, naming both levels and what to check, in every language', () => {
    const check = { ko: '배터리 교환', en: 'battery swap', zh: '更换电池' };
    for (const lng of ['ko', 'en', 'zh'] as const) {
      const text = alarmSentence(tOf(lng), 'robot_soc_fell', { from_pct: '80', to_pct: '12' }, 'server words')!;
      expect(text).not.toBe('server words');
      expect(text).toContain('80%');
      expect(text).toContain('12%');
      expect(text).toContain(check[lng]);
    }
  });

  it('says why the route of a move of the fleet’s own could not be confirmed, in every language', () => {
    const said = { ko: '쥔 경로가 없다고', en: 'holds no route', zh: '未持有路径' } as const;
    for (const [lng, words] of Object.entries(said)) {
      for (const variant of ['own_move_resent', 'own_move_left']) {
        const text = alarmSentence(tOf(lng), 'robot_route_unconfirmed', { variant, cause: 'none', task: 't' }, 'x')!;
        expect(text, `${lng} ${variant}`).toContain(words);
        expect(text, `${lng} ${variant}`).not.toContain('routeCause');
      }
    }
  });

  it('says why a setting of the robot model is not used, for every reason and in every language', () => {
    const reasons = [
      ...['not_fitted', 'out_of_range', 'conflicts', 'stop_lowered', 'safety_bound', 'unknown_alarm'],
      ...['unsupported', 'several'],
    ];
    for (const lng of ['ko', 'en', 'zh']) {
      const said = reasons.map((reason) => {
        const text = alarmSentence(tOf(lng), 'robot_settings_refused', { path: 'fork.wait_ms', reason }, 'x')!;
        expect(text, `${lng} ${reason}`).toContain({ ko: '리프트 대기 한도', en: 'Lift wait limit', zh: '升降等待时限' }[lng]);
        expect(text, `${lng} ${reason}`).not.toContain('settingReason');
        return text;
      });
      expect(new Set(said).size, lng).toBe(reasons.length);
    }
  });

  it('words a robot kept from charging by why it waits, and reads an unknown reason as waiting alone', () => {
    const params = { battery: '14', waiting_s: '95' };
    for (const lng of ['ko', 'en', 'zh']) {
      const t = tOf(lng);
      const said = (variant: string, extra: Record<string, string> = {}) =>
        alarmSentence(t, 'robot_charge_waiting', { ...params, ...extra, variant }, 'server words')!;
      const full = said('no_free_charger');
      const handed = said('handed', { charger: 'CH-3' });
      const aside = said('moving_aside');
      const none = said('no_charger');
      const unknown = said('new');
      for (const text of [full, handed, aside, none, unknown]) {
        expect(text).not.toBe('server words');
        expect(text).not.toContain('{{');
        expect(text).toContain('14%');
        expect(text).toContain('95');
      }
      // Only a handed charger is named.
      expect(handed).toContain('CH-3');
      expect(new Set([full, handed, aside, none, unknown]).size).toBe(5);
    }
  });

  it('names the robots standing idle on the chargers a robot waits for, and only when there are any', () => {
    const params = { battery: '14', waiting_s: '95', charger: 'CH-3' };
    const move = { ko: '다른 곳으로 옮기십시오', en: 'move them elsewhere', zh: '请将其移到别处' } as const;
    for (const [lng, words] of Object.entries(move)) {
      for (const variant of ['no_free_charger', 'handed', 'moving_aside', 'new']) {
        const said = (extra: Record<string, string>) =>
          alarmSentence(tOf(lng), 'robot_charge_waiting', { ...params, variant, ...extra }, 'server words')!;
        const held = said({ holders: 'AMR-04, AMR-05' });
        expect(held, `${lng} ${variant}`).toContain('AMR-04, AMR-05');
        expect(held, `${lng} ${variant}`).toContain(words);
        for (const plain of [said({}), said({ holders: '' })]) {
          expect(plain, `${lng} ${variant}`).not.toBe('server words');
          expect(plain, `${lng} ${variant}`).not.toContain(words);
          expect(plain, `${lng} ${variant}`).not.toContain('{{');
        }
      }
    }
  });

  it('says why the route of a robot was changed on its way, each cause with what it names', () => {
    const causes: Record<string, Record<string, string>> = {
      robots: { holders: 'AMR-04, AMR-05' },
      stopped: { holders: 'AMR-04' },
      link: { from: 'N-1', to: 'N-2' },
      zone: { zone: 'Z-7', from: 'N-1', to: 'N-2' },
      door: { door: 'DOOR-1' },
      gives_way: { holders: 'AMR-04', node: 'W-3' },
    };
    for (const lng of ['ko', 'en', 'zh']) {
      const said = Object.entries(causes).map(([variant, values]) => {
        const text = alarmSentence(tOf(lng), 'robot_route_changed', { variant, ...values }, 'server words')!;
        expect(text, `${lng} ${variant}`).not.toBe('server words');
        for (const value of Object.values(values)) expect(text, `${lng} ${variant}`).toContain(value);
        return text;
      });
      // A cause the console does not know yet reads as the change alone.
      const unknown = alarmSentence(tOf(lng), 'robot_route_changed', { variant: 'new' }, 'server words')!;
      expect(unknown).not.toBe('server words');
      expect(new Set([...said, unknown]).size).toBe(7);
    }
  });

  it('says a robot drove on into a zone switched on, apart from one over a link switched off', () => {
    const link = { from: 'N-1', to: 'N-2' };
    const said = { ko: ['켜진 구역', '꺼진 경로'], en: ['switched on', 'switched-off'], zh: ['已开启', '已关闭'] } as const;
    for (const [lng, [on, off]] of Object.entries(said)) {
      const words = (extra: Record<string, string>) =>
        alarmSentence(tOf(lng), 'robot_passed_switched_off', { ...link, ...extra }, 'server words')!;
      const zone = words({ variant: 'zone', zone: 'Z-7' });
      expect(zone, lng).toContain('Z-7');
      expect(zone, lng).toContain(on);
      expect(zone, lng).not.toContain(off);
      expect(words({}), lng).toContain(off);
    }
  });

  it('names each robot of a list the fleet wrote by its id, and leaves the others as written', () => {
    const [known, unknown] = ['33333333-3333-4333-8333-333333333333', '55555555-5555-4555-8555-555555555555'];
    const named = (id: string) => (id === known ? 'AMR-07' : null);
    const params = { variant: 'robots', holders: `AMR-04, ${known}, ${unknown}` };
    expect(alarmSentence(tOf('en'), 'robot_route_changed', params, 'x', named)).toContain('AMR-04, AMR-07, 55555555 ');
  });

  it('says a robot moved with no order by the distance, whatever it says of its work', () => {
    const said = { ko: '명령 없이', en: 'no order from the fleet', zh: '没有管控指令' } as const;
    for (const [lng, words] of Object.entries(said)) {
      const t = tOf(lng);
      const moved = ['no_task', 'unknown', 'taken', 'ended_kept'].map(
        (variant) => alarmSentence(t, 'robot_task_mismatch', { variant, moved_m: '1.4', from: '1.0, 2.0' }, 'server words')!,
      );
      expect(new Set(moved).size, lng).toBe(1);
      expect(moved[0], lng).toContain(words);
      expect(moved[0], lng).toContain('1.4 m');
      // Work that differs from the fleet's with no move keeps its own words.
      const kept = alarmSentence(t, 'robot_task_mismatch', { variant: 'ended_kept' }, 'server words')!;
      expect(kept, lng).not.toBe('server words');
      expect(kept, lng).not.toContain(words);
    }
  });

  it('words a position that does not add up by why, and at Danger as one a person must release', () => {
    const params = { last: '1.0, 2.0', said: '9.0, 2.0', times: '3' };
    const release = { ko: '로봇 창에서 해제', en: 'release it from its popup', zh: '在机器人窗口中解除' } as const;
    for (const [lng, words] of Object.entries(release)) {
      const t = tOf(lng);
      const at = (grade: string, variant: string) =>
        standingAlarmSentence(t, { code: 'robot_position_implausible', params: { ...params, variant }, message: 'server words', grade }, () => null)!;
      const passing = ['jumped', 'moved', 'speed_disagrees'].map((variant) => at('Warning', variant));
      expect(new Set(passing).size, lng).toBe(3);
      for (const text of passing) {
        expect(text, lng).toContain('(1.0, 2.0) → (9.0, 2.0) m');
        expect(text, lng).not.toContain(words);
      }
      const lasting = at('Danger', 'jumped');
      expect(lasting, lng).toContain(words);
      expect(lasting, lng).toContain('(1.0, 2.0) → (9.0, 2.0) m');
      expect(at('Danger', 'moved'), lng).toBe(lasting);
      // The timeline's row of the same alarm reads as the alarm does.
      const event = { kind: 'AlarmRaised', code: 'robot_position_implausible', params: { ...params, variant: 'jumped' }, severity: 'Danger' };
      expect(eventDetail(t, event), lng).toBe(lasting);
      // So does the row of its end, which carries the grade it stood at; one from before it did still reads.
      const cleared = { ...event, kind: 'AlarmCleared' };
      expect(eventDetail(t, cleared), lng).toBe(t('alarm.cleared', { sentence: lasting }));
      expect(eventDetail(t, { ...cleared, severity: null }), lng).toBe(t('alarm.cleared', { sentence: at('Warning', 'jumped') }));
      // A cause the console does not know yet still says what the fleet does about it.
      expect(at('Warning', 'new'), lng).not.toBe('server words');
    }
  });

  it('names the robot a charger was handed over to, not its id', () => {
    const taker = '33333333-3333-4333-8333-333333333333';
    const params = { charger: 'CH-2', to_robot: taker };
    const named = (id: string) => (id === taker ? 'AMR-07' : null);
    for (const lng of ['ko', 'en', 'zh']) {
      const text = alarmSentence(tOf(lng), 'robot_charge_handed_over', params, 'server words', named)!;
      expect(text).toContain('AMR-07');
      expect(text).toContain('CH-2');
      expect(text).not.toContain(taker);
    }
    // A robot the roster does not know reads as its id's start, as an alarm's subject does.
    expect(alarmSentence(tOf('en'), 'robot_charge_handed_over', params, 'x')).toContain('33333333');
    expect(alarmSentence(tOf('en'), 'robot_charge_handed_over', params, 'x')).not.toContain(taker);
  });

  it('names a robot only where a value is its id: the same key holds a time zone on another code', () => {
    const robot = '44444444-4444-4444-8444-444444444444';
    const named = () => 'AMR-09';
    expect(
      alarmSentence(tOf('en'), 'door_left_open', { robot, task: 't', stage: '2' }, 'x', named),
    ).toContain('AMR-09');
    const zone = alarmSentence(tOf('en'), 'robot_utc_offset_mismatch', { robot: '+09:00', fleet: '+00:00' }, 'x', named);
    expect(zone).toContain('+09:00');
    expect(zone).not.toContain('AMR-09');
  });

  it('says why a robot refused a system reset asked for at its panel, each reason in its own words', () => {
    for (const lng of ['ko', 'en', 'zh']) {
      const t = tOf(lng);
      const plain = alarmSentence(t, 'robot_system_reset_refused', {}, 'server');
      expect(plain).not.toBe('server');
      const reasons = ['moving', 'automatic_with_nothing_to_recover', 'no_agent'].map((variant) =>
        alarmSentence(t, 'robot_system_reset_refused', { variant }, 'server'),
      );
      for (const words of reasons) {
        expect(words).not.toBe('server');
        expect(words).not.toBe(plain);
      }
      expect(new Set(reasons).size).toBe(3);
      // A reason the console has no words for reads as the plain sentence, not the server's English.
      expect(alarmSentence(t, 'robot_system_reset_refused', { variant: 'unknown' }, 'server')).toBe(plain);
      expect(alarmSentence(t, 'robot_system_reset_refused', { variant: 'brand_new' }, 'server')).toBe(plain);
    }
    expect(alarmSentence(tOf('ko'), 'robot_system_reset_refused', { variant: 'moving' }, 'x')).toContain('움직이는 중');
  });

  it('says a robot did not heed its flow cap, apart from driving over one it says it holds', () => {
    for (const lng of ['ko', 'en', 'zh']) {
      const t = tOf(lng);
      const unsaid = alarmSentence(t, 'traffic_speed_cap_unheeded', {}, 'server');
      const over = alarmSentence(
        t,
        'traffic_speed_cap_unheeded',
        { variant: 'over_speed', cap_mps: '0.60', speed_mps: '0.85' },
        'server',
      );
      expect(unsaid, lng).not.toBe('server');
      expect(over, lng).not.toBe('server');
      expect(over).not.toBe(unsaid);
      expect(over).toContain('0.60');
      expect(over).toContain('0.85');
      // Over speed without its values reads as the server's sentence rather than with an empty slot.
      expect(alarmSentence(t, 'traffic_speed_cap_unheeded', { variant: 'over_speed' }, 'server')).toBe('server');
    }
    expect(alarmSentence(tOf('ko'), 'traffic_speed_cap_unheeded', {}, 'x')).toContain('교통 상한');
  });

  it('says a robot restarts for a system reset it took, and words its silence after one as restarting', () => {
    for (const lng of ['ko', 'en', 'zh']) {
      const t = tOf(lng);
      expect(alarmSentence(t, 'robot_system_reset', {}, 'server')).not.toBe('server');
      const restarting = alarmSentence(t, 'robot_comms_lost', { variant: 'system_reset' }, 'server');
      expect(restarting).not.toBe('server');
      expect(restarting).not.toBe(alarmSentence(t, 'robot_comms_lost', {}, 'server'));
    }
    expect(alarmSentence(tOf('ko'), 'robot_comms_lost', { variant: 'system_reset' }, 'x')).toContain('시스템 리셋');
  });

  it('says a robot lost while holding work keeps that work from other robots, and how long it has been', () => {
    for (const lng of ['ko', 'en', 'zh']) {
      const holding = alarmSentence(tOf(lng), 'robot_comms_lost', { variant: 'holding', after_min: '5' }, 'x');
      expect(holding).toContain('5');
      expect(holding).not.toBe(alarmSentence(tOf(lng), 'robot_comms_lost', {}, 'x'));
    }
    // Cancelling the order does not free that work, so a person is sent to the robot assignment instead.
    const ko = alarmSentence(tOf('ko'), 'robot_comms_lost', { variant: 'holding', after_min: '5' }, 'x');
    expect(ko).toContain('다른 로봇에 넘어가지 않습니다');
    expect(ko).toContain('로봇 배정에서 그 로봇을 빼십시오');
  });

  it('names the docks, not the fitting, when only the chargers’ docks keep a robot from charging', () => {
    for (const lng of ['ko', 'en', 'zh']) {
      const dock = alarmSentence(tOf(lng), 'robot_charge_held_unfit', { battery: '20', variant: 'dock' }, 'x');
      expect(dock).toContain('20');
      expect(dock).not.toBe(alarmSentence(tOf(lng), 'robot_charge_held_unfit', { battery: '20' }, 'x'));
    }
    expect(alarmSentence(tOf('ko'), 'robot_charge_held_unfit', { battery: '20', variant: 'dock' }, 'x')).toContain(
      '도크',
    );
  });

  it('names where the chargers stand when every charger a robot fits is closed to it', () => {
    for (const lng of ['ko', 'en', 'zh']) {
      const closed = alarmSentence(tOf(lng), 'robot_charge_held_unfit', { battery: '20', variant: 'closed' }, 'x');
      expect(closed).toContain('20');
      expect(closed).not.toBe(alarmSentence(tOf(lng), 'robot_charge_held_unfit', { battery: '20' }, 'x'));
      expect(closed).not.toBe(
        alarmSentence(tOf(lng), 'robot_charge_held_unfit', { battery: '20', variant: 'dock' }, 'x'),
      );
    }
    expect(alarmSentence(tOf('ko'), 'robot_charge_held_unfit', { battery: '20', variant: 'closed' }, 'x')).toContain(
      '안전 구역',
    );
  });

  it('names the robots in the way that cannot be told to move, with why', () => {
    const stuck = 'R-2 (silent), R-3 (alarm:MOTOR_STALL), R-4 (new_reason)';
    const waits = { limit_s: '30', nodes: 'N-7', holders: 'R-2, R-3, R-4', variant: 'traffic_node', stuck };
    const charging = { battery: '14', waiting_s: '95', holders: 'R-2, R-3, R-4', variant: 'no_free_charger', stuck };
    for (const [lng, silent] of [
      ['ko', '로봇 응답 없음'],
      ['en', 'No reply from the robot'],
      ['zh', '机器人无应答'],
    ] as const) {
      const stalled = alarmSentence(tOf(lng), 'robot_drive_stalled', waits, 'server words')!;
      const low = alarmSentence(tOf(lng), 'robot_charge_waiting', charging, 'server words')!;
      for (const text of [stalled, low]) {
        expect(text).not.toBe('server words');
        expect(text).not.toContain('{{');
        expect(text).toContain(`R-2 — ${silent}`);
        expect(text).toContain('MOTOR_STALL');
        expect(text).toContain('R-4 — new_reason');
      }
    }
  });

  it('says where a robot stands behind one that cannot be told to move, and tells it from the others there', () => {
    const waits = { limit_s: '30', holders: 'R-2', variant: 'traffic_node', stuck: 'R-2 (silent)' };
    for (const lng of ['ko', 'en', 'zh']) {
      const said = (params: Record<string, string>) =>
        alarmSentence(tOf(lng), 'robot_drive_stalled', { ...waits, ...params }, 'server words')!;
      expect(said({ nodes: 'N-7' }), lng).toContain('N-7');
      expect(said({ zones: 'Z-1', variant: 'traffic' }), lng).toContain('Z-1');
      // One robot in the way is named once, as the one that cannot be told; beside others, all are.
      expect(said({ nodes: 'N-7' }).match(/R-2/g), lng).toHaveLength(1);
      expect(said({ nodes: 'N-7', holders: 'R-2, R-3' }), lng).toContain('R-3');
      const bare = said({});
      expect(bare, lng).not.toBe('server words');
      expect(bare, lng).not.toContain('{{');
    }
  });

  it('names a robot that cannot be told to move by its name where the fleet wrote its id', () => {
    const id = '0195c1d2-0000-7000-8000-000000000001';
    const stuck = `${id} (silent), R-3 (fault)`;
    const params = { limit_s: '30', nodes: 'N-7', holders: `${id}, R-3`, variant: 'traffic_node', stuck };
    const said = alarmSentence(tOf('en'), 'robot_drive_stalled', params, 'x', (robot) => (robot === id ? 'AMR-9' : null));
    expect(said).toContain('AMR-9 — No reply from the robot');
    expect(said).not.toContain(id);
  });

  it('words a drive stall by what keeps the robot standing', () => {
    const stalled = { limit_s: '30', zones: 'Z-1', holders: 'R-2' };
    for (const lng of ['ko', 'en', 'zh']) {
      const plain = alarmSentence(tOf(lng), 'robot_drive_stalled', stalled, 'x');
      const traffic = alarmSentence(tOf(lng), 'robot_drive_stalled', { ...stalled, variant: 'traffic' }, 'x');
      const reserved = alarmSentence(tOf(lng), 'robot_drive_stalled', { ...stalled, variant: 'traffic_reserved' }, 'x');
      const node = alarmSentence(
        tOf(lng),
        'robot_drive_stalled',
        { limit_s: '30', nodes: 'N-7', holders: 'R-2', variant: 'traffic_node' },
        'x',
      );
      expect(plain).toContain('30');
      expect(traffic).toContain('Z-1');
      expect(traffic).toContain('R-2');
      expect(reserved).toContain('Z-1');
      expect(reserved).not.toContain('R-2');
      const ring = alarmSentence(
        tOf(lng),
        'robot_drive_stalled',
        { limit_s: '30', ring: 'R-1, R-2, R-3', variant: 'traffic_ring' },
        'x',
      );
      const noWait = alarmSentence(
        tOf(lng),
        'robot_drive_stalled',
        { limit_s: '30', nodes: 'N-7', holders: 'R-2', variant: 'traffic_no_wait_node' },
        'x',
      );
      expect(node).toContain('N-7');
      expect(node).toContain('R-2');
      expect(ring).toContain('R-1, R-2, R-3');
      expect(noWait).toContain('R-2');
      expect(noWait).toContain('30');
      const restored = alarmSentence(tOf(lng), 'robot_drive_stalled', { limit_s: '30', variant: 'restored' }, 'x');
      expect(restored).toContain('30');
      expect(new Set([plain, traffic, reserved, node, ring, noWait, restored]).size).toBe(7);
    }
    expect(alarmSentence(tOf('ko'), 'robot_drive_stalled', { ...stalled, variant: 'traffic' }, 'x')).toContain(
      '구역 Z-1',
    );
  });

  it('words work that comes no nearer as a robot that moves, naming whom it gave way to where the fleet does', () => {
    for (const lng of ['ko', 'en', 'zh']) {
      const said = (params: Record<string, string>) =>
        alarmSentence(tOf(lng), 'robot_drive_stalled', { limit_s: '180', variant: 'no_nearer', nodes: 'N-7', ...params }, 'server words')!;
      expect(said({ holders: 'R-2' }), lng).toContain('R-2');
      for (const text of [said({ holders: 'R-2' }), said({})]) {
        expect(text, lng).toContain('180');
        expect(text, lng).not.toBe('server words');
        expect(text, lng).not.toContain('{{');
        expect(text, lng).not.toMatch(/서 있|has stood|已停留/);
      }
    }
  });

  it('names the idle robots a held drive waits behind', () => {
    for (const lng of ['ko', 'en', 'zh']) {
      const held = alarmSentence(tOf(lng), 'fleet_order_behind_idle', { limit_s: '30', holders: 'R-2, R-5' }, 'x');
      expect(held).toContain('R-2, R-5');
      expect(held).toContain('30');
    }
  });

  it.each([
    'fleet_route_unavailable',
    'fleet_order_behind_idle',
    'fleet_port_protocol_missing',
    'fleet_robot_pio_missing',
  ])('%s names the orders that wait, and reads whole where none asked for the work', (code) => {
    const behind = { limit_s: '30', holders: 'R-2' };
    for (const lng of ['ko', 'en', 'zh']) {
      const say = (params: Record<string, string>) => alarmSentence(tOf(lng), code, { ...behind, ...params }, 'server text')!;
      expect(say({ orders: 'WMS-1, WMS-2', order_count: '2' }), lng).toContain('WMS-1, WMS-2');
      expect(say({ orders: 'WMS-1, WMS-2', order_count: '9' }), lng).toMatch(/WMS-1, WMS-2\D*7/);
      const none = say({});
      expect(none, lng).not.toBe('server text');
      expect(none, lng).not.toMatch(/\{\{|\(주문 |\(order |（订单 /);
    }
  });

  it('names both reasons a drive has no way: what is switched off, and a robot askew in its dock', () => {
    const reasons = { ko: ['꺼진 노드', '비껴 서 있으면', '수동으로'], en: ['switched off', 'askew in the dock', 'by hand'], zh: ['被关闭', '停偏', '手动'] };
    for (const [lng, words] of Object.entries(reasons)) {
      const said = alarmSentence(tOf(lng), 'fleet_route_unavailable', {}, 'server text');
      for (const word of words) expect(said, lng).toContain(word);
    }
  });

  it('names the robot two paused for each other stand with', () => {
    for (const lng of ['ko', 'en', 'zh']) {
      const headOn = alarmSentence(tOf(lng), 'traffic_shadow_head_on', { holders: 'R-2' }, 'fallback');
      expect(headOn).toContain('R-2');
      expect(headOn).not.toBe('fallback');
    }
  });

  it('shows a robot’s own alarm as written', () => {
    expect(alarmSentence(tOf('ko'), 'motor_overheat', {}, 'Motor 2 over 90 C')).toBe('Motor 2 over 90 C');
  });

  it('tells what a cleared alarm said as past, not as still so', () => {
    const cleared = { kind: 'AlarmCleared', code: 'SAFETY_FIELD_WARNING_2', params: {}, detail: 'SAFETY_FIELD_WARNING_2: x' };
    for (const [lng, before] of [['ko', '해제 전: '], ['en', 'Was: '], ['zh', '解除前：']]) {
      const raised = eventDetail(tOf(lng), { ...cleared, kind: 'AlarmRaised' });
      expect(eventDetail(tOf(lng), cleared)).toBe(`${before}${raised}`);
    }
  });

  it('leaves a non-alarm event’s detail alone', () => {
    expect(eventDetail(tOf('ko'), { detail: 'zone A' })).toBe('zone A');
  });
});

describe('slots a robot and its model do not both name', () => {
  it('says each side only where it has some', () => {
    for (const lng of ['ko', 'en', 'zh'] as const) {
      const said = (robot_only: string, model_only: string) =>
        alarmSentence(tOf(lng), 'robot_deck_mismatch', { robot_only, model_only }, 'server words')!;
      const both = said('R1, R2', 'M1');
      expect(both, lng).toMatch(/R1, R2.*M1/);
      const [robot, model] = [said('R1', '-'), said('-', 'M1')];
      expect(robot, lng).toContain('R1');
      expect(model, lng).toContain('M1');
      expect(new Set([both, robot, model]).size, lng).toBe(3);
      for (const text of [both, robot, model]) expect(text, lng).not.toMatch(/server words|\{\{|[:：] ?-/);
    }
  });
});

describe('work given out again', () => {
  const [a, b] = ['0195c1d2-0000-7000-8000-000000000001', '0195c1d2-0000-7000-8000-000000000002'];
  const nameOf = (id: string) => ({ [a]: 'AMR-1', [b]: 'AMR-2' })[id] ?? null;

  it('says in every language at which robot and why it broke off', () => {
    for (const lng of ['ko', 'en', 'zh'] as const) {
      const said = ['task_failed', 'emergency_stop', 'circuit_breaker', 'restored_unclaimed', 'dispatch_refused'].map(
        (reason) =>
          eventDetail(tOf(lng), { kind: 'AlarmRaised', code: 'order_given_again', params: { order: 'WMS-1', times: '2', robot: a, reason }, detail: 'server words' }, nameOf)!,
      );
      expect(new Set(said).size, lng).toBe(5);
      for (const text of said) {
        expect(text, lng).toMatch(/WMS-1.*2.*AMR-1/);
        expect(text, lng).not.toMatch(/_|\{\{|server words/);
      }
    }
  });

  it('names the robot work keeps breaking off at, and the one an order waits for that is off the roster', () => {
    for (const lng of ['ko', 'en', 'zh'] as const) {
      const keeps = alarmSentence(tOf(lng), 'order_keeps_breaking_off', { order: 'WMS-1', times: '3', robot: a, reason: 'restored_unclaimed' }, 'server words', nameOf)!;
      const why = eventDetail(tOf(lng), { kind: 'OrderFailed', detail: '', end_reason: 'restored_unclaimed' })!;
      expect(keeps, lng).toMatch(/WMS-1.*3.*AMR-1/);
      expect(keeps, lng).toContain(why);
      const absent = alarmSentence(tOf(lng), 'order_robot_absent', { order: 'WMS-1', robot: b }, 'server words', nameOf)!;
      expect(absent, lng).toMatch(/WMS-1.*AMR-2/);
      for (const text of [keeps, absent]) expect(text, lng).not.toMatch(/_|\{\{|server words/);
    }
  });

  it('adds who failed to an order that failed for good, and leaves any other as it was', () => {
    for (const lng of ['ko', 'en', 'zh'] as const) {
      for (const code of ['order_failed', 'order_partially_completed']) {
        const said = (params: Record<string, string>) => alarmSentence(tOf(lng), code, { order: 'WMS-1', ...params }, 'server words', nameOf)!;
        const plain = said({});
        const two = said({ times: '1', robots: `${a}, ${b}`, reason: 'task_failed' });
        const one = said({ times: '2', robots: a, reason: 'emergency_stop' });
        const bare = said({ times: '2', robots: a, reason: '' });
        expect(plain, lng).not.toContain('AMR');
        expect(two, lng).toContain('AMR-1, AMR-2');
        expect(one, lng).toContain('AMR-1');
        expect(new Set([plain, two, one, bare]).size, lng).toBe(4);
        for (const text of [plain, two, one, bare]) expect(text, lng).not.toMatch(/_|\{\{|server words/);
      }
    }
  });
});

describe('why an order or a mission ended', () => {
  const REASONS = [
    ...['upstream_cancel', 'deadline_exceeded', 'operator_cancel', 'task_failed', 'emergency_stop', 'circuit_breaker'],
    ...['restored_unclaimed', 'solution_stop', 'world_swap', 'settled_by_person', 'restart_suspect'],
    ...['payload_mismatch', 'payload_unread', 'unreadable_record'],
  ];
  const failed = { kind: 'OrderFailed', detail: 'all missions failed' };

  it('has words in every language for each code the fleet gives', () => {
    for (const lng of ['ko', 'en', 'zh'] as const) {
      const said = REASONS.map((end_reason) => eventDetail(tOf(lng), { ...failed, end_reason }));
      expect(said.filter((why) => !why || why === failed.detail || why.includes('_')), lng).toEqual([]);
      expect(new Set(said).size, lng).toBe(REASONS.length);
    }
  });

  it('reads the server’s line for a row recorded without a code, and for a code it has no words for', () => {
    expect(eventDetail(tOf('ko'), failed)).toBe('all missions failed');
    expect(eventDetail(tOf('ko'), { ...failed, end_reason: null })).toBe('all missions failed');
    expect(eventDetail(tOf('ko'), { ...failed, end_reason: 'next_year' })).toBe('all missions failed');
  });

  it('says whether a robot had the work already as an order was cancelled', () => {
    const cancelled = { kind: 'OrderCancelled', end_reason: 'upstream_cancel' };
    expect(eventDetail(tOf('ko'), { ...cancelled, detail: 'InFlight' })).toBe('상위 취소 · 작업 중');
    expect(eventDetail(tOf('ko'), { ...cancelled, detail: 'BeforeStart' })).toBe('상위 취소 · 시작 전');
    expect(eventDetail(tOf('ko'), { ...cancelled, detail: 'NextYear' })).toBe('상위 취소');
  });

  it('tells work a person had held, which failed, from an order an operator cancelled', () => {
    const by = { end_reason: 'operator_cancel', detail: 'x' };
    expect(eventDetail(tOf('ko'), { ...by, kind: 'OrderFailed' })).toBe(ko.held.byPerson);
    expect(eventDetail(tOf('ko'), { ...by, kind: 'OrderCancelled' })).toBe(ko.held.causes.operator_cancel);
    expect(eventDetail(tOf('ko'), { end_reason: 'held_by_person', detail: 'x', kind: 'OrderFailed' })).toBe(ko.held.byPerson);
  });

  it('puts it after a mission’s name in place of the server’s words', () => {
    const mission = { kind: 'MissionFailed', code: 'move_robot', detail: 'Move R-1 → P-4 — settled by a person' };
    const params = { robot: 'R-1', destination: 'P-4', error: 'settled by a person' };
    expect(eventDetail(tOf('ko'), { ...mission, params, end_reason: 'emergency_stop' })).toBe('이동 R-1 → P-4 — 비상정지');
    expect(eventDetail(tOf('ko'), { ...mission, params, end_reason: 'next_year' })).toBe('이동 R-1 → P-4 — settled by a person');
    const done = { ...mission, kind: 'MissionCompleted', params: { robot: 'R-1', destination: 'P-4' } };
    expect(eventDetail(tOf('ko'), { ...done, end_reason: 'settled_by_person' })).toBe('이동 R-1 → P-4 — 사람이 정리');
    expect(eventDetail(tOf('ko'), done)).toBe('이동 R-1 → P-4');
  });

  it('puts it after the name of an order’s mission, which the server writes without a code', () => {
    const line = (kind: string, detail: string, end_reason?: string) => eventDetail(tOf('ko'), { kind, detail, end_reason });
    const name = 'drill-tote pl-3-A1 → pl-4-A1';
    expect(line('MissionFailed', `${name} — settled by a person`, 'payload_mismatch')).toBe(`${name} — 다른 운반물`);
    expect(line('MissionFailed', `${name} — the robot refused — twice`, 'task_failed')).toBe(`${name} — 태스크 실패`);
    expect(line('MissionCompleted', name, 'settled_by_person')).toBe(`${name} — 사람이 정리`);
    expect(line('MissionCompleted', name)).toBe(name);
    expect(line('MissionFailed', `${name} — settled by a person`)).toBe(`${name} — settled by a person`);
    expect(line('MissionFailed', `${name} — x`, 'next_year')).toBe(`${name} — x`);
  });
});

describe('mission names', () => {
  const failed = {
    kind: 'MissionFailed',
    code: 'move_robot',
    params: { robot: 'R-1', destination: 'P-4', error: 'no route' },
    detail: 'Move R-1 → P-4 — no route',
  };

  it('names a mission in the viewer’s language, with the cause after it', () => {
    expect(eventDetail(tOf('ko'), failed)).toBe('이동 R-1 → P-4 — no route');
    expect(eventDetail(tOf('zh'), { ...failed, kind: 'MissionStarted', params: { robot: 'R-1', destination: 'P-4' } })).toBe(
      '移动 R-1 → P-4',
    );
  });

  it('reads the server’s line for a name it has no words for', () => {
    expect(eventDetail(tOf('ko'), { ...failed, code: 'unknown_kind' })).toBe('Move R-1 → P-4 — no route');
  });
});

describe('eventHeadline', () => {
  it('reads an alarm outside the alarm lane as noted, not raised', () => {
    expect(eventHeadline(tOf('ko'), { kind: 'AlarmRaised', category: 'System' })).toBe('사건 기록');
    expect(eventHeadline(tOf('ko'), { kind: 'AlarmRaised', category: 'Alarm' })).toBe('알람 발생');
    expect(eventHeadline(tOf('en'), { kind: 'TaskFailed', category: 'Robot' })).toBe('Task failed');
  });
});

describe('alarmSubject', () => {
  const noRobot = () => null;

  it('names a robot, the fleet itself or an order by the upstream’s id', () => {
    expect(alarmSubject(tOf('ko'), { source: 'r-1' }, () => 'AMR-01')).toBe('AMR-01');
    expect(alarmSubject(tOf('ko'), { source: 'fleet' }, noRobot)).toBe('관제');
    expect(
      alarmSubject(tOf('ko'), { source: '3f2a9c1e-0000-0000-0000-000000000000', params: { order: 'MES-7' } }, noRobot),
    ).toBe('주문 MES-7');
    expect(alarmSubject(tOf('ko'), { source: '3f2a9c1e-0000-0000-0000-000000000000' }, noRobot)).toBe('3f2a9c1e');
  });
});

describe('a robot\'s answer to a position sent to it', () => {
  const answered = (params: Record<string, string>, detail: string | null = null) =>
    eventDetail(tOf('ko'), { kind: 'RobotPoseAnswered', params, detail });

  it('says it was taken, refused and why, or not answered', () => {
    expect(answered({ state: 'taken' })).toBe('받음');
    expect(answered({ state: 'no_answer' })).toBe('응답 없음');
    expect(answered({ state: 'refused', refusal: 'pose_other_map' })).toBe('거절 · 다른 지도');
    expect(answered({ state: 'refused', refusal: 'pose_too_far', off_mm: '2400', off_mrad: '100' })).toBe(
      '거절 · 2.4 m · 6° 차이',
    );
    expect(answered({ state: 'refused', refusal: 'pose_too_far' })).toBe('거절 · 측정값과 차이 큼');
  });

  it('quotes a robot that gives no code, and a code or a state this console does not know', () => {
    expect(answered({ state: 'refused' }, 'no such place')).toBe('거절 · no such place');
    expect(answered({ state: 'refused', refusal: 'pose_new' })).toBe('거절 · pose_new');
    expect(answered({ state: 'refused' })).toBe('거절 · 까닭 없음');
    expect(answered({ state: 'queued' }, 'later')).toBe('later');
  });
});

describe('the settings an alarm lists', () => {
  it('reads them by the names on the robot model card, each with its reason where they differ', () => {
    const said = (path: string, reason: string) =>
      alarmSentence(tOf('ko'), 'robot_settings_refused', { path, reason }, 'server text') ?? '';
    expect(said('fork, start_warning.warning_ms', 'out_of_range')).toContain('리프트, 경고 시간');
    const several = said('after_charge.contactor (not_fitted), alarms.MOTOR_STALL.grade (stop_lowered), lights.colour (newer), +3', 'several');
    expect(several).toContain('컨택터 점검 (장치 없음), 알람 등급 MOTOR_STALL (정지 등급 못 낮춤), lights.colour (까닭 모름), +3');
    expect(alarmSentence(tOf('en'), 'robot_settings_unsupported', { path: 'panel' }, 'server text')).toContain('Reset button');
  });
});

describe('rejectionSentence', () => {
  // Every RejectionReason name the fleet sends (servers/fleet/src/order.rs), so a new one shows up here.
  const reasons = [
    'FleetNotReady', 'ExternalIdConflict', 'QueueOverflow', 'DestinationUnavailable', 'NoRoute',
    'NoCapableRobot', 'PositionUnknown', 'UnknownJobTemplate', 'UnboundTemplateBinding', 'UnknownRobot',
    'NoServicePoint', 'PortDirectionMismatch', 'DropWithoutRobot', 'MoveIntoDock', 'UnknownPayloadType',
  ];

  it('words every fleet reason in every language instead of showing its name', () => {
    for (const lng of ['ko', 'en', 'zh']) {
      for (const reason of reasons) {
        const text = rejectionSentence(tOf(lng), reason);
        expect(text, `${lng} ${reason}`).not.toContain(reason);
        expect(text, `${lng} ${reason}`).not.toContain('order.reject');
      }
    }
  });

  it('keeps a reason it does not know inside the generic line', () => {
    expect(rejectionSentence(tOf('ko'), 'SomethingNew')).toContain('SomethingNew');
  });

  it('is the detail line of a refused-order event', () => {
    expect(eventDetail(tOf('ko'), { kind: 'OrderRejected', detail: 'NoRoute' })).toBe('출발과 도착을 잇는 경로가 없습니다.');
    expect(eventHeadline(tOf('ko'), { kind: 'OrderRejected' })).toBe('주문 거부');
  });
});
