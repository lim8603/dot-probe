import { describe, expect, it } from 'vitest';
import type { TFunction } from 'i18next';

import ko from '../../locales/ko/fleet.json';
import { NIL_ROBOT, type HeldMission } from './heldApi';
import {
  blockedWhy,
  causeState,
  hasRobot,
  heldByRobot,
  heldKeeper,
  heldName,
  heldOver,
  heldSlot,
  heldBecause,
  heldCannotResume,
  heldEndsAs,
  heldEndsAtHome,
  heldGrounds,
  heldNoResume,
  heldPlace,
  notPutAwayWhy,
  oldestHeldMinutes,
  resumePlaces,
  resumeEnds,
  resumeNext,
  stepsLeftAt,
  stoppedStep,
} from './heldText';

/** A `t` over the Korean fleet bundle, enough for these words. */
const t = ((key: string, opts?: { defaultValue?: string } & Record<string, unknown>) => {
  const value = key.split('.').reduce<unknown>((node, part) => (node as Record<string, unknown>)?.[part], ko);
  return typeof value === 'string'
    ? value.replace(/\{\{(\w+)\}\}/g, (_, name: string) => String(opts?.[name] ?? ''))
    : (opts?.defaultValue ?? key);
}) as unknown as TFunction<'fleet'>;

const row = (over: Partial<HeldMission>): HeldMission => ({
  mission_id: 'm',
  order_id: 'o',
  external_id: 'WMS-1',
  robot_id: 'r',
  cause: 'task_failed',
  judgement: 'present',
  outcome: 'mission_failed',
  place: { kind: 'on_robot' },
  since_ms: 0,
  resumable: false,
  can_resume: true,
  can_redirect: true,
  stopped_step_done: false,
  can_finish_midway: false,
  ...over,
});

