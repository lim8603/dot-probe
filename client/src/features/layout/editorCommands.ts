/**
 * 편집 명령 (ui_spec §4 "Undo/Redo 구현 방침").
 *
 * 스펙이 **상태 스냅샷 방식을 명시적으로 기각**한다 — 오버레이 전체를 복제하면
 * 대형 레이아웃에서 100단계 이력이 그대로 메모리 부담이 되기 때문. 그래서 각
 * 명령은 **바뀐 것만** 들고 있고, `apply`/`revert` 가 그 델타를 문서에 더하거나
 * 뺀다. 사용자 동작 1회 = 명령 1건(정점 드래그는 놓는 시점에 1건).
 *
 * 059B 스트림 A 부터 컬렉션이 5종이라 명령을 컬렉션 제네릭으로 일반화했다.
 * 노드 삭제처럼 여러 델타가 한 동작인 경우(딸린 링크 동반 삭제)는 `batch` 로
 * 묶는다 — 사용자 관점 1동작 = 이력 1건이라는 규칙을 지키기 위해서.
 */
import type {
  OverlayDocument,
  OverlayEquipment,
  OverlayLink,
  OverlayNode,
  OverlayPort,
  OverlayPose,
  OverlayZone,
  Vertex,
} from './overlayTypes';
import { isUnitPort } from './overlayTypes';

export interface OverlayCollections {
  zones: OverlayZone;
  nodes: OverlayNode;
  links: OverlayLink;
  ports: OverlayPort;
  equipments: OverlayEquipment;
}

export type CollectionKey = keyof OverlayCollections;

/**
 * 포즈(위치+방향각)를 갖고 캔버스에서 끌어 옮길 수 있는 컬렉션.
 *
 * **포트는 여기 없다** — 포트의 자리는 접점 노드가 정하므로 따로 끌어 옮길 것이
 * 없고, 다단 랙처럼 한 노드에 여럿이 쌓이면 서로 다른 좌표 자체가 존재하지
 * 않는다(Master #132). 포트를 옮기는 일은 **접점 노드를 바꾸는 편집**이다.
 */
export type PosedCollectionKey = 'nodes' | 'equipments';

type AddCommand = {
  [K in CollectionKey]: { kind: 'add'; collection: K; item: OverlayCollections[K] };
}[CollectionKey];

/** 되돌릴 때 **원래 자리**로 돌아가야 목록 순서가 흔들리지 않는다 → index 보관. */
type DeleteCommand = {
  [K in CollectionKey]: { kind: 'delete'; collection: K; item: OverlayCollections[K]; index: number };
}[CollectionKey];

/** 속성 편집(기하 외). 양쪽 값을 다 들고 있어야 revert 가 가능하다. */
type EditCommand = {
  [K in CollectionKey]: {
    kind: 'edit';
    collection: K;
    id: string;
    before: Partial<OverlayCollections[K]>;
    after: Partial<OverlayCollections[K]>;
  };
}[CollectionKey];

export type EditorCommand =
  | AddCommand
  | DeleteCommand
  | EditCommand
  /** 점 이동/회전 — 노드는 `position`, 설비는 `pose` 키에 쓴다. */
  | { kind: 'move'; collection: PosedCollectionKey; id: string; before: OverlayPose; after: OverlayPose }
  /** 존 정점 이동/추가/삭제(Modify) — 폴리곤 전체를 전후로 보관. */
  | { kind: 'reshape-zone'; id: string; before: Vertex[]; after: Vertex[] }
  /**
   * id 변경 — `edit` 는 id 로 대상을 찾으므로 id 자체는 따로 든다. 노드 id 를 가리키는
   * 참조(링크 시작 · 도착 · 포트 접점)는 `renameCommand` 가 batch 로 함께 고친다.
   */
  | { kind: 'rename'; collection: CollectionKey; from: string; to: string }
  /** 사용자 1동작 = 여러 델타 (예: 노드 삭제 + 딸린 링크 삭제). 역순으로 되돌린다. */
  | { kind: 'batch'; commands: EditorCommand[] };

type Item = OverlayCollections[CollectionKey];

function withCollection(
  doc: OverlayDocument,
  key: CollectionKey,
  update: (items: Item[]) => Item[],
): OverlayDocument {
  // 컬렉션별 타입은 명령 생성 시점에 맞춰졌다 — 여기서는 배열 연산만 한다.
  return { ...doc, [key]: update(doc[key] as Item[]) };
}

