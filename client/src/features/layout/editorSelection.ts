/** 편집기 선택 — 캔버스와 카드가 같은 뜻으로 읽는다. */
export type SelectionKind = 'zone' | 'node' | 'link' | 'port' | 'equipment';

export interface EditorSelection {
  kind: SelectionKind;
  /** 주 선택 — 카드가 하나만 들 때의 그것. 여럿이면 마지막에 누른 것. */
  id: string;
  /**
   * 같은 종류를 여럿 골랐을 때의 전부(`id` 포함 · 디자인 4차 M16). 없으면 하나다. 캔버스는
   * 이 목록으로 강조하고, 카드는 공통 값만 든다.
   */
  ids?: string[];
}

/** 이 선택이 그 대상을 드는가 — 여럿이면 목록, 아니면 주 선택 하나. */
export function selectionHas(selection: EditorSelection | null, kind: SelectionKind, id: string): boolean {
  if (!selection || selection.kind !== kind) return false;
  return selection.ids ? selection.ids.includes(id) : selection.id === id;
}

