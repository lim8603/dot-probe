/**
 * 편집 명령 (ui_spec §4 "Undo/Redo 구현 방침").
 *
 * 스펙이 **상태 스냅샷 방식을 명시적으로 기각**한다 — 오버레이 전체를 복제하면
 * 대형 레이아웃에서 100단계 이력이 그대로 메모리 부담이 되기 때문. 그래서 각
 * 명령은 **바뀐 것만** 들고 있고, `apply`/`revert` 가 그 델타를 문서에 더하거나
 * 뺀다. 사용자 동작 1회 = 명령 1건(정점 드래그는 놓는 시점에 1건).
 */
import type { OverlayDocument, OverlayZone, Vertex, ZoneTaxonomy } from './overlayTypes';

export type EditorCommand =
  /** 존 그리기 완료. revert 는 같은 id 를 제거한다. */
  | { kind: 'add-zone'; zone: OverlayZone }
  /** 존 삭제. 되돌릴 때 **원래 자리**로 돌아가야 목록 순서가 흔들리지 않는다. */
  | { kind: 'delete-zone'; zone: OverlayZone; index: number }
  /** 속성 편집(이름·분류). 양쪽 값을 다 들고 있어야 revert 가 가능하다. */
  | {
      kind: 'edit-zone';
      id: string;
      before: { name: string; taxonomy: ZoneTaxonomy };
      after: { name: string; taxonomy: ZoneTaxonomy };
    }
  /** 정점 이동/추가/삭제(Modify) — 폴리곤 전체를 전후로 보관. */
  | { kind: 'reshape-zone'; id: string; before: Vertex[]; after: Vertex[] };

function replaceZone(
  doc: OverlayDocument,
  id: string,
  update: (zone: OverlayZone) => OverlayZone,
): OverlayDocument {
  return { ...doc, zones: doc.zones.map((z) => (z.id === id ? update(z) : z)) };
}

export function applyCommand(doc: OverlayDocument, command: EditorCommand): OverlayDocument {
  switch (command.kind) {
    case 'add-zone':
      return { ...doc, zones: [...doc.zones, command.zone] };
    case 'delete-zone':
      return { ...doc, zones: doc.zones.filter((z) => z.id !== command.zone.id) };
    case 'edit-zone':
      return replaceZone(doc, command.id, (z) => ({ ...z, ...command.after }));
    case 'reshape-zone':
      return replaceZone(doc, command.id, (z) => ({ ...z, polygon: command.after }));
  }
}

export function revertCommand(doc: OverlayDocument, command: EditorCommand): OverlayDocument {
  switch (command.kind) {
    case 'add-zone':
      return { ...doc, zones: doc.zones.filter((z) => z.id !== command.zone.id) };
    case 'delete-zone': {
      const zones = [...doc.zones];
      zones.splice(Math.min(command.index, zones.length), 0, command.zone);
      return { ...doc, zones };
    }
    case 'edit-zone':
      return replaceZone(doc, command.id, (z) => ({ ...z, ...command.before }));
    case 'reshape-zone':
      return replaceZone(doc, command.id, (z) => ({ ...z, polygon: command.before }));
  }
}

/**
 * 되돌리기 후 캔버스 피처를 다시 만들어야 하는 명령인지. 정점 이동은 OL 이
 * 이미 피처를 직접 바꿔놨으므로 되돌릴 때는 반드시 다시 그려야 하고, 속성
 * 편집은 스타일만 바뀌면 된다.
 */
export function affectsGeometry(command: EditorCommand): boolean {
  return command.kind !== 'edit-zone';
}
