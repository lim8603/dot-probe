import { describe, expect, it } from 'vitest';
import type { TFunction } from 'i18next';

import ko from '../../locales/ko/fleet.json';
import type { OrderLive } from './fleetTypes';
import { cancelRefusedWhy, drawsAlike } from './orderRow';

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

  it('is not drawn again for what it does not show', () => {
    expect(drawsAlike(order(), order({ state: 'Received', mission_ids: [] }))).toBe(true);
  });
});
