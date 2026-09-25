import { describe, expect, it } from 'vitest';

import { applyCommand, revertCommand } from './editorCommands';
import { alignNodesCommand } from './nodeAlignment';
import { EMPTY_OVERLAY, type OverlayNode } from './overlayTypes';

const node = (id: string, x: number, y: number): OverlayNode => ({
  id,
  position: { x, y, theta: 0 },
  constraints: [],
});

const positions = (nodes: OverlayNode[]) => nodes.map((n) => [n.position.x, n.position.y]);

describe('alignNodesCommand', () => {
  const nodes = [node('a', 1, 5), node('b', 4, 2), node('c', 9, 8)];

  it('left and right alignment change only x, top and bottom only y (y grows upward)', () => {
    const doc = { ...EMPTY_OVERLAY, nodes };
    const left = applyCommand(doc, alignNodesCommand(nodes, 'left')!);
    expect(positions(left.nodes)).toEqual([[1, 5], [1, 2], [1, 8]]);
    const right = applyCommand(doc, alignNodesCommand(nodes, 'right')!);
    expect(positions(right.nodes)).toEqual([[9, 5], [9, 2], [9, 8]]);
    const top = applyCommand(doc, alignNodesCommand(nodes, 'top')!);
    expect(positions(top.nodes)).toEqual([[1, 8], [4, 8], [9, 8]]);
    const bottom = applyCommand(doc, alignNodesCommand(nodes, 'bottom')!);
    expect(positions(bottom.nodes)).toEqual([[1, 2], [4, 2], [9, 2]]);
  });

  it('distribution keeps both ends and spaces the rest evenly', () => {
    const doc = { ...EMPTY_OVERLAY, nodes };
    const h = applyCommand(doc, alignNodesCommand(nodes, 'distribute-h')!);
    expect(positions(h.nodes)).toEqual([[1, 5], [5, 2], [9, 8]]);
    // y is already evenly spaced at 2, 5 and 8: nothing moves, so there is no command.
    expect(alignNodesCommand(nodes, 'distribute-v')).toBeNull();
    const tall = [node('a', 0, 0), node('b', 3, 1), node('c', 6, 10)];
    const v = applyCommand({ ...EMPTY_OVERLAY, nodes: tall }, alignNodesCommand(tall, 'distribute-v')!);
    expect(positions(v.nodes)).toEqual([[0, 0], [3, 5], [6, 10]]);
  });

  it('two nodes cannot be distributed, an aligned set yields no command, and revert restores the positions', () => {
    expect(alignNodesCommand(nodes.slice(0, 2), 'distribute-h')).toBeNull();
    expect(alignNodesCommand([node('a', 1, 5), node('b', 1, 2)], 'left')).toBeNull();
    const doc = { ...EMPTY_OVERLAY, nodes };
    const command = alignNodesCommand(nodes, 'top')!;
    expect(revertCommand(applyCommand(doc, command), command)).toEqual(doc);
  });
});
