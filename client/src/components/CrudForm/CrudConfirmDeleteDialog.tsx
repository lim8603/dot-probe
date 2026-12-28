import { useState } from 'react';
import ConfirmDeleteDialog, { type ConfirmDeleteDialogProps } from './ConfirmDeleteDialog';
import type { UseCrudEditDialogResult } from '../../hooks/useCrudEditDialog';

export interface CrudConfirmDeleteDialogProps<
  T extends { id: string; updated_at: string },
  TUpsert,
> {
  /** Result of `useCrudEditDialog`; the delete confirmation wiring is delegated to it wholesale. */
  edit: UseCrudEditDialogResult<T, TUpsert>;
  /**
   * Target name for the confirmation text. Defaults to `row.name`; instance-like rows pass a
   * serial number or similar.
   */
  targetName?: (row: T) => string;
  /** Words of a row whose delete means something else to a person; delete's own by default. */
  words?: (row: T) => Pick<ConfirmDeleteDialogProps, 'title' | 'message' | 'caption' | 'confirmLabel'> | undefined;
  /** Called when the delete failed, with why; a view that can say what to do about it does so here. */
  onRefused?: (row: T, error: unknown) => void;
}

/**
 * Standard wiring between `useCrudEditDialog` and `ConfirmDeleteDialog`. A custom delete flow
 * not built on `edit` uses `ConfirmDeleteDialog` directly.
 */
export default function CrudConfirmDeleteDialog<
  T extends { id: string; updated_at: string },
  TUpsert,
>({ edit, targetName, words, onRefused }: CrudConfirmDeleteDialogProps<T, TUpsert>) {
  const row = edit.deleting?.row;
  // The row is let go the moment the dialog closes, while it is still fading out; the last one keeps
  // the words from changing meanwhile.
  const [shown, setShown] = useState(row);
  if (row && row !== shown) setShown(row);
  const name = shown
    ? (targetName?.(shown) ?? (shown as { name?: string }).name ?? '')
    : '';

  const confirm = async () => {
    const error = await edit.confirmDelete();
    if (row && error !== undefined) onRefused?.(row, error);
  };

  return (
    <ConfirmDeleteDialog
      open={edit.deleting !== null}
      targetName={name}
      onConfirm={() => void confirm()}
      onClose={edit.closeDelete}
      deleting={edit.removing}
      {...(shown && words?.(shown))}
    />
  );
}
