import { describe, expect, it } from 'vitest';

import type { NamedRobot } from './orderRobotLists';
import { pickOf, resolveTarget, stillListed, toggleTarget } from './orderTargets';

const robot = (robotId: string, serialNumber: string) => ({ robotId, serialNumber }) as NamedRobot;
const A = robot('id-a', 'AMR-1');
const B = robot('id-b', 'AMR-2');
/** A renamed, its old serial given to B. */
const RENAMED = [robot('id-a', 'AMR-9'), robot('id-b', 'AMR-1')];

describe('resolveTarget', () => {
  it('follows a picked robot through a rename', () => {
    expect(resolveTarget(pickOf(A), RENAMED)).toMatchObject({ label: 'AMR-9', robot: { robotId: 'id-a' }, missing: null });
  });

  it('gives no robot for a picked one that is gone, even when another has its serial', () => {
    expect(resolveTarget(pickOf(A), [RENAMED[1]])).toMatchObject({ label: 'AMR-1', robot: null, missing: 'pickGone' });
  });

  it('takes a typed serial as the name of whichever robot has it', () => {
    expect(resolveTarget({ typed: 'AMR-1' }, RENAMED).robot?.robotId).toBe('id-b');
    expect(resolveTarget({ typed: 'AMR-7' }, RENAMED)).toMatchObject({ robot: null, missing: 'unknownRobot' });
  });
});

describe('toggleTarget', () => {
  it('checks a robot and takes the same one off after a rename', () => {
    const checked = toggleTarget([], A, [A, B]);
    expect(checked).toEqual([{ robotId: 'id-a', serial: 'AMR-1' }]);
    expect(toggleTarget(checked, RENAMED[1], RENAMED)).toHaveLength(2);
    expect(toggleTarget(checked, RENAMED[0], RENAMED)).toEqual([]);
  });

  it('takes off a typed serial that has come to the robot', () => {
    expect(toggleTarget([{ typed: 'AMR-2' }], B, [A, B])).toEqual([]);
  });
});

describe('stillListed', () => {
  it('keeps a pick only while the list holds it', () => {
    expect(stillListed([{ id: 'ZA' }, { id: 'ZB' }], 'ZB')).toBe('ZB');
    // Another solution's places, or a list that could not be read.
    expect(stillListed([{ id: 'ZA' }], 'ZB')).toBe('');
    expect(stillListed([], 'ZB')).toBe('');
  });
});
