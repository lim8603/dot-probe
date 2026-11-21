import { describe, expect, it } from 'vitest';
import {
  affectsGeometry,
  applyCommand,
  deleteEquipmentCommand,
  deleteItemsCommand,
  deleteNodeCommand,
  isIdTaken,
  linkEndPatch,
  nextItemId,
  nextPortLevel,
  renameCommand,
  revertCommand,
  shortId,
  withFollowingCurves,
  type EditorCommand,
} from './editorCommands';
import { curvePoints } from './linkCurves';
import {
  DEFAULT_ARRIVAL_RADIUS_M,
  EMPTY_OVERLAY,
  layoutArrivalRadius,
  serializeOverlay,
  type OverlayDocument,
  type OverlayNode,
  type OverlayTrajectory,
} from './overlayTypes';

const pose = (x: number, y: number, theta = 0) => ({ x, y, theta });
const node = (id: string, x = 0, y = 0): OverlayNode => ({
  id,
  position: pose(x, y),
  constraints: [],
});

function docWith(partial: Partial<OverlayDocument>): OverlayDocument {
  return { ...EMPTY_OVERLAY, ...partial };
}

describe('apply/revert symmetry', () => {
  it('add then revert returns the original document', () => {
    const doc = docWith({});
    const command: EditorCommand = { kind: 'add', collection: 'nodes', item: node('n1') };
    const applied = applyCommand(doc, command);
    expect(applied.nodes).toHaveLength(1);
    expect(revertCommand(applied, command)).toEqual(doc);
  });

  it('reverting a delete restores the original index', () => {
    const doc = docWith({ nodes: [node('a'), node('b'), node('c')] });
    const command: EditorCommand = {
      kind: 'delete',
      collection: 'nodes',
      item: doc.nodes[1],
      index: 1,
    };
    const applied = applyCommand(doc, command);
    expect(applied.nodes.map((n) => n.id)).toEqual(['a', 'c']);
    expect(revertCommand(applied, command).nodes.map((n) => n.id)).toEqual(['a', 'b', 'c']);
  });

  it('move writes position for nodes and pose for equipment', () => {
    const doc = docWith({
      nodes: [node('n1', 1, 1)],
      equipments: [{ id: 'e1', equipment_type: 'Charger', pose: pose(0, 0) }],
    });
    const moveNode: EditorCommand = {
      kind: 'move',
      collection: 'nodes',
      id: 'n1',
      before: pose(1, 1),
      after: pose(9, 9),
    };
    const moveEquipment: EditorCommand = {
      kind: 'move',
      collection: 'equipments',
      id: 'e1',
      before: pose(0, 0),
      after: pose(2, 2, 1.5),
    };
    const applied = applyCommand(applyCommand(doc, moveNode), moveEquipment);
    expect(applied.nodes[0].position).toEqual(pose(9, 9));
    expect(applied.equipments[0].pose).toEqual(pose(2, 2, 1.5));
    expect(revertCommand(revertCommand(applied, moveEquipment), moveNode)).toEqual(doc);
  });

  it('deleting a node keeps the ports using it as contact node but detaches them (ADR-066)', () => {
    const doc = docWith({
      nodes: [node('n1', 1, 1)],
      ports: [
        { id: 'p1', node_id: 'n1', level: 1 },
        { id: 'p2', node_id: 'n1', level: 2 },
        { id: 'p3', node_id: 'n-other' },
      ],
    });
    const command = deleteNodeCommand(doc, doc.nodes[0]);
    const applied = applyCommand(doc, command);
    expect(applied.nodes).toHaveLength(0);
    expect(applied.ports.map((p) => p.id)).toEqual(['p1', 'p2', 'p3']);
    expect(applied.ports.find((p) => p.id === 'p1')?.node_id).toBeUndefined();
    expect(applied.ports.find((p) => p.id === 'p2')?.node_id).toBeUndefined();
    expect(applied.ports.find((p) => p.id === 'p3')?.node_id).toBe('n-other');
    expect(revertCommand(applied, command)).toEqual(doc);
  });

  it('deleting equipment removes its unit port references and only clears equip_id on physical ports', () => {
    const doc = docWith({
      equipments: [
        { id: 'e1', equipment_type: 'Charger', pose: pose(0, 0) },
        { id: 'e2', equipment_type: 'Conveyor', pose: pose(1, 1) },
      ],
      ports: [
        { id: 'p1', node_id: 'n1', equip_id: 'e1' },
        { id: 'e1-A1', equip_id: 'e1', equipment_port_id: 'A1', label: '개체 값' },
        { id: 'p2', node_id: 'n2', equip_id: 'e1' },
        { id: 'p3', node_id: 'n3', equip_id: 'e2' },
        { id: 'p4', node_id: 'n4' },
      ],
    });
    const command = deleteEquipmentCommand(doc, doc.equipments[0]);
    const applied = applyCommand(doc, command);
    expect(applied.equipments.map((e) => e.id)).toEqual(['e2']);
    expect(applied.ports.map((p) => p.id)).toEqual(['p1', 'p2', 'p3', 'p4']);
    expect(applied.ports.find((p) => p.id === 'p1')?.equip_id).toBeUndefined();
    expect(applied.ports.find((p) => p.id === 'p2')?.equip_id).toBeUndefined();
    expect(applied.ports.find((p) => p.id === 'p3')?.equip_id).toBe('e2');
    expect(applied.ports.find((p) => p.id === 'p4')?.equip_id).toBeUndefined();

    const reverted = revertCommand(applied, command);
    expect(reverted).toEqual(doc);
  });

  it('nextPortLevel gives the next level of the node stack', () => {
    const doc = docWith({
      ports: [
        { id: 'p1', node_id: 'n1', level: 1 },
        { id: 'p2', node_id: 'n1', level: 3 },
      ],
    });
    expect(nextPortLevel(doc, 'n1')).toBe(4);
    expect(nextPortLevel(doc, 'n-empty')).toBe(1);
  });

  it('edit keeps the partial patch before and after', () => {
    const doc = docWith({
      links: [{ id: 'l1', from: 'a', to: 'b', speed_limit: 2 }],
    });
    const command: EditorCommand = {
      kind: 'edit',
      collection: 'links',
      id: 'l1',
      before: { speed_limit: 2, cost: undefined },
      after: { speed_limit: undefined, cost: 5 },
    };
    const applied = applyCommand(doc, command);
    expect(applied.links[0].cost).toBe(5);
    expect(applied.links[0].speed_limit).toBeUndefined();
    const reverted = revertCommand(applied, command);
    expect(reverted.links[0].cost).toBeUndefined();
    expect(reverted.links[0].speed_limit).toBe(2);
  });
});

