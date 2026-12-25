import { describe, expect, it } from 'vitest';

import { EMPTY_OVERLAY, type OverlayDocument, type OverlayLink, type OverlayNode } from '../layout/overlayTypes';
import { HEADING_TOLERANCE, nearestNode } from './nearestNode';

function node(id: string, x: number, y: number, extra: Partial<OverlayNode> = {}): OverlayNode {
  return { id, label: `N${id}`, position: { x, y, theta: 0 }, constraints: [], ...extra };
}

function link(from: string, to: string, extra: Partial<OverlayLink> = {}): OverlayLink {
  return { id: `${from}-${to}`, from, to, ...extra };
}

function doc(nodes: OverlayNode[], links: OverlayLink[], preserved: Record<string, unknown> = {}): OverlayDocument {
  return { ...EMPTY_OVERLAY, nodes, links, preserved };
}

describe('nearestNode', () => {
  it('measures the way in along the link that reaches the node', () => {
    const near = nearestNode(doc([node('a', 0, 0), node('b', 1, 0)], [link('a', 'b')]), { x: 0.9, y: 0.05, theta: 0.05 })!;
    expect(near.id).toBe('b');
    expect(near.via).toBe('in');
    expect(near.other).toBe('Na');
    expect(near.turn).toBeCloseTo(-0.05, 6);
    expect(near.distance).toBeCloseTo(Math.hypot(0.1, 0.05), 6);
    expect(near.aligned).toBe(true);
  });

  it('says where the node lies in the robot frame', () => {
    // Facing north at the origin, a node one metre east is one metre to the right.
    const near = nearestNode(doc([node('a', 1, 0), node('b', 1, 5)], [link('a', 'b')]), { x: 0, y: 0, theta: Math.PI / 2 })!;
    expect(near.ahead).toBeCloseTo(0, 6);
    expect(near.left).toBeCloseTo(-1, 6);
  });

  it('passes over a node no link touches', () => {
    const near = nearestNode(doc([node('mark', 0, 0), node('a', 2, 0), node('b', 3, 0)], [link('a', 'b')]), {
      x: 0.1,
      y: 0,
      theta: 0,
    })!;
    expect(near.id).toBe('a');
  });

  it('takes the incoming link the robot already faces most nearly', () => {
    const east = node('w', -1, 0);
    const north = node('s', 0, -1);
    const near = nearestNode(doc([east, north, node('c', 0, 0)], [link('w', 'c'), link('s', 'c')]), {
      x: 0,
      y: 0,
      theta: Math.PI / 2 - 0.2,
    })!;
    expect(near.other).toBe('Ns');
    expect(near.turn).toBeCloseTo(0.2, 6);
    expect(near.aligned).toBe(false);
  });

  it('meets a node only links leave the way its link drives off', () => {
    const near = nearestNode(doc([node('s', 0, 0), node('t', 2, 0)], [link('s', 't')]), { x: 0, y: 0, theta: Math.PI / 2 })!;
    expect(near.id).toBe('s');
    expect(near.via).toBe('out');
    expect(near.other).toBe('Nt');
    expect(near.turn).toBeCloseTo(-Math.PI / 2, 6);
  });

  it('reads a curved link by the heading it reaches the node with', () => {
    const curved = link('a', 'b', {
      trajectory: { degree: 2, knot_vector: [0, 0, 0, 1, 1, 1], control_points: [{ x: 0, y: 0 }, { x: 1, y: 0 }, { x: 1, y: 1 }] },
    });
    const near = nearestNode(doc([node('a', 0, 0), node('b', 1, 1)], [curved]), { x: 1, y: 1, theta: 0 })!;
    expect(near.turn).toBeCloseTo(Math.PI / 2, 6);
  });

  it('reads the heading of a curve whose last two control points are one', () => {
    // The curve swings out and comes back to b heading west; the straight line between its ends runs east.
    const curved = link('a', 'b', {
      trajectory: {
        degree: 3,
        knot_vector: [0, 0, 0, 0, 1, 1, 1, 1],
        control_points: [{ x: 0, y: 0 }, { x: 3, y: 0 }, { x: 1, y: 0.5 }, { x: 1, y: 0.5 }],
      },
    });
    const near = nearestNode(doc([node('a', 0, 0), node('b', 1, 0.5)], [curved]), { x: 1, y: 0.5, theta: 0 })!;
    expect(near.turn).toBeCloseTo(Math.atan2(0.5, -2), 6);
  });

  it('meets a link driven in reverse facing back along it, not the way it runs', () => {
    const reverse = link('a', 'b', { drive: { orientation_type: 'tangential', orientation: Math.PI } });
    const site = doc([node('a', 0, 0), node('b', 1, 0)], [reverse]);
    // Facing west on b, as the robot arrives backing in: aligned.
    const backed = nearestNode(site, { x: 1, y: 0, theta: Math.PI })!;
    expect(backed.turn).toBeCloseTo(0, 6);
    expect(backed.aligned).toBe(true);
    // Facing east, the way the link runs: half a turn away.
    const along = nearestNode(site, { x: 1, y: 0, theta: 0 })!;
    expect(Math.abs(along.turn)).toBeCloseTo(Math.PI, 6);
    expect(along.aligned).toBe(false);
  });

  it('meets a link that holds one heading in the map frame at that heading, whatever way it runs', () => {
    const held = link('a', 'b', { drive: { orientation_type: 'global', orientation: Math.PI / 2 } });
    const site = doc([node('a', 0, 0), node('b', 1, 0)], [held]);
    const north = nearestNode(site, { x: 1, y: 0, theta: Math.PI / 2 })!;
    expect(north.turn).toBeCloseTo(0, 6);
    expect(north.aligned).toBe(true);
    const east = nearestNode(site, { x: 1, y: 0, theta: 0 })!;
    expect(east.turn).toBeCloseTo(Math.PI / 2, 6);
    expect(east.aligned).toBe(false);
  });

  it('turns a curved link’s end tangent by its orientation too', () => {
    const curved = link('a', 'b', {
      trajectory: { degree: 2, knot_vector: [0, 0, 0, 1, 1, 1], control_points: [{ x: 0, y: 0 }, { x: 1, y: 0 }, { x: 1, y: 1 }] },
      drive: { orientation_type: 'tangential', orientation: Math.PI },
    });
    // The curve reaches b heading north; driven in reverse the robot faces south there.
    const near = nearestNode(doc([node('a', 0, 0), node('b', 1, 1)], [curved]), { x: 1, y: 1, theta: -Math.PI / 2 })!;
    expect(near.turn).toBeCloseTo(0, 6);
    expect(near.aligned).toBe(true);
  });

  it('leaves out what the site does not use', () => {
    const nodes = [node('a', 0, 0), node('b', 1, 0), node('c', 0.2, 0.2)];
    const links = [link('a', 'b'), link('c', 'a', { enabled: false })];
    expect(nearestNode(doc(nodes, links), { x: 0.2, y: 0.2, theta: 0 })!.id).toBe('a');
    const offA = nearestNode(doc(nodes, links), { x: 0.05, y: 0, theta: 0 }, (kind, id, design) =>
      kind === 'node' && id === 'a' ? false : design,
    );
    expect(offA).toBeNull();
  });

  it('takes the node radius, else the layout radius, for being on the node', () => {
    const nodes = [node('a', 0, 0), node('b', 1, 0)];
    const at = { x: 1.25, y: 0, theta: 0 };
    expect(nearestNode(doc(nodes, [link('a', 'b')]), at)!.aligned).toBe(false);
    expect(nearestNode(doc(nodes, [link('a', 'b')], { node_arrival_radius: 0.3 }), at)!.radius).toBe(0.3);
    const own = [node('a', 0, 0), node('b', 1, 0, { arrival_radius: 0.4 })];
    expect(nearestNode(doc(own, [link('a', 'b')], { node_arrival_radius: 0.3 }), at)!.aligned).toBe(true);
  });

  it('counts a heading as aligned within the fleet tolerance only', () => {
    const d = doc([node('a', 0, 0), node('b', 1, 0)], [link('a', 'b')]);
    expect(nearestNode(d, { x: 1, y: 0, theta: HEADING_TOLERANCE * 0.9 })!.aligned).toBe(true);
    expect(nearestNode(d, { x: 1, y: 0, theta: HEADING_TOLERANCE * 1.1 })!.aligned).toBe(false);
  });

  it('has nothing to say on a layout without links', () => {
    expect(nearestNode(doc([node('a', 0, 0)], []), { x: 0, y: 0, theta: 0 })).toBeNull();
    expect(nearestNode(EMPTY_OVERLAY, { x: 0, y: 0, theta: 0 })).toBeNull();
  });
});
