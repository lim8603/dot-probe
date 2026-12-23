import { afterEach, describe, expect, it, vi } from 'vitest';

import type { OrderLive } from './fleetTypes';
import { changeOrderPriority, inAssignmentOrder, priorityLevel } from './orderPriority';

function order(external_id: string, priority: number): OrderLive {
  return {
    order_id: external_id,
    external_id,
    source: 'MES',
    state: 'Processing',
    origin: 'A',
    destination: 'B',
    payload_type: 'pallet',
    priority,
    priority_by: 'order',
    mission_ids: ['m'],
  };
}

describe('inAssignmentOrder', () => {
  it('puts the most urgent first and keeps the received order among alike, as the fleet assigns', () => {
    const received = [order('a', 1), order('b', 3), order('c', 0), order('d', 1), order('e', 3)];
    expect(inAssignmentOrder(received).map((o) => o.external_id)).toEqual(['b', 'e', 'a', 'd', 'c']);
    expect(received[0].external_id).toBe('a');
  });
});

describe('priorityLevel', () => {
  it('names the four levels and no other number', () => {
    expect([0, 1, 2, 3].map(priorityLevel)).toEqual([0, 1, 2, 3]);
    expect([-1, 4, 1.5].map(priorityLevel)).toEqual([null, null, null]);
  });
});

describe('changeOrderPriority', () => {
  afterEach(() => vi.unstubAllGlobals());

  const answers = (status: number, body: unknown) => {
    const fetchMock = vi.fn<typeof fetch>().mockResolvedValue(new Response(JSON.stringify(body), { status }));
    vi.stubGlobal('fetch', fetchMock);
    return fetchMock;
  };

  it('posts the level and tells a recorded change from one whose record follows', async () => {
    const sent = answers(200, { order_id: 'o 1', from: 1, priority: 3 });
    await expect(changeOrderPriority('o 1', 3, 'token')).resolves.toBe('changed');
    const [url, init] = sent.mock.calls[0];
    expect(String(url)).toMatch(/\/orders\/o%201\/priority$/);
    expect(init).toMatchObject({ method: 'POST', body: '{"priority":3}' });
    answers(202, { order_id: 'o 1', from: 1, priority: 3 });
    await expect(changeOrderPriority('o 1', 3, 'token')).resolves.toBe('unrecorded');
  });

  it('fails with the reason when a robot took the order meanwhile', async () => {
    answers(409, { error: 'the order is already assigned to a robot', reason_code: 'fleet.order_assigned' });
    await expect(changeOrderPriority('o', 3, 'token')).rejects.toMatchObject({
      status: 409,
      problem: { reason_code: 'fleet.order_assigned' },
    });
  });
});
