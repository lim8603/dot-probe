import type { FormEventHandler, ReactNode } from 'react';
import { Alert, Button, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import FormDialogFrame from './FormDialogFrame';

export interface CrudFormDialogProps {
  open: boolean;
  /** Mode-specific title, completed by the caller through i18n. */
  title: string;
  /** react-hook-form `handleSubmit(onValid)` wrapper. */
  onSubmit: FormEventHandler<HTMLFormElement>;
  onClose: () => void;
  /** Saving: button spinner and disabled form. */
  saving?: boolean;
  /** Optimistic locking conflict (412): shows the warning banner and disables submit. */
  conflict?: boolean;
  /** The conflict banner's "reload latest" action. */
  onReload?: () => void;
  /** Footer caption on the left in edit mode (for example the last-edited time). */
  footerCaption?: string;
  /** Short add dialog, 440 wide. */
  narrow?: boolean;
  /** Submit button label; empty means "Save" (while saving it is always "Saving…"). */
  submitLabel?: string;
  /** Why submit is off now; shown in the footer in place of the caption. */
  blockedReason?: string;
  children: ReactNode;
}

/**
 * Create/edit dialog frame for master data.
 *
 * [`FormDialogFrame`](./FormDialogFrame.tsx) provides the skeleton (header, banner, fields,
 * footer); this adds only the CRUD parts, the 412 conflict banner and the save/cancel wording.
 * react-hook-form + zod belong to the caller. Delete confirmation is the separate
 * [`ConfirmDeleteDialog`](./ConfirmDeleteDialog.tsx).
 */
export default function CrudFormDialog({
  open,
  title,
  onSubmit,
  onClose,
  saving = false,
  conflict = false,
  onReload,
  footerCaption,
  narrow,
  submitLabel,
  blockedReason,
  children,
}: CrudFormDialogProps) {
  const { t } = useTranslation('common');

  return (
    <FormDialogFrame
      open={open}
      title={title}
      onSubmit={onSubmit}
      onClose={onClose}
      busy={saving}
      submitDisabled={conflict || !!blockedReason}
      footerCaption={blockedReason ?? footerCaption}
      narrow={narrow}
      submitLabel={saving ? undefined : submitLabel}
      banner={
        conflict && (
          <Alert
            severity="warning"
            sx={{ mb: 2 }}
            action={
              onReload && (
                <Button color="inherit" onClick={onReload}>
                  {t('crud.conflictReload')}
                </Button>
              )
            }
          >
            <Typography variant="body2" fontWeight={600}>
              {t('crud.conflictTitle')}
            </Typography>
            <Typography variant="caption">{t('crud.conflictCaption')}</Typography>
          </Alert>
        )
      }
    >
      {children}
    </FormDialogFrame>
  );
}
