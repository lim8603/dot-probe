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
  OverlayAnchor,
  OverlayDocument,
  OverlayEquipment,
  OverlayLink,
  OverlayNode,
  OverlayPose,
  OverlayZone,
  Vertex,
} from './overlayTypes';

export interface OverlayCollections {
  zones: OverlayZone;
  nodes: OverlayNode;
  links: OverlayLink;
  anchors: OverlayAnchor;
  equipments: OverlayEquipment;
}

export type CollectionKey = keyof OverlayCollections;

/** 포즈(위치+방향각)를 갖고 캔버스에서 끌어 옮길 수 있는 컬렉션. */
export type PosedCollectionKey = 'nodes' | 'anchors' | 'equipments';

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
  /** 점 이동/회전 — 노드는 `position`, 앵커·장비는 `pose` 키에 쓴다. */
  | { kind: 'move'; collection: PosedCollectionKey; id: string; before: OverlayPose; after: OverlayPose }
  /** 존 정점 이동/추가/삭제(Modify) — 폴리곤 전체를 전후로 보관. */
  | { kind: 'reshape-zone'; id: string; before: Vertex[]; after: Vertex[] }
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
      return replaceItem(doc, command.collection, command.id, (it) => ({ ...it, ...command.after }));
    case 'move':
      return replaceItem(doc, command.collection, command.id, (it) => ({
        ...it,
        [poseKey(command.collection)]: command.after,
      }));
    case 'reshape-zone':
      return replaceItem(doc, 'zones', command.id, (it) => ({ ...it, polygon: command.after }));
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
      return replaceItem(doc, command.collection, command.id, (it) => ({ ...it, ...command.before }));
    case 'move':
      return replaceItem(doc, command.collection, command.id, (it) => ({
        ...it,
        [poseKey(command.collection)]: command.before,
      }));
    case 'reshape-zone':
      return replaceItem(doc, 'zones', command.id, (it) => ({ ...it, polygon: command.before }));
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
 * 노드 1개를 딸린 링크와 함께 지우는 batch 명령. 링크 delete 의 index 는
 * **앞선 삭제가 반영된 문서 기준**으로 순차 계산해야 revert 가 정확한 자리로
 * 되돌린다.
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
  commands.push({
    kind: 'delete',
    collection: 'nodes',
    item: node,
    index: working.nodes.findIndex((n) => n.id === node.id),
  });
  return commands.length === 1 ? commands[0] : { kind: 'batch', commands };
}
