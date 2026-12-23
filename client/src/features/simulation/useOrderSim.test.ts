import { describe, expect, it } from 'vitest';

import { OrderSimRequestError } from './orderSimApi';
import { withdrawFailure } from './useOrderSim';

describe('withdrawFailure', () => {
  const answered = (status: number, reason_code?: string) =>
    new OrderSimRequestError('the words', status, reason_code ? { error: 'x', reason_code } : undefined);

  it('tells a fleet that answered it cannot from one that was not reached', () => {
    expect(withdrawFailure(answered(502, 'order_sim.withdrawal_refused'))).toEqual({
      kind: 'refused',
      words: 'the words',
    });
    expect(withdrawFailure(answered(502, 'order_sim.fleet_unreachable'))).toEqual({ kind: 'unreachable' });
    expect(withdrawFailure(new TypeError('Failed to fetch'))).toEqual({ kind: 'unreachable' });
  });

  it('reads the other refusals by their status', () => {
    expect(withdrawFailure(answered(403, 'order_sim.role_required'))).toEqual({ kind: 'forbidden' });
    expect(withdrawFailure(answered(409, 'order_sim.withdrawal_not_taken'))).toEqual({ kind: 'refused' });
  });
});