describe('deleteNodeCommand deletes attached links', () => {
  it('deleting a node deletes every link attached to it', () => {
    const doc = docWith({
      nodes: [node('a'), node('b'), node('c')],
      links: [
        { id: 'ab', from: 'a', to: 'b' },
        { id: 'bc', from: 'b', to: 'c' },
        { id: 'ca', from: 'c', to: 'a' },
      ],
    });
    const command = deleteNodeCommand(doc, doc.nodes[1]);
    const applied = applyCommand(doc, command);
    expect(applied.nodes.map((n) => n.id)).toEqual(['a', 'c']);
    expect(applied.links.map((l) => l.id)).toEqual(['ca']);
  });

  it('undo restores the node and links in their original order (batch reverted in reverse)', () => {
    const doc = docWith({
      nodes: [node('a'), node('b')],
      links: [
        { id: 'ab', from: 'a', to: 'b' },
        { id: 'ba', from: 'b', to: 'a' },
      ],
    });
    const command = deleteNodeCommand(doc, doc.nodes[0]);
    const applied = applyCommand(doc, command);
    expect(applied.links).toHaveLength(0);
    expect(revertCommand(applied, command)).toEqual(doc);
  });

  it('a node without links is a single delete command, not a batch', () => {
    const doc = docWith({ nodes: [node('solo')] });
    const command = deleteNodeCommand(doc, doc.nodes[0]);
    expect(command.kind).toBe('delete');
  });
});

