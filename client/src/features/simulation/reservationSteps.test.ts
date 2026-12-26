import { describe, expect, it } from 'vitest';
import { dropsBeforePicking, plainHaul, stepsBody, stepsOf } from './reservationSteps';

describe('reservation steps', () => {
  it('come back from the store and go to it unchanged, with a field the screen does not know', () => {
    const stored = [
      { kind: 'pick', target: 'WH-01', note: 'kept' },
      { kind: 'work_instruction', target: 'STK-01' },
      { kind: 'drop', target: 'SHIP' },
    ];
    expect(stepsBody(stepsOf(stored))).toEqual(stored);
  });

  it('read an absent or malformed list as none', () => {
    expect(stepsOf(undefined)).toEqual([]);
    expect(stepsOf({ kind: 'pick' })).toEqual([]);
    expect(stepsOf([null, 'pick', { kind: 'fly', target: 'A' }, { kind: 'pick' }])).toEqual([]);
  });

  it('start as the haul between the two ends', () => {
    expect(stepsBody(plainHaul(' WH-01 ', 'SHIP'))).toEqual([
      { kind: 'pick', target: 'WH-01' },
      { kind: 'drop', target: 'SHIP' },
    ]);
  });

  it('are refused by the fleet when a drop comes before any pick, whatever else precedes it', () => {
    const steps = (...kinds: string[]) => stepsOf(kinds.map((kind) => ({ kind, target: 'A' })));
    expect(dropsBeforePicking(steps('move', 'drop', 'pick'))).toBe(true);
    expect(dropsBeforePicking(steps('pick', 'drop', 'drop'))).toBe(false);
    expect(dropsBeforePicking(steps('move', 'work_instruction'))).toBe(false);
  });
});
