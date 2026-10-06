import type { FormEventHandler, ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import CrudFormDialog from './CrudFormDialog';
import { formatDateTime } from '../../lib/dateFormat';
import type { UseCrudEditDialogResult } from '../../hooks/useCrudEditDialog';

export interface CrudEditFormDialogProps<
  T extends { id: string; updated_at: string },
  TUpsert,
> {
  /** Result of `useCrudEditDialog`; the dialog state wiring is delegated to it wholesale. */
  edit: UseCrudEditDialogResult<T, TUpsert>;
  createTitle: string;
  editTitle: string;
  /** react-hook-form `handleSubmit(onValid)` wrapper. */
  onSubmit: FormEventHandler<HTMLFormElement>;
  /** Short add dialog, 440 wide. */
  narrow?: boolean;
  /** Why submit is off now; shown in the footer. */
  blockedReason?: string;
  /**
   * A request of the view's own is on its way (not `edit.submit`): the dialog locks as while
   * saving, so it cannot be closed and a late answer cannot land on the next form.
   */
  busy?: boolean;
  children: ReactNode;
}

/**
 * Standard wiring between `useCrudEditDialog` and `CrudFormDialog`.
 *
 * Takes the open / title / saving / conflict / onReload / footerCaption props from one `edit`
 * object. The last-edited caption uses the shared `crud.lastEdited` key. Form fields (children)
 * and react-hook-form / zod stay with the view.
 */
export default function CrudEditFormDialog<
  T extends { id: string; updated_at: string },
  TUpsert,
>({
  edit,
  createTitle,
  editTitle,
  onSubmit,
  narrow,
  blockedReason,
  busy = false,
  children,
}: CrudEditFormDialogProps<T, TUpsert>) {
  const { t } = useTranslation('common');

  return (
    <CrudFormDialog
      open={edit.dialog !== 'closed'}
      title={edit.dialog === 'edit' ? editTitle : createTitle}
      onSubmit={onSubmit}
      onClose={edit.closeDialog}
      narrow={narrow}
      // An add dialog submits with the same word as the button that opened it, "Add"; edit says "Save".
      submitLabel={edit.dialog === 'create' ? t('action.add') : undefined}
      saving={edit.saving || busy}
      conflict={edit.conflict}
      blockedReason={blockedReason}
      onReload={() => void edit.reloadConflicted()}
      footerCaption={
        edit.dialog === 'edit' && edit.editing
          ? t('crud.lastEdited', {
              when: formatDateTime(edit.editing.updatedAt),
            })
          : undefined
      }
    >
      {children}
    </CrudFormDialog>
  );
}
