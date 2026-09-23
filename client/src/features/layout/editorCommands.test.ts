import { describe, expect, it } from 'vitest';
import {
  applyCommand,
  deleteEquipmentCommand,
  deleteItemsCommand,
  deleteNodeCommand,
  isIdTaken,
  nextItemId,
  nextPortLevel,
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

describe('apply/revert 대칭성', () => {
  it('add → revert 는 원문서로 돌아온다', () => {
    const doc = docWith({});
    const command: EditorCommand = { kind: 'add', collection: 'nodes', item: node('n1') };
    const applied = applyCommand(doc, command);
    expect(applied.nodes).toHaveLength(1);
    expect(revertCommand(applied, command)).toEqual(doc);
  });

  it('delete revert 는 원래 자리(index)로 되돌린다', () => {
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

  it('move 는 노드=position, 설비=pose 키에 쓴다', () => {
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

  it('노드를 지우면 그 노드를 접점으로 든 포트는 남되 접점이 풀린다 (ADR-066 Amendment 2)', () => {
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

  it('설비를 지우면 데려온 개체 포트 참조는 함께 가고, 물리 포트는 소유(equip_id)만 풀린다', () => {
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

  it('nextPortLevel 은 그 노드 스택의 다음 단을 준다', () => {
    const doc = docWith({
      ports: [
        { id: 'p1', node_id: 'n1', level: 1 },
        { id: 'p2', node_id: 'n1', level: 3 },
      ],
    });
    expect(nextPortLevel(doc, 'n1')).toBe(4);
    expect(nextPortLevel(doc, 'n-empty')).toBe(1);
  });

  it('edit 는 부분 패치를 전후로 보관한다', () => {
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

describe('deleteNodeCommand — 딸린 링크 동반 삭제', () => {
  it('노드를 지우면 그 노드를 물고 있는 링크가 전부 함께 지워진다', () => {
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

  it('undo 하면 노드·링크가 원래 순서로 복원된다 (batch 역순 revert)', () => {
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

  it('링크가 없으면 단일 delete 명령이다 (batch 아님)', () => {
    const doc = docWith({ nodes: [node('solo')] });
    const command = deleteNodeCommand(doc, doc.nodes[0]);
    expect(command.kind).toBe('delete');
  });
});

describe('renameCommand · deleteItemsCommand', () => {
  it('노드 id 를 바꾸면 링크 시작 · 도착과 포트 접점이 따라가고, 되돌리면 원문서다', () => {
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

  it('링크 id 변경은 참조가 없어 명령 하나다', () => {
    const doc = docWith({ nodes: [node('n1'), node('n2')], links: [{ id: 'l1', from: 'n1', to: 'n2' }] });
    const command = renameCommand(doc, 'links', 'l1', 'lane-1');
    expect(command.kind).toBe('rename');
    expect(applyCommand(doc, command).links[0].id).toBe('lane-1');
  });

  it('노드 둘을 함께 지우면 사이 링크는 한 번만 걷히고, 되돌리면 원문서다', () => {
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

describe('nextItemId — 종류 접두 + 일련번호', () => {
  it('빈 문서는 001 부터, 있으면 가장 큰 번호의 다음', () => {
    expect(nextItemId(EMPTY_OVERLAY, 'nodes')).toBe('N-001');
    const doc: OverlayDocument = { ...EMPTY_OVERLAY, nodes: [node('N-WH-N'), node('N-016'), node('N-003')] };
    expect(nextItemId(doc, 'nodes')).toBe('N-017');
    expect(nextItemId(EMPTY_OVERLAY, 'equipments')).toBe('EQ-001');
  });

  it('옛 UUID 는 번호에 셈하지 않는다', () => {
    const doc: OverlayDocument = { ...EMPTY_OVERLAY, nodes: [node('0f8e0c52-1d2b-4c1a-9b7a-3a5c2d1e0f00')] };
    expect(nextItemId(doc, 'nodes')).toBe('N-001');
  });
});

describe('shortId', () => {
  it('UUID 는 앞 8자, 읽히는 ID 는 그대로', () => {
    expect(shortId('0f8e0c52-1d2b-4c1a-9b7a-3a5c2d1e0f00')).toBe('0f8e0c52');
    expect(shortId('P-WH-N-1F')).toBe('P-WH-N-1F');
  });
});
