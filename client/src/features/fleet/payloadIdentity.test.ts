import { describe, expect, it } from 'vitest';

import type { HeldMission } from './heldApi';
import type { FleetT } from './heldText';
import { enteredResult, identityState, isOrdered, payloadIdRefusal } from './payloadIdentity';

const t = ((key: string) => key) as unknown as FleetT;

describe('payload identity', () => {
  it('knows the states the fleet sends, and says nothing of one it does not', () => {
    const states = ['not_scanned', 'match', 'mismatch', 'unreadable', 'person_confirmed'];
    expect(states.map((state) => identityState({ state }))).toEqual(states);
    expect([identityState({ state: 'next_year' }), identityState({ scanned: 'PLT-1' })]).toEqual([null, null]);
  });

  it('refuses what the fleet would refuse', () => {
    expect(payloadIdRefusal(t, '  ')).toBe('payloadId.enterFirst');
    expect(payloadIdRefusal(t, 'P'.repeat(101))).toBe('payloadId.tooLong');
    // A character outside the basic plane is one character to the fleet as well.
    expect(payloadIdRefusal(t, '😀'.repeat(100))).toBeNull();
    expect(payloadIdRefusal(t, 'PLT\u001d01')).toBe('payloadId.badCharacter');
    expect(payloadIdRefusal(t, ' PLT-01 ')).toBeNull();
  });

  it('tells what came of an id by the rows held after it', () => {
    const row = (over: Partial<HeldMission>) => [{ mission_id: 'm', cause: 'payload_unread', ...over } as HeldMission];
    expect(enteredResult(true, 'm', null, null)).toBe('match');
    const wrong = row({ cause: 'payload_mismatch' });
    const gone = row({ mission_id: 'other' });
    expect(enteredResult(false, 'm', wrong, 'wait')).toBe('waits');
    expect(enteredResult(false, 'm', gone, 'carry_on')).toBe('carried');
    expect(enteredResult(false, 'm', gone, 'put_away')).toBe('put_away');
    // It left, and which way is not known.
    expect(enteredResult(false, 'm', gone, null)).toBe('mismatch');
    // It waits for a person only once the fleet says why it was not put away.
    expect(enteredResult(false, 'm', wrong, 'put_away')).toBe('mismatch');
    expect(enteredResult(false, 'm', row({ cause: 'payload_mismatch', not_put_away: 'no_way' }), 'put_away')).toBe('waits');
    // Held for something else, or not known: only that it was taken for another payload.
    expect(enteredResult(false, 'm', row({ cause: 'upstream_cancel' }), 'wait')).toBe('mismatch');
    expect(enteredResult(false, 'm', null, 'wait')).toBe('mismatch');
  });

  it('takes an id for the order\'s own letter for letter, and any where the order names none', () => {
    expect(isOrdered(' PLT-01 ', { expected: 'PLT-01' })).toBe(true);
    expect(isOrdered('plt-01', { expected: 'PLT-01' })).toBe(false);
    expect([isOrdered('X', {}), isOrdered('X', null)]).toEqual([true, true]);
  });
});