function replaceItem(
  doc: OverlayDocument,
  key: CollectionKey,
  id: string,
  update: (item: Item) => Item,
): OverlayDocument {
  return withCollection(doc, key, (items) => items.map((it) => (it.id === id ? update(it) : it)));
}

function poseKey(collection: PosedCollectionKey): 'position' | 'pose' {
  return collection === 'nodes' ? 'position' : 'pose';
}

export function applyCommand(doc: OverlayDocument, command: EditorCommand): OverlayDocument {
  switch (command.kind) {
    case 'add':
      return withCollection(doc, command.collection, (items) => [...items, command.item]);
    case 'delete':
      return withCollection(doc, command.collection, (items) =>
        items.filter((it) => it.id !== command.item.id),
      );
    case 'edit':
      // collection 과 after 의 상관은 명령 생성 시점에 맞춰졌으나(EditCommand),
      // 여기선 유니온이라 TS 가 그 짝을 잃는다(link·port 가 둘 다 `direction` 을
      // 가진 뒤로 병합 타입이 섞인다) — withCollection 과 같은 관용구로 되돌린다.
      return replaceItem(doc, command.collection, command.id, (it) => ({ ...it, ...command.after }) as Item);
    case 'move':
      return replaceItem(doc, command.collection, command.id, (it) => ({
        ...it,
        [poseKey(command.collection)]: command.after,
      }));
    case 'reshape-zone':
      return replaceItem(doc, 'zones', command.id, (it) => ({ ...it, polygon: command.after }));
    case 'rename':
      return replaceItem(doc, command.collection, command.from, (it) => ({ ...it, id: command.to }));
    case 'batch':
      return command.commands.reduce(applyCommand, doc);
  }
}

export function revertCommand(doc: OverlayDocument, command: EditorCommand): OverlayDocument {
  switch (command.kind) {
    case 'add':
      return withCollection(doc, command.collection, (items) =>
        items.filter((it) => it.id !== command.item.id),
      );
    case 'delete':
      return withCollection(doc, command.collection, (items) => {
        const next = [...items];
        next.splice(Math.min(command.index, next.length), 0, command.item);
        return next;
      });
    case 'edit':
      return replaceItem(doc, command.collection, command.id, (it) => ({ ...it, ...command.before }) as Item);
    case 'move':
      return replaceItem(doc, command.collection, command.id, (it) => ({
        ...it,
        [poseKey(command.collection)]: command.before,
      }));
    case 'reshape-zone':
      return replaceItem(doc, 'zones', command.id, (it) => ({ ...it, polygon: command.before }));
    case 'rename':
      return replaceItem(doc, command.collection, command.to, (it) => ({ ...it, id: command.from }));
    case 'batch':
      return [...command.commands].reverse().reduce(revertCommand, doc);
  }
}

/**
 * 되돌리기 후 캔버스 피처를 다시 만들어야 하는 명령인지. 정점/점 이동은 OL 이
 * 이미 피처를 직접 바꿔놨으므로 되돌릴 때는 반드시 다시 그려야 하고, 속성
 * 편집은 스타일만 바뀌면 된다. (링크 선은 문서에서 매번 파생되므로 여기와
 * 무관하게 갱신된다 — LayoutCanvas 참조.)
 */
export function affectsGeometry(command: EditorCommand): boolean {
  if (command.kind === 'batch') return command.commands.some(affectsGeometry);
  return command.kind !== 'edit';
}

/**
 * 노드 1개를 **딸린 링크**와 함께 지우고, 그 노드를 접점으로 든 **포트의 접점을 푸는**
 * batch 명령. delete 의 index 는 **앞선 삭제가 반영된 문서 기준**으로 순차 계산해야
 * revert 가 정확한 자리로 되돌린다.
 *
 * 포트를 지우지 않는 이유(ADR-066 Amendment 2): 포트는 개체(또는 현장)의 것이고 노드는
 * 그 포트를 다루려고 서는 자리일 뿐이다. 노드가 없어지면 포트는 접점 없는 상태(트레이)로
 * 남고, 켜진 채 접점이 없으면 승격 게이트가 거른다. 링크는 두 노드 사이의 것이라 함께 간다.
 */
