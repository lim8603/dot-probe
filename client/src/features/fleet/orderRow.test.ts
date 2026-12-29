import { describe, expect, it } from 'vitest';
import type { TFunction } from 'i18next';

import i18n from '../../i18n';
import ko from '../../locales/ko/fleet.json';
import type { OrderLive } from './fleetTypes';
import { cancelRefusedWhy, cancelWaitsWhy, drawsAlike, givenAgainLine } from './orderRow';

/** A `t` over the Korean fleet bundle, enough for these words. */
const t = ((key: string, opts?: { defaultValue?: string }) => {
  const value = key.split('.').reduce<unknown>((node, part) => (node as Record<string, unknown>)?.[part], ko);
  return typeof value === 'string' ? value : (opts?.defaultValue ?? key);
}) as unknown as TFunction<'fleet'>;

const order = (over: Partial<OrderLive> = {}): OrderLive => ({
  order_id: 'o',
  external_id: 'WMS-1',
  source: 'WMS',
  state: 'Processing',
  origin: 'P-1',
  destination: 'P-2',
  payload_type: 'pallet',
  priority: 1,
  priority_by: 'order',
  mission_ids: ['m'],
  ...over,
});

describe('order row', () => {
  it('says why a withdrawal was refused, and shows a reason it does not know as sent', () => {
    expect(cancelRefusedWhy(t, 'payload_aboard')).toBe('운반물이 로봇에 있음');
    expect(cancelRefusedWhy(t, 'payload_may_be_aboard')).toBe('운반물이 로봇에 있을 수 있음');
    expect(cancelRefusedWhy(t, 'brand_new')).toBe('brand_new');
  });

  it('says what a cancelled order that is still listed waits for, in every language', () => {
    const name = (id: string) => (id === 'r1' ? 'AMR-01' : null);
    const unknown = '0195c1d2-0000-7000-8000-000000000001';
    const said = (lng: string, cause: string, ...robot_ids: string[]) =>
      cancelWaitsWhy(i18n.getFixedT(lng, 'fleet'), { cause, robot_ids }, name);
    expect(said('ko', 'operator_cancel', 'r1')).toBe('운영자 취소 · AMR-01의 답을 기다림');
    expect(said('ko', 'operator_cancel', 'r1', unknown)).toContain('AMR-01, 0195c1d2');
    expect(said('ko', 'upstream_cancel')).toBe('상위 취소 · 로봇의 답을 기다림');
    for (const lng of ['ko', 'en', 'zh']) {
      for (const cause of ['upstream_cancel', 'operator_cancel', 'deadline_exceeded', 'solution_stop', 'world_swap']) {
        expect(said(lng, cause, 'r1'), `${lng} ${cause}`).not.toContain(cause);
        expect(said(lng, cause, 'r1'), `${lng} ${cause}`).toContain('AMR-01');
      }
    }
    expect(said('ko', 'brand_new', 'r1')).toContain('brand_new');
  });

  it('is drawn again when the upstream is refused, refused again, or changes the destination', () => {
    const refused = order({ cancel_refusal: { at_ms: 1, reason: 'payload_may_be_aboard' } });
    // Every frame carries new objects: the same refusal must not draw the row again.
    expect(drawsAlike(refused, order({ cancel_refusal: { at_ms: 1, reason: 'payload_may_be_aboard' } }))).toBe(true);
    expect(drawsAlike(order(), refused)).toBe(false);
    expect(drawsAlike(refused, order({ cancel_refusal: { at_ms: 2, reason: 'payload_may_be_aboard' } }))).toBe(false);
    expect(drawsAlike(refused, order({ cancel_refusal: { at_ms: 1, reason: 'payload_aboard' } }))).toBe(false);
    expect(drawsAlike(order(), order({ destination: 'P-3', destination_changed_from: 'P-2' }))).toBe(false);
    // Changed away and back: only where it went before differs.
    expect(drawsAlike(order(), order({ destination_changed_from: 'P-3' }))).toBe(false);
  });

  it('is drawn again when its payload is read, or a person says which it is', () => {
    const ordered = { expected: 'PLT-1', state: 'not_scanned' };
    expect(drawsAlike(order({ payload_identity: ordered }), order({ payload_identity: { ...ordered } }))).toBe(true);
    const read = { expected: 'PLT-1', scanned: 'PLT-1', state: 'match' };
    for (const now of [read, { ...read, state: 'person_confirmed' }, { ...read, scanned: 'PLT-2', state: 'mismatch' }, null]) {
      expect(drawsAlike(order({ payload_identity: ordered }), order({ payload_identity: now }))).toBe(false);
    }
    expect(drawsAlike(order({ payload_identity: { scanned: 'A' } }), order({ payload_identity: { scanned: 'B' } }))).toBe(false);
  });

  it('says how often its work was given out again, and at which robot and why it broke off last', () => {
    const name = (id: string) => (id === 'r1' ? 'AMR-01' : null);
    const said = (lng: string, reason: string, robot_id = 'r1') =>
      givenAgainLine(i18n.getFixedT(lng, 'fleet'), { times: 2, reason, robot_id }, name);
    expect(said('ko', 'task_failed')).toBe('2번째 다시 맡김 · 앞 로봇 AMR-01: 태스크 실패');
    expect(said('ko', 'task_failed', '0195c1d2-0000-7000-8000-000000000001')).toContain('0195c1d2:');
    for (const lng of ['ko', 'en', 'zh']) expect(said(lng, 'dispatch_refused'), lng).not.toMatch(/dispatch_refused|\{\{/);
  });

  it('is not drawn again for what it does not show', () => {
    expect(drawsAlike(order(), order({ state: 'Received', mission_ids: [] }))).toBe(true);
  });
});