describe('renameCommand · deleteItemsCommand', () => {
  it('renaming a node updates link ends and port contact nodes, and revert restores the document', () => {
    const doc = docWith({
      nodes: [node('n1'), node('n2')],
      links: [{ id: 'l1', from: 'n1', to: 'n2' }],
      ports: [{ id: 'p1', node_id: 'n1' }],
    });
    const command = renameCommand(doc, 'nodes', 'n1', 'gate-1');
    const applied = applyCommand(doc, command);
    expect(applied.nodes.map((n) => n.id)).toEqual(['gate-1', 'n2']);
    expect(applied.links[0]).toMatchObject({ from: 'gate-1', to: 'n2' });
    expect(applied.ports[0].node_id).toBe('gate-1');
    expect(revertCommand(applied, command)).toEqual(doc);
    expect(isIdTaken(doc, 'nodes', 'n2')).toBe(true);
    expect(isIdTaken(doc, 'nodes', 'gate-1')).toBe(false);
  });

  it('renaming a link is a single command since nothing references it', () => {
    const doc = docWith({ nodes: [node('n1'), node('n2')], links: [{ id: 'l1', from: 'n1', to: 'n2' }] });
    const command = renameCommand(doc, 'links', 'l1', 'lane-1');
    expect(command.kind).toBe('rename');
    expect(applyCommand(doc, command).links[0].id).toBe('lane-1');
  });

  it('deleting two nodes together removes the link between them once, and revert restores the document', () => {
    const doc = docWith({
      nodes: [node('n1'), node('n2'), node('n3')],
      links: [
        { id: 'l12', from: 'n1', to: 'n2' },
        { id: 'l23', from: 'n2', to: 'n3' },
      ],
    });
    const command = deleteItemsCommand(doc, 'nodes', ['n1', 'n2'])!;
    const applied = applyCommand(doc, command);
    expect(applied.nodes.map((n) => n.id)).toEqual(['n3']);
    expect(applied.links).toEqual([]);
    expect(revertCommand(applied, command)).toEqual(doc);
    expect(deleteItemsCommand(doc, 'nodes', ['missing'])).toBeNull();
  });
});

describe('nextItemId: kind prefix + serial', () => {
  it('starts at 001 in an empty document, otherwise follows the highest number', () => {
    expect(nextItemId(EMPTY_OVERLAY, 'nodes')).toBe('N-001');
    const doc: OverlayDocument = { ...EMPTY_OVERLAY, nodes: [node('N-WH-N'), node('N-016'), node('N-003')] };
    expect(nextItemId(doc, 'nodes')).toBe('N-017');
    expect(nextItemId(EMPTY_OVERLAY, 'equipments')).toBe('EQ-001');
  });

  it('legacy UUIDs do not count toward the number', () => {
    const doc: OverlayDocument = { ...EMPTY_OVERLAY, nodes: [node('0f8e0c52-1d2b-4c1a-9b7a-3a5c2d1e0f00')] };
    expect(nextItemId(doc, 'nodes')).toBe('N-001');
  });
});

describe('shortId', () => {
  it('shortId keeps the first 8 characters of a UUID and readable ids as is', () => {
    expect(shortId('0f8e0c52-1d2b-4c1a-9b7a-3a5c2d1e0f00')).toBe('0f8e0c52');
    expect(shortId('P-WH-N-1F')).toBe('P-WH-N-1F');
  });
});

