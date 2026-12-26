import { useCallback, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useAppDispatch } from '../app/hooks';
import { notificationEnqueued } from '../features/ui/uiSlice';
import { ApiError } from '../api/types';
import type { EveryField } from '../api/everyField';
import type { UseCrudResourceResult } from './useCrudResource';

export interface EditingMeta {
  id: string;
  etag: string | null;
  updatedAt: string;
}

type CrudLike<T, TUpsert> = Pick<
  UseCrudResourceResult<T, TUpsert>,
  'getForEdit' | 'create' | 'update' | 'remove' | 'refresh'
>;

export interface UseCrudEditDialogResult<T, TUpsert> {
  /** `closed`, `create` or `edit`. */
  dialog: 'closed' | 'create' | 'edit';
  /** Optimistic locking metadata of the row being edited (null in create mode). */
  editing: EditingMeta | null;
  conflict: boolean;
  saving: boolean;
  /** Row waiting for delete confirmation (null if none). */
  deleting: { row: T; etag: string | null } | null;
  removing: boolean;
  openCreate: () => void;
  openEdit: (id: string | number) => Promise<void>;
  openDelete: (id: string | number) => Promise<void>;
  /** The conflict banner's reload: refills the form with the latest data and ETag. */
  reloadConflicted: () => Promise<void>;
  /**
   * Creates or updates by `dialog` mode; a 412 turns into `conflict`. Resolves with the error of a
   * failed save (already toasted), for a form that also marks the field it concerns.
   */
  submit: (body: TUpsert) => Promise<unknown>;
  /** Deletes the row waiting for it. Resolves with the error of a failed delete, already toasted. */
  confirmDelete: () => Promise<unknown>;
  closeDialog: () => void;
  closeDelete: () => void;
}

/**
 * Edit and delete dialog state machine on top of `useCrudResource`.
 *
 * - Opening an edit fetches the row for fresh data and its ETag, then calls `resetForm(data)`.
 * - Saving creates or updates; a 412 turns on the conflict banner and keeps the dialog open.
 * - Opening a delete fetches the ETag; a 412 on delete shows a warning toast and reloads the list.
 * - A failed open or reload (for example a row just deleted) shows an error toast and reloads the
 *   list, so the click never goes without feedback.
 *
 * The form itself (react-hook-form + zod schema, fields) and the value-to-DTO mapping belong to
 * the view, reached through `resetForm` (`null` = reset to create-mode defaults).
 */
export function useCrudEditDialog<T extends { id: string; updated_at: string }, TUpsert>(
  crud: CrudLike<T, TUpsert>,
  /** Resets the form; `null` resets to create-mode defaults. */
  resetForm: (data: T | null) => void,
): UseCrudEditDialogResult<T, TUpsert> {
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  // The crud object is rebuilt every render, so depend only on its stable methods; otherwise the
  // callback identities would flip on every render.
  const { getForEdit, create, update, remove, refresh } = crud;
  const [dialog, setDialog] = useState<'closed' | 'create' | 'edit'>('closed');
  const [editing, setEditing] = useState<EditingMeta | null>(null);
  const [conflict, setConflict] = useState(false);
  const [saving, setSaving] = useState(false);
  const [deleting, setDeleting] = useState<{ row: T; etag: string | null } | null>(null);
  const [removing, setRemoving] = useState(false);

  const recover = useCallback(
    (error: unknown, closeDialog = false) => {
      const detail = error instanceof Error ? error.message : String(error);
      dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
      if (closeDialog) setDialog('closed');
      refresh();
    },
    [dispatch, tc, refresh],
  );

  const loadForEdit = useCallback(
    async (id: string) => {
      const { data, etag } = await getForEdit(id);
      setEditing({ id, etag, updatedAt: data.updated_at });
      resetForm(data);
      setConflict(false);
    },
    [getForEdit, resetForm],
  );

  const openCreate = useCallback(() => {
    resetForm(null);
    setConflict(false);
    setEditing(null);
    setDialog('create');
  }, [resetForm]);

  const openEdit = useCallback(
    async (id: string | number) => {
      try {
        await loadForEdit(String(id));
        setDialog('edit');
      } catch (error) {
        recover(error);
      }
    },
    [loadForEdit, recover],
  );

  const reloadConflicted = useCallback(async () => {
    if (!editing) return;
    try {
      await loadForEdit(editing.id);
    } catch (error) {
      recover(error, true);
    }
  }, [editing, loadForEdit, recover]);

  const openDelete = useCallback(
    async (id: string | number) => {
      try {
        const { data, etag } = await getForEdit(String(id));
        setDeleting({ row: data, etag });
      } catch (error) {
        recover(error);
      }
    },
    [getForEdit, recover],
  );

  const submit = useCallback(
    async (body: TUpsert) => {
      setSaving(true);
      try {
        if (dialog === 'edit' && editing) {
          // The caller's body type says whether it names every field; here it is any `TUpsert`.
          await update(editing.id, body as EveryField<TUpsert>, editing.etag);
        } else {
          await create(body);
        }
        setDialog('closed');
        return undefined;
      } catch (error) {
        if (error instanceof ApiError && error.status === 412) setConflict(true);
        // Other errors are toasted by useCrudResource; the dialog stays open.
        return error;
      } finally {
        setSaving(false);
      }
    },
    [create, update, dialog, editing],
  );

  const confirmDelete = useCallback(async () => {
    if (!deleting) return undefined;
    setRemoving(true);
    try {
      await remove(deleting.row.id, deleting.etag);
      setDeleting(null);
      return undefined;
    } catch (error) {
      if (error instanceof ApiError && error.status === 412) {
        // The row changed in the meantime: close and reload to show the latest state.
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setDeleting(null);
        refresh();
      }
      // Other failures are toasted by useCrudResource; the dialog stays open.
      return error;
    } finally {
      setRemoving(false);
    }
  }, [remove, refresh, deleting, dispatch, tc]);

  return {
    dialog,
    editing,
    conflict,
    saving,
    deleting,
    removing,
    openCreate,
    openEdit,
    openDelete,
    reloadConflicted,
    submit,
    confirmDelete,
    closeDialog: useCallback(() => setDialog('closed'), []),
    closeDelete: useCallback(() => setDeleting(null), []),
  };
}