describe('held mission words', () => {
  it('names the place with its port, and says when nobody confirmed it', () => {
    expect(heldPlace(t, row({ place: { kind: 'origin', target: 'P-1' } }))).toBe('출발 포트 · P-1');
    expect(heldPlace(t, row({ judgement: 'unknown', place: { kind: 'origin', target: 'P-1' } }))).toBe(
      '출발 포트 · P-1 · 확인 안 됨',
    );
    // An unknown place already says it is unknown.
    expect(heldPlace(t, row({ judgement: 'unknown', place: { kind: 'unknown' } }))).toBe('모름');
    expect(heldPlace(t, row({ place: { kind: 'named', place: '창고 뒤편' } }))).toBe('창고 뒤편');
  });

  it('says by which node a robot stands with it, except beside the robot itself', () => {
    const aboard = row({ place: { kind: 'on_robot', robot_id: 'r', node_id: 'N-12' } });
    expect(heldPlace(t, aboard)).toBe('로봇 위 · N-12 부근');
    expect(heldPlace(t, aboard, { node: false })).toBe('로봇 위');
    expect(heldPlace(t, row({}))).toBe('로봇 위');
  });

  it('says how the place is known, and asks for a look where nothing read the payload', () => {
    const now = 1_800_000_000_000;
    const known = (evidence: string | null, minutesAgo = 3) =>
      heldGrounds(t, row({ evidence, known_at_ms: now - minutesAgo * 60_000 }), now);
    expect(known('robot_sensor')).toEqual({ text: '로봇 적재 센서 · 3분 전', check: false });
    expect(known('equipment_sensor')).toEqual({ text: '설비 신호 · 3분 전', check: false });
    expect(known('person')).toEqual({ text: '사람이 확인 · 3분 전', check: false });
    expect(known('progress')).toEqual({ text: '작업 진행으로 추정 · 3분 전', check: true });
    expect(known('port_sensor')).toEqual({ text: '포트에 센서가 있으나 관제가 값을 읽지 않음 · 3분 전', check: true });
    // Grounds a newer fleet names are not shown as their code, nor taken for a confirmation.
    expect(known('lidar_guess')).toEqual({ text: '근거를 모름 · 3분 전', check: true });
    expect(known('toString')).toEqual({ text: '근거를 모름 · 3분 전', check: true });
    expect(known(null)).toBeNull();
    expect(heldGrounds(t, row({}), now)).toBeNull();
  });

  it('takes a handshake for where a payload was put down, not for one still aboard', () => {
    const known = (kind: string) => heldGrounds(t, row({ evidence: 'handshake', place: { kind } }), null);
    expect(known('destination')).toEqual({ text: '설비와 신호를 주고받아 끝낸 이재', check: false });
    // Taken on by signals, it may have been taken off by hand since the robot stands.
    expect(known('on_robot')).toEqual({ text: '설비와 신호를 주고받아 끝낸 이재', check: true });
  });

  it('tells work a person had held from an order they cancelled', () => {
    const asked = row({ cause: 'held_by_person' });
    expect(heldBecause(t, asked)).toBe(ko.held.byPerson);
    // Held before the fleet had that word for it.
    expect(heldBecause(t, row({ cause: 'operator_cancel' }))).toBe(ko.held.byPerson);
    expect(causeState(row({ cause: 'operator_cancel', resumable: false }))).toBeNull();
    expect(heldBecause(t, row({ cause: 'operator_cancel', outcome: 'cancelled' }))).toBe(ko.held.causes.operator_cancel);
    for (const resumable of [false, true]) expect(causeState({ ...asked, resumable })).toBeNull();
  });

  it('says what kept the work from its robot, in place of a failure', () => {
    const blocked = row({ blocked_by: 'fleet_route_unavailable', resumable: true });
    expect(heldBecause(t, blocked)).toBe(ko.held.blocked.cause);
    expect(blockedWhy(t, blocked)).toBe(ko.held.blocked.why.fleet_route_unavailable);
    expect(blockedWhy(t, row({ blocked_by: 'fleet_next_year' }))).toBe('fleet_next_year');
    expect(blockedWhy(t, row({}))).toBeNull();
    // Its robot is in order, which does not say that the route is there now.
    expect(causeState(blocked)).toBeNull();
    // A person had it held while it lacked the route: that is why it is held.
    expect(heldBecause(t, row({ ...blocked, cause: 'operator_cancel' }))).toBe(ko.held.byPerson);
  });

  it('says why a wrong payload was not put away, in words for each reason the fleet names', () => {
    const reasons = ['no_port', 'unknown_port', 'port_unusable', 'cannot_put_down', 'no_way', 'not_one_drop', 'not_aboard', 'held_otherwise', 'stopped_on_the_way'];
    const said = reasons.map((reason) => notPutAwayWhy(t, row({ not_put_away: reason })));
    expect(said).toEqual(Object.values(ko.held.notPutAway.why));
    expect(notPutAwayWhy(t, row({ not_put_away: 'next_year' }))).toBe(ko.held.notPutAway.other);
    expect(notPutAwayWhy(t, row({}))).toBeNull();
  });

  it('says that a cause stands or cleared only where the fleet watches for it', () => {
    const state = (over: Partial<HeldMission>) => causeState(row(over));
    expect([state({ resumable: false }), state({ resumable: true })]).toEqual(['stands', 'cleared']);
    // The fleet never turns these over: they wait for a word, robot in order or not.
    for (const resumable of [false, true]) {
      expect(state({ resumable, cause: 'payload_unread', waits_for: 'payload_id' })).toBeNull();
      expect(state({ resumable, cause: 'payload_unread' })).toBeNull();
      expect(state({ resumable, cause: 'payload_mismatch', outcome: 'payload_mismatch', waits_for: 'destination' })).toBeNull();
      expect(state({ resumable, cause: 'upstream_cancel' })).toBeNull();
    }
    // Its robot is back, and would refuse the same work again.
    expect(state({ refused_reason: 'load: the robot already carries a payload', resumable: true })).toBeNull();
    expect(state({ refused_reason: 'load: the robot already carries a payload', resumable: false })).toBe('stands');
  });

  it('asks for a look at a payload whose place is a word the robot does not leave the dock on', () => {
    const asks = (evidence: string, stopped_step_done: boolean) =>
      heldGrounds(t, row({ evidence, stopped_in: 'pick', stopped_step_done }), null)?.check;
    expect([asks('person', true), asks('person', false)]).toEqual([true, false]);
    // It may hang between the two though the robot's sensor reads it, the step failed or taken for done.
    expect([asks('robot_sensor', true), asks('robot_sensor', false)]).toEqual([true, true]);
  });

  it('counts a step done on a word among the steps left, so the drive after it does not end the order', () => {
    const doubted = row({ stopped_in: 'drop', stopped_step_done: true });
    // The frame counts that step as done and has the drive after it left.
    const left = stepsLeftAt(doubted, 1);
    expect(left).toBe(2);
    expect(resumeNext(t, 'drop', 'at_equipment', left, 'P-9')).toBe('다음 단계로 이어 감');
    expect(resumeEnds('pick', 'on_robot', left)).toBe(false);
    // A drive is left even where the frame has the mission no more.
    expect(resumeEnds('drop', 'at_equipment', stepsLeftAt(doubted, null))).toBe(false);
    // One that only failed is among them already.
    expect([stepsLeftAt(row({ stopped_in: 'drop' }), 1), stepsLeftAt(row({}), null)]).toEqual([1, null]);
  });

  it('tells work a robot refused from work that failed', () => {
    expect(heldBecause(t, row({}))).toBe('태스크 실패');
    expect(heldBecause(t, row({ refused_reason: 'battery: too low' }))).toBe('로봇이 작업을 거절');
    expect(heldBecause(t, row({ cause: 'emergency_stop', refused_reason: 'battery: too low' }))).toBe('비상정지');
  });

  it('fails the order of a wrong payload at its own destination too', () => {
    const wrong = row({ cause: 'payload_mismatch', outcome: 'payload_mismatch', waits_for: 'destination' });
    expect(heldEndsAtHome(t, wrong)).toBe('실패 · 다른 운반물');
    expect(heldEndsAtHome(t, row({}))).toBe('완료');
    // Withdrawn since, it ends as withdrawn, and still is not delivered.
    expect(heldEndsAtHome(t, row({ cause: 'payload_mismatch', outcome: 'cancelled' }))).toBe('취소');
  });

  it('says what to do where a row cannot resume', () => {
    expect(heldCannotResume(t, row({ cause: 'payload_unread', waits_for: 'payload_id' }))).toBe('운반물 ID 를 넣으면 이어 갑니다');
    expect(heldCannotResume(t, row({ cause: 'payload_mismatch', waits_for: 'destination' }))).toContain('다시 운반하거나 정리하세요');
    expect(heldCannotResume(t, row({ cause: 'upstream_cancel', outcome: 'cancelled' }))).toContain('상위 취소');
  });

  it('offers only the places the fleet takes', () => {
    const places = (over: Partial<HeldMission>) => resumePlaces(row(over));
    expect(places({})).toEqual(['on_robot', 'at_equipment']);
    expect(places({ can_finish_midway: true })).toEqual(['on_robot', 'at_equipment', 'between']);
    // Aboard, a payload nobody could identify waits for its id rather than for its place.
    const unread = { waits_for: 'payload_id', evidence: 'robot_sensor' };
    expect(places(unread)).toEqual(['at_equipment']);
    expect(places({ ...unread, can_finish_midway: true })).toEqual(['at_equipment', 'between']);
    expect(places({ waits_for: 'destination' })).toEqual(['on_robot', 'at_equipment']);
  });

  it('words the time since in its largest unit, and leaves out one it cannot tell', () => {
    const now = 1_800_000_000_000;
    const since = (ms: number) => heldGrounds(t, row({ evidence: 'person', known_at_ms: now - ms }), now)?.text;
    const [minute, hour] = [60_000, 3_600_000];
    // A fleet clock read a moment before the row's reads as just now, not as minus one minute.
    expect([-5_000, 59_000, minute, 59 * minute, hour, 23 * hour, 49 * hour].map(since)).toEqual(
      ['방금', '방금', '1분 전', '59분 전', '1시간 전', '23시간 전', '2일 전'].map((ago) => `사람이 확인 · ${ago}`),
    );
    expect(heldGrounds(t, row({ evidence: 'person', known_at_ms: now }), null)?.text).toBe('사람이 확인');
    expect(heldGrounds(t, row({ evidence: 'person', known_at_ms: null }), now)?.text).toBe('사람이 확인');
  });

  it('tells a cancel the fleet refused from one it took, and says what each ends as', () => {
    const waits = row({ cause: 'upstream_cancel', outcome: 'mission_failed' });
    expect([heldBecause(t, waits), heldEndsAs(t, waits)]).toEqual(['취소 거절 · 새 목적지 대기', '취소']);
    const taken = row({ cause: 'upstream_cancel', outcome: 'cancelled' });
    expect([heldBecause(t, taken), heldEndsAs(t, taken)]).toEqual(['상위 취소', '취소']);
    expect([heldBecause(t, row({})), heldEndsAs(t, row({}))]).toEqual(['태스크 실패', '실패']);
  });

  it('says that a withdrawn or overdue order is why it cannot resume, not what stopped it before', () => {
    const stopped = (outcome: string) => row({ cause: 'emergency_stop', outcome, can_resume: false });
    expect(heldNoResume(t, stopped('cancelled'))).toBe('상위 취소');
    expect(heldNoResume(t, stopped('deadline_exceeded'))).toBe('기한 초과');
    expect(heldNoResume(t, stopped('mission_failed'))).toBe('비상정지');
    expect(heldNoResume(t, row({ cause: 'operator_cancel', outcome: 'cancelled', can_resume: false }))).toBe('운영자 취소');
    // A person had it held, and the order was withdrawn after that.
    expect(heldNoResume(t, row({ cause: 'held_by_person', outcome: 'cancelled', can_resume: false }))).toBe('상위 취소');
  });

  it('asks where the payload is only of work that stopped in a pick or a drop', () => {
    expect(['pick', 'drop', 'navigate', null, undefined].map((stopped_in) => stoppedStep(row({ stopped_in })))).toEqual([
      'pick',
      'drop',
      null,
      null,
      null,
    ]);
  });

  it('says what resuming does by where the payload is', () => {
    // One payload to one place: the pick, the drive and the drop are left, or the drop alone.
    expect(resumeNext(t, 'pick', 'on_robot', 3, 'P-9')).toBe('목적지 P-9 (으)로 감');
    expect(resumeNext(t, 'pick', 'at_equipment', 3, 'P-9')).toBe('받기를 다시 함');
    expect(resumeNext(t, 'drop', 'on_robot', 1, 'P-9')).toBe('놓기를 다시 함');
    expect(resumeNext(t, 'drop', 'at_equipment', 1, 'P-9')).toBe('주문 완료');
  });

  it('says that a payload stuck between the two is moved on from there, which ends no order by itself', () => {
    for (const step of ['pick', 'drop'] as const) {
      expect(resumeNext(t, step, 'between', 1, 'P-9')).toBe('그 자리에서 이재를 이어서 끝냄');
      expect(resumeEnds(step, 'between', 1)).toBe(false);
    }
  });

  it('does not promise the destination or an end where the order has more to do first', () => {
    // Another pick before the drive, or an order with no destination of its own.
    expect(resumeNext(t, 'pick', 'on_robot', 4, 'P-9')).toBe('다음 단계로 이어 감');
    expect(resumeNext(t, 'pick', 'on_robot', 3, '')).toBe('다음 단계로 이어 감');
    // More work after the drop.
    expect(resumeNext(t, 'drop', 'at_equipment', 2, 'P-9')).toBe('다음 단계로 이어 감');
    // An order that only picks ends with its pick.
    expect(resumeNext(t, 'pick', 'on_robot', 1, null)).toBe('주문 완료');
  });

  it('ends an order withdrawn or overdue as that, delivered or not', () => {
    expect(resumeNext(t, 'drop', 'at_equipment', 1, 'P-9', '취소')).toBe('주문 종료 · 취소');
    expect(resumeNext(t, 'drop', 'on_robot', 1, 'P-9', '취소')).toBe('놓기를 다시 함');
  });

  it('ends the order at once only where the last step is done', () => {
    expect(resumeEnds('drop', 'at_equipment', 1)).toBe(true);
    expect(resumeEnds('drop', 'at_equipment', 2)).toBe(false);
    expect(resumeEnds('drop', 'on_robot', 1)).toBe(false);
    expect(resumeEnds('pick', 'at_equipment', 1)).toBe(false);
    // Without the mission in the frame, a drop is the last step and a pick is not.
    expect([resumeEnds('drop', 'at_equipment', null), resumeEnds('pick', 'on_robot', null)]).toEqual([true, false]);
  });

  it('knows a row without a robot', () => {
    expect(hasRobot(row({ robot_id: NIL_ROBOT }))).toBe(false);
    expect(hasRobot(row({}))).toBe(true);
  });

  it('keeps every held mission of a robot, and none of a row without one', () => {
    const [first, second] = [row({ mission_id: 'm1', slot: 'A1' }), row({ mission_id: 'm2', slot: 'A2' })];
    const other = row({ mission_id: 'm3', robot_id: 'r-other' });
    const byRobot = heldByRobot([first, other, second, row({ robot_id: NIL_ROBOT })]);
    expect(byRobot.get(first.robot_id)).toEqual([first, second]);
    expect([...byRobot.keys()].sort()).toEqual([first.robot_id, 'r-other'].sort());
  });

  it('has a word on a slot settled by the holds of that slot and of one nobody knows', () => {
    const [a1, a2, unknown] = [row({ slot: 'A1' }), row({ slot: 'A2' }), row({ slot: null })];
    expect(heldOver([a1, a2, unknown], 'A1')).toEqual([a1, unknown]);
    expect(heldOver([a2], 'A1')).toEqual([]);
    expect(heldOver([a1, a2, unknown])).toEqual([a1, a2, unknown]);
  });

  it('names what keeps the robot standing while the list has it', () => {
    const keeper = row({ mission_id: 'm1', external_id: 'WMS-1', slot: 'A1', cause: 'emergency_stop' });
    const kept = row({ mission_id: 'm2', slot: 'A2', cause: 'emergency_stop', held_with: 'm1', kept_by: 'm1' });
    expect(heldKeeper([kept, keeper], kept)).toBe(keeper);
    expect(heldKeeper([kept, keeper], keeper)).toBeNull();
    expect(heldKeeper([kept], kept)).toBeNull();
    // Another may keep the robot since, and one held for its own cause may be kept as well.
    const later = row({ mission_id: 'm3' });
    expect(heldKeeper([kept, keeper, later], { ...kept, kept_by: 'm3' })).toBe(later);
    expect(heldKeeper([keeper, later], { ...later, kept_by: 'm1' })).toBe(keeper);
    expect(heldBecause(t, { ...later, kept_by: 'm1' })).toBe(ko.held.causes.task_failed);
    // The cause it carries is that of the one it was held with, which would read as its own, once let go too.
    const free = { ...kept, kept_by: null };
    expect([heldKeeper([keeper, free], free), heldBecause(t, kept), heldBecause(t, free)]).toEqual([
      null, ko.held.withAnother, ko.held.withAnother,
    ]);
    expect(heldName(t, keeper)).toBe(`WMS-1 · ${ko.held.inSlot.replace('{{slot}}', 'A1')} · ${ko.held.causes.emergency_stop}`);
  });

  it('names the slot of a held payload only where one is known', () => {
    expect(heldSlot(t, row({ slot: 'A1' }))).toBe(ko.held.inSlot.replace('{{slot}}', 'A1'));
    expect([heldSlot(t, row({ slot: null })), heldSlot(t, row({}))]).toEqual([null, null]);
  });

  it('reports the longest wait in whole minutes, or nothing without a clock', () => {
    const held = [row({ since_ms: 0 }), row({ since_ms: 120_000 })];
    expect(oldestHeldMinutes(held, 330_000)).toBe(5);
    expect(oldestHeldMinutes(held, null)).toBeNull();
    expect(oldestHeldMinutes([], 330_000)).toBeNull();
  });
});
