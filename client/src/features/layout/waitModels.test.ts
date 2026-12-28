import { describe, expect, it } from 'vitest';

import { EMPTY_OVERLAY, type OverlayDocument, type OverlayNode, type OverlayZone } from './overlayTypes';
import { isWaitNode, nodesWithOwnWaitModels, waitModelsInForce } from './waitModels';

const node = (id: string, x: number, y: number, extra: Partial<OverlayNode> = {}): OverlayNode => ({
  id,
  position: { x, y, theta: 0 },
  constraints: [],
  ...extra,
});

/** A square wait zone from (x0, 0) to (x0 + 10, 10). */
const zone = (id: string, x0: number, extra: Partial<OverlayZone> = {}): OverlayZone => ({
  id,
  name: id,
  taxonomy: 'wait',
  polygon: [
    [x0, 0],
    [x0 + 10, 0],
    [x0 + 10, 10],
    [x0, 10],
  ],
  ...extra,
});

describe('waitModels', () => {
  // W1 and W2 overlap from x = 5 to 10; S is a service point outside both.
  const w1 = zone('W1', 0, { wait_models: ['lift'] });
  const w2 = zone('W2', 5, { wait_models: ['conveyor'] });
  const doc: OverlayDocument = {
    ...EMPTY_OVERLAY,
    zones: [w1, w2, zone('Off', 20, { wait_models: ['lift'], enabled: false })],
    nodes: [
      node('A', 2, 5),
      node('B', 7, 5),
      node('C', 3, 5, { wait_models: ['tow'] }),
      node('S', 40, 5, { service_point: true }),
      node('O', 25, 5),
      node('F', 40, 40),
    ],
  };
  const at = (id: string) => doc.nodes.find((n) => n.id === id)!;

  it('reads a wait node as the fleet does: a service point or a node in a wait zone in use', () => {
    expect(['A', 'B', 'C', 'S'].every((id) => isWaitNode(doc, at(id)))).toBe(true);
    expect(isWaitNode(doc, at('O'))).toBe(false); // in a zone that is off
    expect(isWaitNode(doc, at('F'))).toBe(false);
  });

  it("follows the node's own list, else every wait zone it stands in, else every model", () => {
    expect(waitModelsInForce(doc, at('C'))).toEqual({ source: 'node', models: ['tow'] });
    expect(waitModelsInForce(doc, at('A'))).toEqual({ source: 'zones', models: ['lift'], zones: [w1] });
    expect(waitModelsInForce(doc, at('B'))).toEqual({ source: 'zones', models: ['lift', 'conveyor'], zones: [w1, w2] });
    expect(waitModelsInForce(doc, at('S'))).toEqual({ source: 'all' });
  });

  it('leaves out a wait zone with no list of its own', () => {
    const open = { ...doc, zones: [zone('W1', 0), w2] };
    expect(waitModelsInForce(open, at('A'))).toEqual({ source: 'all' });
    expect(waitModelsInForce(open, at('B'))).toEqual({ source: 'zones', models: ['conveyor'], zones: [w2] });
  });

  it('finds the nodes of a zone set apart by a list of their own', () => {
    expect(nodesWithOwnWaitModels(doc, w1).map((n) => n.id)).toEqual(['C']);
    expect(nodesWithOwnWaitModels(doc, w2)).toEqual([]);
  });
});
