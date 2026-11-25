import { describe, expect, it } from 'vitest';

import { applyCommand, revertCommand } from './editorCommands';
import { moveItemsCommand, nudgeOf, NUDGE_STEP_M, NUDGE_STEP_SHIFT_M } from './nodeMoves';
import { EMPTY_OVERLAY, type OverlayDocument } from './overlayTypes';

const doc: OverlayDocument = {
  ...EMPTY_OVERLAY,
  nodes: [
    { id: 'n1', position: { x: 1, y: 2, theta: 0.5 }, constraints: [] },
    { id: 'n2', position: { x: 4, y: 2, theta: 0 }, constraints: [] },
    { id: 'n3', position: { x: 9, y: 9, theta: 0 }, constraints: [] },
  ],
};

const positions = (d: OverlayDocument) => Object.fromEntries(d.nodes.map((n) => [n.id, n.position]));

describe('moveItemsCommand', () => {
  it('shifts the picked nodes by the same amount in one step, keeping their headings, and undo takes them back', () => {
    const command = moveItemsCommand(doc, 'nodes', ['n1', 'n2'], 0.25, -0.5);
    expect(command?.kind).toBe('batch');
    const moved = applyCommand(doc, command!);
    expect(positions(moved)).toEqual({
      n1: { x: 1.25, y: 1.5, theta: 0.5 },
      n2: { x: 4.25, y: 1.5, theta: 0 },
      n3: { x: 9, y: 9, theta: 0 },
    });
    expect(revertCommand(moved, command!)).toEqual(doc);
  });

  it('is a single move for one node, skips ids the layout lacks, and is nothing when nothing moves', () => {
    expect(moveItemsCommand(doc, 'nodes', ['n3', 'gone'], 1, 0)).toEqual({
      kind: 'move',
      collection: 'nodes',
      id: 'n3',
      before: { x: 9, y: 9, theta: 0 },
      after: { x: 10, y: 9, theta: 0 },
    });
    expect(moveItemsCommand(doc, 'nodes', ['gone'], 1, 0)).toBeNull();
    expect(moveItemsCommand(doc, 'nodes', ['n1'], 0, 0)).toBeNull();
  });
});

describe('nudgeOf', () => {
  it('moves a centimetre per arrow press and ten with Shift, up being +y on the site', () => {
    expect(nudgeOf('ArrowRight', false)).toEqual({ dx: NUDGE_STEP_M, dy: 0 });
    expect(nudgeOf('ArrowUp', false)).toEqual({ dx: 0, dy: NUDGE_STEP_M });
    expect(nudgeOf('ArrowLeft', true)).toEqual({ dx: -NUDGE_STEP_SHIFT_M, dy: 0 });
    expect(nudgeOf('ArrowDown', true)).toEqual({ dx: 0, dy: -NUDGE_STEP_SHIFT_M });
    expect(nudgeOf('Enter', false)).toBeNull();
  });
});