describe('withFollowingCurves: a curved link follows the nodes it joins', () => {
  /** A quarter turn left of radius 2 from (0, 0) heading +x to (2, 2): centre (0, 2). */
  const quarter: OverlayTrajectory = {
    degree: 2,
    knot_vector: [0, 0, 0, 1, 1, 1],
    control_points: [
      { x: 0, y: 0, weight: 1 },
      { x: 2, y: 0, weight: Math.SQRT1_2 },
      { x: 2, y: 2, weight: 1 },
    ],
  };
  const doc = docWith({
    nodes: [node('a', 0, 0), node('b', 2, 2), node('c', 5, 0)],
    links: [
      { id: 'curve', from: 'a', to: 'b', trajectory: quarter },
      { id: 'straight', from: 'b', to: 'c' },
    ],
  });
  const moveNode = (id: string, x: number, y: number): EditorCommand => {
    const at = doc.nodes.find((n) => n.id === id)!.position;
    return { kind: 'move', collection: 'nodes', id, before: at, after: pose(x, y, at.theta) };
  };
  const curveOf = (d: OverlayDocument) => d.links.find((l) => l.id === 'curve')!.trajectory!;

  it('keeps the shape on its new ends, and undo puts both back', () => {
    const command = withFollowingCurves(doc, moveNode('b', -2, 2));
    const moved = applyCommand(doc, command);
    const points = curvePoints(curveOf(moved))!;
    expect(points[0]).toEqual([0, 0]);
    expect(points.at(-1)).toEqual([-2, 2]);
    // The chord turned a quarter left at the same length: the centre (0, 2) turns to (-2, 0), the
    // radius stays 2.
    for (const [x, y] of points) expect(Math.hypot(x + 2, y)).toBeCloseTo(2, 6);
    expect(revertCommand(moved, command)).toEqual(doc);
  });

  it('moves the whole curve along when both its nodes move together', () => {
    const command = withFollowingCurves(doc, {
      kind: 'batch',
      commands: [moveNode('a', 10, 0), moveNode('b', 12, 2)],
    });
    const control = curveOf(applyCommand(doc, command)).control_points;
    expect(control.map((c) => [c.x, c.y])).toEqual([
      [10, 0],
      [12, 0],
      [12, 2],
    ]);
    expect(control[1].weight).toBeCloseTo(Math.SQRT1_2, 12);
  });

  it('follows a link re-pointed to another node, at either end, and undo puts both back', () => {
    const repoint = (end: 'from' | 'to', from: string, to: string): EditorCommand => ({
      kind: 'edit',
      collection: 'links',
      id: 'curve',
      before: linkEndPatch(end, from),
      after: linkEndPatch(end, to),
    });
    for (const [command, start, end] of [
      [withFollowingCurves(doc, repoint('to', 'b', 'c')), [0, 0], [5, 0]],
      [withFollowingCurves(doc, repoint('from', 'a', 'c')), [5, 0], [2, 2]],
    ] as const) {
      const after = applyCommand(doc, command);
      const points = curvePoints(curveOf(after))!;
      expect(points[0]).toEqual(start);
      expect(points.at(-1)).toEqual(end);
      expect(revertCommand(after, command)).toEqual(doc);
    }
  });

  it('leaves a curve on a renamed node as it is: its ends stay where they were', () => {
    const command = renameCommand(doc, 'nodes', 'b', 'bee');
    expect(withFollowingCurves(doc, command)).toBe(command);
  });

  it('leaves straight links and commands that move no node as they are', () => {
    const command = moveNode('c', 6, 0);
    expect(withFollowingCurves(doc, command)).toBe(command);
    const rename: EditorCommand = { kind: 'rename', collection: 'links', from: 'curve', to: 'arc' };
    expect(withFollowingCurves(doc, rename)).toBe(rename);
  });
});

describe('layout command: a whole-layout value', () => {
  it('sets the layout arrival radius, keeps the other top-level keys, and undo takes it out again', () => {
    const doc = docWith({ preserved: { site_note: 'kept' } });
    const command: EditorCommand = {
      kind: 'layout',
      before: { node_arrival_radius: undefined },
      after: { node_arrival_radius: 0.3 },
    };
    const applied = applyCommand(doc, command);
    expect(applied.preserved).toEqual({ site_note: 'kept', node_arrival_radius: 0.3 });
    expect(layoutArrivalRadius(applied)).toBe(0.3);
    const reverted = revertCommand(applied, command);
    expect(reverted).toEqual(doc);
    expect('node_arrival_radius' in reverted.preserved).toBe(false);
  });

  it('clearing the value leaves the key out of the saved overlay, so the world default applies', () => {
    const doc = docWith({ preserved: { node_arrival_radius: 0.3 } });
    const command: EditorCommand = {
      kind: 'layout',
      before: { node_arrival_radius: 0.3 },
      after: { node_arrival_radius: undefined },
    };
    const applied = applyCommand(doc, command);
    expect('node_arrival_radius' in serializeOverlay(applied)).toBe(false);
    expect(layoutArrivalRadius(applied)).toBe(DEFAULT_ARRIVAL_RADIUS_M);
    expect(revertCommand(applied, command)).toEqual(doc);
  });

  it('draws nothing, so the canvas features are not rebuilt', () => {
    const command: EditorCommand = { kind: 'layout', before: {}, after: { node_arrival_radius: 0.5 } };
    expect(affectsGeometry(command)).toBe(false);
    expect(affectsGeometry({ kind: 'batch', commands: [command] })).toBe(false);
  });
});
