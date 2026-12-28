import type { ReactNode } from 'react';
import { Box, Button, Stack, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { fs } from '../../theme/tokens';

export interface EditToggleBarProps {
  /**
   * Pin note: non-draft solutions pinning the head and the version a save creates
   * ({@link pinNoteFor}). `null` announces an in-place save; `undefined` means the domain has
   * no note (job templates always pass `{ count: 0, next }` since every save is a new version).
   */
  pinNote?: { count: number; next: number } | null;
  /** One-line note for domains without versions, shown where `pinNote` would be. */
  note?: ReactNode;
  /** Head version, used in the in-place note; omitted for domains without versions. */
  head?: number;
  onCancel: () => void;
  onSave: () => void;
  saving?: boolean;
  /** Nothing changed, or validation blocks saving. */
  saveDisabled?: boolean;
}

/**
 * Save bar of the edit toggle, a single line at the bottom of the card.
 *
 * Cards open read-only and unlock on "Edit"; this bar shows only while editing. Its left side
 * states what the save produces (in place or v{n+1}), the one place that announces this
 * irreversible split. Callers put it in `MasterDetailShell.footer`.
 */
export default function EditToggleBar({
  pinNote,
  note: plainNote,
  head,
  onCancel,
  onSave,
  saving,
  saveDisabled,
}: EditToggleBarProps) {
  const { t } = useTranslation('common');
  const note =
    pinNote === undefined
      ? plainNote ?? null
      : pinNote === null
        ? t('editBar.inPlace', { version: head })
        : pinNote.count > 0
          ? t('editBar.pinned', { count: pinNote.count, next: pinNote.next })
          : t('editBar.always', { next: pinNote.next });
  return (
    <Stack
      direction="row"
      alignItems="center"
      spacing={1.25}
      role="toolbar"
      aria-label={t('editBar.label')}
      data-testid="edit-toggle-bar"
      sx={{ px: 2.5, py: 1.25, borderTop: 1, borderColor: 'divider', bgcolor: 'action.hover', flex: 'none' }}
    >
      {note && (
        <Typography
          noWrap
          data-testid="edit-toggle-note"
          sx={{ fontSize: fs.label, fontWeight: 600, color: pinNote ? 'warning.main' : 'text.secondary', minWidth: 0 }}
        >
          {note}
        </Typography>
      )}
      <Box sx={{ flex: 1 }} />
      <Button variant="outlined" color="inherit" onClick={onCancel} disabled={saving}>
        {t('action.cancel')}
      </Button>
      <Button variant="contained" onClick={onSave} disabled={saving || saveDisabled} data-testid="edit-toggle-save">
        {t('action.save')}
      </Button>
    </Stack>
  );
}