export function deleteNodeCommand(doc: OverlayDocument, node: OverlayNode): EditorCommand {
  const commands: EditorCommand[] = [];
  let working = doc;
  for (;;) {
    const idx = working.links.findIndex((l) => l.from === node.id || l.to === node.id);
    if (idx < 0) break;
    const command: EditorCommand = {
      kind: 'delete',
      collection: 'links',
      item: working.links[idx],
      index: idx,
    };
    commands.push(command);
    working = applyCommand(working, command);
  }
  for (const port of working.ports) {
    if (port.node_id === node.id) {
      const command: EditorCommand = {
        kind: 'edit',
        collection: 'ports',
        id: port.id,
        before: { node_id: node.id },
        after: { node_id: undefined },
      };
      commands.push(command);
      working = applyCommand(working, command);
    }
  }
  commands.push({
    kind: 'delete',
    collection: 'nodes',
    item: node,
    index: working.nodes.findIndex((n) => n.id === node.id),
  });
  return commands.length === 1 ? commands[0] : { kind: 'batch', commands };
}

/**
 * 설비 배치 1개를 지우는 명령. 그 배치가 데려온 **개체 포트 참조는 함께 지우고**(배치가
 * 없으면 참조도 없다 — 개체의 포트 자체는 기준정보에 그대로 있다), 그 배치를 소유자로
 * 가리키던 **물리 포트는 소유(equip_id)만 푼다**.
 *
 * 물리 포트의 소유를 푸는 이유: 포트는 접점 노드에 종속되므로 설비가 없어져도 물리적으로는
 * 존속하되, 삭제된 설비 배치를 가리키는 `equip_id` 가 남으면 서버가 저장을 422 로 막아
 * 편집기 저장이 차단된다(ADR-060 Slice 2). revert 시에는 설비 배치와 함께 포트의 소유권 ·
 * 참조 포트가 원래 자리로 복원된다.
 */
export function deleteEquipmentCommand(
  doc: OverlayDocument,
  equipment: OverlayEquipment,
): EditorCommand {
  const commands: EditorCommand[] = [];
  let working = doc;

  for (;;) {
    const idx = working.ports.findIndex((p) => p.equip_id === equipment.id && isUnitPort(p));
    if (idx < 0) break;
    const command: EditorCommand = {
      kind: 'delete',
      collection: 'ports',
      item: working.ports[idx],
      index: idx,
    };
    commands.push(command);
    working = applyCommand(working, command);
  }
  for (const port of working.ports) {
    if (port.equip_id === equipment.id) {
      const command: EditorCommand = {
        kind: 'edit',
        collection: 'ports',
        id: port.id,
        before: { equip_id: equipment.id },
        after: { equip_id: undefined },
      };
      commands.push(command);
      working = applyCommand(working, command);
    }
  }

  commands.push({
    kind: 'delete',
    collection: 'equipments',
    item: equipment,
    index: working.equipments.findIndex((e) => e.id === equipment.id),
  });

  return commands.length === 1 ? commands[0] : { kind: 'batch', commands };
}

export type LinkEnd = 'from' | 'to';

/** 링크의 한 끝만 고치는 델타 — 계산 키로 쓰면 TS 가 `Partial<OverlayLink>` 와의 짝을 잃는다. */
export function linkEndPatch(end: LinkEnd, nodeId: string): Partial<OverlayLink> {
  return end === 'from' ? { from: nodeId } : { to: nodeId };
}

/** 그 컬렉션에 이미 있는 id 인가 — id 변경의 중복 판정(중복 id 는 그 칸의 오류로 그린다). */
export function isIdTaken(doc: OverlayDocument, collection: CollectionKey, id: string): boolean {
  return (doc[collection] as { id: string }[]).some((it) => it.id === id);
}

/**
 * id 를 바꾸는 batch — 노드 id 는 링크(시작 · 도착)와 포트(접점)가 가리키므로 그 참조를 함께
 * 고친다(디자인 4차 M16 「id 편집이 참조를 함께 고침」). 링크 · 영역 id 는 가리키는 것이 없다.
 * 호출부가 `isIdTaken` 으로 중복을 먼저 거른다 — 같은 id 가 둘이면 `edit` 가 둘 다 맞춘다.
 */
