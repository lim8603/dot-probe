/** Editor selection, read with the same meaning by the canvas and the property cards. */
export type SelectionKind = 'zone' | 'node' | 'link' | 'port' | 'equipment';

export interface EditorSelection {
  kind: SelectionKind;
  /** Primary selection: the item a single-item card shows. With several, the one clicked last. */
  id: string;
  /**
   * Every selected item of the same kind, `id` included; absent for a single selection. The canvas
   * highlights this list and the card shows only the values they share.
   */
  ids?: string[];
}

/** Whether the selection holds that item: the list when several are selected, else the primary one. */
export function selectionHas(selection: EditorSelection | null, kind: SelectionKind, id: string): boolean {
  if (!selection || selection.kind !== kind) return false;
  return selection.ids ? selection.ids.includes(id) : selection.id === id;
}
