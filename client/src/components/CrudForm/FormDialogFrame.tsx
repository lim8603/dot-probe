import type { FormEventHandler, ReactNode } from 'react';
import {
  Box,
  Button,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  IconButton,
  Stack,
  Tooltip,
  Typography,
} from '@mui/material';
import { Close as CloseIcon } from '../icons';
import { useTranslation } from 'react-i18next';

export interface FormDialogFrameProps {
  open: boolean;
  title: string;
  /** One line under the title: what is being changed (target, current value). */
  subtitle?: ReactNode;
  /** react-hook-form `handleSubmit(onValid)` wrapper. */
  onSubmit: FormEventHandler<HTMLFormElement>;
  onClose: () => void;
  /** In progress: submit button spinner and close locked. */
  busy?: boolean;
  /** Banner slot above the fields (conflict warning, upload failure or success, and so on). */
  banner?: ReactNode;
  /** When to dim the fields (translucent, clicks blocked). Defaults to `busy`. */
  contentDimmed?: boolean;
  /** Slot below the field stack (a progress bar and the like). */
  belowFields?: ReactNode;
  /** Footer caption on the left (edit history, permission notes and the like). */
  footerCaption?: ReactNode;
  cancelLabel?: string;
  submitLabel?: string;
  submitDisabled?: boolean;
  /** Why submit is disabled, as its tooltip (a disabled button says why). */
  submitWhy?: string;
  /** Submit color: `warning` for going ahead despite a warning, `error` for what cannot be undone. */
  submitColor?: 'primary' | 'warning' | 'error';
  /** Add dialog with only a few fields: 440 wide (form dialogs are 560). */
  narrow?: boolean;
  /** Two columns of fields: 900 wide. */
  wide?: boolean;
  children: ReactNode;
}

/**
 * Shared form dialog skeleton: header (title and close), banner slot, field area (children),
 * footer (caption, cancel, submit with spinner). Master data CRUD uses the
 * [`CrudFormDialog`](./CrudFormDialog.tsx) wrapper; forms with the same frame but a different
 * banner or wording (such as a software upload) assemble this skeleton directly.
 */
export default function FormDialogFrame({
  open,
  title,
  subtitle,
  onSubmit,
  onClose,
  busy = false,
  banner,
  contentDimmed,
  belowFields,
  footerCaption,
  cancelLabel,
  submitLabel,
  submitDisabled = false,
  submitWhy,
  submitColor = 'primary',
  narrow = false,
  wide = false,
  children,
}: FormDialogFrameProps) {
  const { t } = useTranslation('common');
  const dimmed = contentDimmed ?? busy;

  return (
    <Dialog open={open} onClose={busy ? undefined : onClose} maxWidth={narrow ? 'xs' : wide ? 'md' : 'sm'} fullWidth>
      {/* A flex column in the dialog's own, so a long form scrolls between the title and the buttons. */}
      <Box
        component="form"
        onSubmit={onSubmit}
        noValidate
        sx={{ display: 'flex', flexDirection: 'column', minHeight: 0 }}
      >
        <DialogTitle sx={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
          <span>
            <span>{title}</span>
            {subtitle && (
              <Typography variant="body2" color="text.secondary" component="span" sx={{ display: 'block' }}>
                {subtitle}
              </Typography>
            )}
          </span>
          <IconButton onClick={onClose} disabled={busy} aria-label={t('action.close')}>
            <CloseIcon fontSize="small" />
          </IconButton>
        </DialogTitle>
        <DialogContent dividers>
          {banner}
          <Stack spacing={2} sx={dimmed ? { opacity: 0.55, pointerEvents: 'none' } : undefined}>
            {children}
          </Stack>
          {belowFields}
        </DialogContent>
        <DialogActions sx={{ justifyContent: 'space-between', px: 3, py: 1.5 }}>
          <Typography variant="caption" color="text.secondary">
            {footerCaption ?? ''}
          </Typography>
          <Stack direction="row" spacing={1.25}>
            <Button onClick={onClose} disabled={busy} color="inherit" variant="outlined">
              {cancelLabel ?? t('action.cancel')}
            </Button>
            {/* A disabled button receives no pointer events, so the span carries the tooltip. */}
            <Tooltip placement="top" title={submitDisabled && submitWhy ? submitWhy : ''}>
              <span>
                <Button
                  type="submit"
                  variant="contained"
                  color={submitColor}
                  disabled={busy || submitDisabled}
                  startIcon={busy ? <CircularProgress size={14} color="inherit" /> : undefined}
                >
                  {submitLabel ?? (busy ? t('crud.saving') : t('action.save'))}
                </Button>
              </span>
            </Tooltip>
          </Stack>
        </DialogActions>
      </Box>
    </Dialog>
  );
}
