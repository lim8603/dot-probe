import { describe, expect, it } from 'vitest';

import { applyCommand, revertCommand } from './editorCommands';
import { centreOf, moveItemsCommand, nudgeOf, NUDGE_STEP_M, NUDGE_STEP_SHIFT_M, transformCommand } from './nodeMoves';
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

describe('transformCommand', () => {
  const site: OverlayDocument = {
    ...EMPTY_OVERLAY,
    nodes: [
      { id: 'a', position: { x: 2, y: 0, theta: 0 }, constraints: [] },
      { id: 'b', position: { x: 4, y: 0, theta: Math.PI }, constraints: [] },
      { id: 'c', position: { x: 9, y: 9, theta: 0 }, constraints: [] },
    ],
    links: [
      {
        id: 'ab',
        from: 'a',
        to: 'b',
        trajectory: {
          degree: 2,
          knot_vector: [0, 0, 0, 1, 1, 1],
          control_points: [
            { x: 2, y: 0 },
            { x: 3, y: 1 },
            { x: 4, y: 0 },
          ],
        },
      },
    ],
    equipments: [{ id: 'e', equipment_type: 'Charger', pose: { x: 1, y: 1, theta: 0 } }],
    zones: [{ id: 'z', name: 'z', taxonomy: 'route', polygon: [[0, 0], [1, 0], [1, 1]] } as OverlayDocument['zones'][number]],
  };
  const quarter = { dx: 0, dy: 0, angleRad: Math.PI / 2, pivot: { x: 0, y: 0 } };

  it('turns the whole layout about the pivot as one rigid step, headings and curves included, and undo restores it', () => {
    const command = transformCommand(site, quarter, null)!;
    const turned = applyCommand(site, command);
    expect(positions(turned)).toEqual({
      a: { x: 0, y: 2, theta: 1.570796 },
      b: { x: 0, y: 4, theta: -1.570796 },
      c: { x: -9, y: 9, theta: 1.570796 },
    });
    expect(turned.links[0].trajectory?.control_points).toEqual([
      { x: 0, y: 2 },
      { x: -1, y: 3 },
      { x: 0, y: 4 },
    ]);
    expect(turned.equipments[0].pose).toEqual({ x: -1, y: 1, theta: 1.570796 });
    expect(turned.zones[0].polygon).toEqual([[0, 0], [0, 1], [-1, 1]]);
    expect(revertCommand(turned, command)).toEqual(site);
  });

  it('moves only the picked nodes and curves between them, leaving equipment and zones where they are', () => {
    const shift = { dx: 0.5, dy: -0.25, angleRad: 0, pivot: { x: 0, y: 0 } };
    const moved = applyCommand(site, transformCommand(site, shift, ['a', 'b'])!);
    expect(positions(moved).c).toEqual({ x: 9, y: 9, theta: 0 });
    expect(positions(moved).a).toEqual({ x: 2.5, y: -0.25, theta: 0 });
    expect(moved.links[0].trajectory?.control_points[1]).toEqual({ x: 3.5, y: 0.75 });
    expect(moved.equipments).toEqual(site.equipments);
    expect(moved.zones).toEqual(site.zones);
  });

  it('is nothing for no move, and the default pivot is the middle of the picked nodes', () => {
    expect(transformCommand(site, { dx: 0, dy: 0, angleRad: 0, pivot: { x: 0, y: 0 } }, null)).toBeNull();
    expect(centreOf(site, ['a', 'b'])).toEqual({ x: 3, y: 0 });
    expect(centreOf(site, null)).toEqual({ x: 5.5, y: 4.5 });
  });

  it('turns a heading held in the map frame with the layout, straight links included, and leaves one along the link', () => {
    const driven: OverlayDocument = {
      ...site,
      links: [
        { id: 'ab', from: 'a', to: 'b', drive: { orientation_type: 'global' } },
        { id: 'ba', from: 'b', to: 'a', drive: { orientation: 0.5, orientation_type: 'tangential' } },
        { id: 'bc', from: 'b', to: 'c', drive: { orientation: 1, orientation_type: 'global' } },
      ],
    };
    const command = transformCommand(driven, quarter, ['a', 'b'])!;
    const turned = applyCommand(driven, command);
    expect(turned.links.map((l) => l.drive)).toEqual([
      { orientation: 1.570796, orientation_type: 'global' },
      { orientation: 0.5, orientation_type: 'tangential' },
      // One end stays behind, so the link is not turned as a whole.
      { orientation: 1, orientation_type: 'global' },
    ]);
    expect(revertCommand(turned, command)).toEqual(driven);
    const shifted = applyCommand(driven, transformCommand(driven, { ...quarter, angleRad: 0, dx: 1 }, null)!);
    expect(shifted.links.map((l) => l.drive)).toEqual(driven.links.map((l) => l.drive));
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