export function renameCommand(
  doc: OverlayDocument,
  collection: CollectionKey,
  from: string,
  to: string,
): EditorCommand {
  const commands: EditorCommand[] = [{ kind: 'rename', collection, from, to }];
  if (collection === 'nodes') {
    for (const link of doc.links) {
      if (link.from !== from && link.to !== from) continue;
      commands.push({
        kind: 'edit',
        collection: 'links',
        id: link.id,
        before: { from: link.from, to: link.to },
        after: { from: link.from === from ? to : link.from, to: link.to === from ? to : link.to },
      });
    }
    for (const port of doc.ports) {
      if (port.node_id !== from) continue;
      commands.push({
        kind: 'edit',
        collection: 'ports',
        id: port.id,
        before: { node_id: from },
        after: { node_id: to },
      });
    }
  }
  return commands.length === 1 ? commands[0] : { kind: 'batch', commands };
}

/**
 * 고른 것 전부를 지우는 명령 — 여럿이면 batch 하나(사용자 1동작 = 이력 1건). 노드 · 설비는
 * 딸린 것을 함께 걷는 전용 명령을 쓰고, 앞선 삭제가 반영된 문서에서 다음 것을 찾는다(노드 둘을
 * 잇는 링크는 첫 노드에서 이미 사라졌다). 문서에 없는 id 는 건너뛴다.
 */
export function deleteItemsCommand(
  doc: OverlayDocument,
  collection: CollectionKey,
  ids: readonly string[],
): EditorCommand | null {
  const commands: EditorCommand[] = [];
  let working = doc;
  for (const id of ids) {
    const items = working[collection] as Item[];
    const index = items.findIndex((it) => it.id === id);
    if (index < 0) continue;
    const item = items[index];
    const command: EditorCommand =
      collection === 'nodes'
        ? deleteNodeCommand(working, item as OverlayNode)
        : collection === 'equipments'
          ? deleteEquipmentCommand(working, item as OverlayEquipment)
          : // 컬렉션과 항목 타입은 위에서 맞다 — 유니언 좁히기용 캐스트.
            ({ kind: 'delete', collection, item, index } as EditorCommand);
    commands.push(command);
    working = applyCommand(working, command);
  }
  if (commands.length === 0) return null;
  return commands.length === 1 ? commands[0] : { kind: 'batch', commands };
}

/** 다음 단 번호 — 그 노드에 이미 있는 포트 중 최대 단의 다음. */
export function nextPortLevel(doc: OverlayDocument, nodeId: string): number {
  const levels = doc.ports.filter((p) => p.node_id === nodeId).map((p) => p.level ?? 0);
  return levels.length === 0 ? 1 : Math.max(...levels) + 1;
}

/** `nodeId` 위의 포트들, 낮은 단 먼저 (단 없는 것은 뒤로). */
export function portsOnNode(doc: OverlayDocument, nodeId: string): OverlayPort[] {
  return doc.ports
    .filter((p) => p.node_id === nodeId)
    .sort((a, b) => (a.level ?? Infinity) - (b.level ?? Infinity));
}


/** 새 개체 ID 의 종류 접두 — 데모 월드 규칙(`N-WH-N` · `L-RING-1` · `Z-WORK-A` · `P-SHIP` · `EQ-CH1`)을 따른다. */
const ID_PREFIX: Record<CollectionKey, string> = {
  zones: 'Z',
  nodes: 'N',
  links: 'L',
  ports: 'P',
  equipments: 'EQ',
};

/**
 * 새로 놓는 것의 ID — 종류 접두 + 세 자리 일련번호(`N-017`). 문서 안의 같은 모양 ID 중 가장 큰 번호의
 * 다음이라 지운 번호를 다시 쓰지 않고, 손으로 붙인 ID 와 겹치면 건너뛴다.
 */
export function nextItemId(doc: OverlayDocument, collection: CollectionKey): string {
  const prefix = ID_PREFIX[collection];
  const pattern = new RegExp(`^${prefix}-([0-9]+)$`);
  const items = doc[collection] as { id: string }[];
  let n = items.reduce((max, it) => Math.max(max, Number(pattern.exec(it.id)?.[1] ?? 0)), 0) + 1;
  const id = (k: number) => `${prefix}-${String(k).padStart(3, '0')}`;
  while (isIdTaken(doc, collection, id(n))) n += 1;
  return id(n);
}

/** 화면에 쓸 짧은 ID — 옛 UUID 는 앞 8자, 읽히는 ID 는 그대로. */
export function shortId(id: string): string {
  return /^[0-9a-f]{8}-[0-9a-f]{4}-/i.test(id) ? id.slice(0, 8) : id;
}
