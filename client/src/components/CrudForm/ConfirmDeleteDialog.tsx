import {
  Alert,
  Button,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Typography,
} from '@mui/material';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

export interface ConfirmDeleteDialogProps {
  open: boolean;
  /** Display name of the row to delete; it goes into the confirmation text as-is. */
  targetName: string;
  onConfirm: () => void;
  onClose: () => void;
  deleting?: boolean;
  /** Title, text, caption and confirm label for another irreversible action; delete's by default. */
  title?: string;
  message?: string;
  caption?: string;
  confirmLabel?: string;
  /** What deleting this row brings about beyond the row itself; shown in the caption's place. */
  warning?: string;
}

/**
 * Delete confirmation dialog. A caption warns that the server may refuse for referential
 * integrity (409/422). Another irreversible action reuses it with its own wording.
 */
export default function ConfirmDeleteDialog({
  open,
  targetName,
  onConfirm,
  onClose,
  deleting = false,
  title,
  message,
  caption,
  confirmLabel,
  warning,
}: ConfirmDeleteDialogProps) {
  const { t } = useTranslation('common');

  // Callers clear the target row the moment they close, while the Dialog is still fading out.
  // Keeping the last name and warning stops the text changing during the close animation.
  const [shownName, setShownName] = useState(targetName);
  if (targetName && targetName !== shownName) {
    setShownName(targetName);
  }
  const [shownWarning, setShownWarning] = useState(warning);
  if (open && warning !== shownWarning) {
    setShownWarning(warning);
  }

  return (
    <Dialog open={open} onClose={deleting ? undefined : onClose} maxWidth="xs" fullWidth>
      <DialogTitle>{title ?? t('crud.deleteTitle')}</DialogTitle>
      <DialogContent>
        <Typography variant="body2">{message ?? t('crud.deleteMessage', { name: shownName })}</Typography>
        {shownWarning ? (
          <Alert severity="warning" sx={{ mt: 1.5 }}>
            {shownWarning}
          </Alert>
        ) : (
          <Typography variant="caption" color="text.secondary" sx={{ mt: 1, display: 'block' }}>
            {caption ?? t('crud.deleteCaption')}
          </Typography>
        )}
      </DialogContent>
      <DialogActions sx={{ px: 3, pb: 2 }}>
        <Button onClick={onClose} disabled={deleting} color="inherit" variant="outlined">
          {t('action.cancel')}
        </Button>
        <Button
          onClick={onConfirm}
          color="error"
          variant="contained"
          disabled={deleting}
          startIcon={deleting ? <CircularProgress size={14} color="inherit" /> : undefined}
        >
          {confirmLabel ?? t('action.delete')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
