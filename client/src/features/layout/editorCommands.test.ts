import { describe, expect, it } from 'vitest';
import {
  applyCommand,
  deleteEquipmentCommand,
  deleteItemsCommand,
  deleteNodeCommand,
  isIdTaken,
  moveEquipmentCommand,
  nextItemId,
  nextPortLevel,
  portSitePosition,
  renameCommand,
  revertCommand,
  shortId,
  type EditorCommand,
} from './editorCommands';
import { EMPTY_OVERLAY, type OverlayDocument, type OverlayNode } from './overlayTypes';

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

describe('equipment moves carry their ports', () => {
  const placement = { id: 'pl-1', equipment_type: 'stocker', pose: pose(20, 10, 0) };
  const withOffset = { id: 'p1', equip_id: 'pl-1', offset: { x: 300, y: 1200, z: 850 }, pose: pose(20.3, 11.2, Math.PI / 2) };
  const noOffset = { id: 'p2', equip_id: 'pl-1', pose: pose(25, 10, 0) };
  const other = { id: 'p3', equip_id: 'pl-2', pose: pose(1, 1, 0) };
  const doc = docWith({
    equipments: [placement] as OverlayDocument['equipments'],
    ports: [withOffset, noOffset, other] as OverlayDocument['ports'],
  });
  const near = (a: number, b: number) => expect(a).toBeCloseTo(b, 9);

  it('puts a port at its placement plus the offset turned by the placement', () => {
    const at0 = portSitePosition(pose(20, 10, 0), { x: 300, y: 1200, z: 850 });
    near(at0.x, 20.3);
    near(at0.y, 11.2);
    const at90 = portSitePosition(pose(20, 10, Math.PI / 2), { x: 300, y: 1200, z: 850 });
    near(at90.x, 18.8);
    near(at90.y, 10.3);
  });

  it('turns every port of the placement and keeps an offset port on the equipment, as one entry', () => {
    const command = moveEquipmentCommand(doc, 'pl-1', placement.pose, pose(20, 10, Math.PI / 2));
    const moved = applyCommand(doc, command);
    const p1 = moved.ports.find((p) => p.id === 'p1')!.pose!;
    near(p1.x, 18.8);
    near(p1.y, 10.3);
    near(p1.theta, Math.PI);
    const p2 = moved.ports.find((p) => p.id === 'p2')!.pose!;
    expect([p2.x, p2.y]).toEqual([25, 10]);
    near(p2.theta, Math.PI / 2);
    expect(moved.ports.find((p) => p.id === 'p3')!.pose).toEqual(other.pose);
    expect(revertCommand(moved, command)).toEqual(doc);
  });

  it('moves an offset port along with a plain move, and leaves the others', () => {
    const command = moveEquipmentCommand(doc, 'pl-1', placement.pose, pose(25, 10, 0));
    const moved = applyCommand(doc, command);
    const p1 = moved.ports.find((p) => p.id === 'p1')!.pose!;
    near(p1.x, 25.3);
    near(p1.theta, Math.PI / 2);
    expect(moved.ports.find((p) => p.id === 'p2')!.pose).toEqual(noOffset.pose);
  });
});
