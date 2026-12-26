import ConfirmDeleteDialog from './ConfirmDeleteDialog';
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
  /** What deleting this row brings about beyond the row itself, if anything. */
  warning?: (row: T) => string | undefined;
}

/**
 * Standard wiring between `useCrudEditDialog` and `ConfirmDeleteDialog`. A custom delete flow
 * not built on `edit` uses `ConfirmDeleteDialog` directly.
 */
export default function CrudConfirmDeleteDialog<
  T extends { id: string; updated_at: string },
  TUpsert,
>({ edit, targetName, warning }: CrudConfirmDeleteDialogProps<T, TUpsert>) {
  const row = edit.deleting?.row;
  const name = row
    ? (targetName?.(row) ?? (row as { name?: string }).name ?? '')
    : '';

  return (
    <ConfirmDeleteDialog
      open={edit.deleting !== null}
      targetName={name}
      onConfirm={() => void edit.confirmDelete()}
      onClose={edit.closeDelete}
      deleting={edit.removing}
      warning={row ? warning?.(row) : undefined}
    />
  );
}
