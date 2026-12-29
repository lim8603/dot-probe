import { describe, expect, it } from 'vitest';

import { EMPTY_OVERLAY, type OverlayDocument } from '../layout/overlayTypes';
import { policyValuesOf } from './policyForm';
import { putAwayPortProblem, putAwayPorts } from './putAwayPort';

const node = (id: string, constraints: string[] = []) => ({ id, position: { x: 0, y: 0, theta: 0 }, constraints });

const doc = {
  ...EMPTY_OVERLAY,
  nodes: [node('N-1'), node('N-2'), node('N-3', ['no-stop'])],
  equipments: [{ id: 'E-1', label: 'Rack', equipment_type: 'rack', pose: { x: 0, y: 0, theta: 0 } }],
  ports: [
    { id: 'P-10', node_id: 'N-1', label: 'Bay 10', equip_id: 'E-1', direction: 'In' },
    { id: 'P-2', node_id: 'N-2', label: 'Bay 2', direction: 'Out' },
    { id: 'P-a', node_id: 'N-1', label: 'Twin' },
    { id: 'P-b', node_id: 'N-2', label: 'Twin' },
    { id: 'P-off', node_id: 'N-1', enabled: false },
    { id: 'P-pass', node_id: 'N-3' },
  ],
} as unknown as OverlayDocument;

describe('the put-away port', () => {
  it('is picked from the ports a robot may stand at, by name, with the equipment and the way payloads pass', () => {
    expect(putAwayPorts(doc, (way) => way.toLowerCase())).toEqual([
      { id: 'P-2', label: 'Bay 2', hint: 'out' },
      { id: 'P-10', label: 'Bay 10', hint: 'Rack · in' },
      // One name for two ports: their ids part them.
      { id: 'P-a', label: 'Twin', hint: 'both · P-a' },
      { id: 'P-b', label: 'Twin', hint: 'both · P-b' },
    ]);
  });

  it('is found wanting where a robot would keep the payload', () => {
    const problem = (payload_hold: Record<string, string>) => putAwayPortProblem(doc, policyValuesOf({ payload_hold }));
    expect(problem({ put_away_at: 'P-10' })).toBeNull();
    expect(problem({ put_away_at: 'P-gone' })).toBe('absent');
    expect([problem({ put_away_at: 'P-off' }), problem({ put_away_at: 'P-pass' })]).toEqual(['noStand', 'noStand']);
    // None is wanted until payloads are to be put away.
    expect([problem({}), problem({ on_mismatch: 'put_away' })]).toEqual([null, 'unset']);
  });
});
