import { useState, type ReactNode } from 'react';
import {
  Box,
  Button,
  Chip,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  Typography,
} from '@mui/material';
import { Edit as EditIcon, Restore as RestoreIcon } from '../icons';
import RowIconButton from '../CrudTable/RowIconButton';
import { useTranslation } from 'react-i18next';
import { originLabel, type VersionOrigin, type VersionRow } from './versionRows';
import { fs } from '../../theme/tokens';
import { formatDateTime } from '../../lib/dateFormat';

export interface VersionTabProps {
  /** Newest first ({@link sortNewestFirst}); the first row is the current version. `null` while loading. */
  rows: VersionRow[] | null;
  error?: string | null;
  /** Accessible name of the table, chosen by the domain. */
  label: string;
  /** Whether to offer restore; the caller checks permission and that the item is not a system template. */
  canRestore: boolean;
  /**
   * What a restore produces, stated as-is by the dialog. Protocols and work instructions stay
   * in place (`bump: false`) unless pinned, then become `v{next}`; backgrounds and job
   * templates always bump. The server decides; the UI only announces.
   */
  restoreOutcome: { bump: true; next: number } | { bump: false; head: number };
  /** Runs the restore. The caller shows failure toasts; the dialog closes on success. */
  onRestore: (row: VersionRow) => Promise<void>;
  /** Why the server would refuse to restore a version, shown on its disabled icon; `null` where it would not. */
  restoreBlocked?: (row: VersionRow) => string | null;
  /**
   * Row "edit" action, for domains with an editor that starts from a version (backgrounds).
   * When `blocked` returns a reason, the icon is disabled with that reason as tooltip.
   */
  rowEdit?: { onEdit: (row: VersionRow) => void; blocked?: (row: VersionRow) => string | null };
}

/**
 * Version tab for every versioned master-data domain.
 *
 * Columns: version, published at, published by, origin, references. The first row carries a
 * "current" chip; older rows offer a confirm-only restore. Restoring makes the old content
 * the head with origin "restored from v{n}"; old rows are never deleted. See ADR-065.
 */
export default function VersionTab({
  rows,
  error,
  label,
  canRestore,
  restoreOutcome,
  onRestore,
  restoreBlocked,
  rowEdit,
}: VersionTabProps) {
  const { t } = useTranslation('common');
  const [target, setTarget] = useState<VersionRow | null>(null);
  const [busy, setBusy] = useState(false);

  const originText = (origin: VersionOrigin) => originLabel(origin, t);

  const restore = async () => {
    if (!target) return;
    setBusy(true);
    try {
      await onRestore(target);
      setTarget(null);
    } catch {
      // Failures are toasted by the caller; the dialog stays open for a retry.
    } finally {
      setBusy(false);
    }
  };

  let body: ReactNode;
  if (error) {
    body = (
      <Typography variant="body2" color="error">
        {t('versions.error', { detail: error })}
      </Typography>
    );
  } else if (rows === null) {
    body = (
      <Typography variant="body2" color="text.secondary">
        {t('versions.loading')}
      </Typography>
    );
  } else if (rows.length === 0) {
    body = (
      <Typography variant="body2" color="probe.textFaint">
        {t('versions.empty')}
      </Typography>
    );
  } else {
    body = (
      // Six columns must fit the ~560px card on one line: cells never wrap, the table scrolls sideways.
      <Box sx={{ overflowX: 'auto' }}>
      <Table aria-label={label} sx={{ '& td, & th': { whiteSpace: 'nowrap', px: 1.25 } }}>
        <TableHead>
          <TableRow>
            <TableCell>{t('versions.column.version')}</TableCell>
            <TableCell>{t('versions.column.publishedAt')}</TableCell>
            <TableCell>{t('versions.column.publishedBy')}</TableCell>
            <TableCell sx={{ width: '100%' }}>{t('versions.column.origin')}</TableCell>
            <TableCell align="right">{t('versions.column.references')}</TableCell>
            <TableCell />
          </TableRow>
        </TableHead>
        <TableBody>
          {rows.map((row, index) => {
            const current = index === 0;
            return (
              <TableRow key={row.version} selected={current} data-version-row={row.version}>
                <TableCell>
                  <Stack direction="row" spacing={0.75} alignItems="center">
                    <span>v{row.version}</span>
                    {current && (
                      <Chip color="primary" label={t('versions.current')} sx={{ height: 20, fontSize: fs.tag }} />
                    )}
                  </Stack>
                </TableCell>
                <TableCell>
                  {formatDateTime(row.publishedAt)}
                </TableCell>
                <TableCell>{row.publishedBy ?? '—'}</TableCell>
                <TableCell>{originText(row.origin)}</TableCell>
                <TableCell align="right">{row.references == null ? '…' : row.references}</TableCell>
                <TableCell align="right">
                  {rowEdit && (
                    <RowIconButton
                      title={t('action.edit')}
                      tooltip={rowEdit.blocked?.(row) ?? undefined}
                      disabled={!!rowEdit.blocked?.(row)}
                      onClick={() => rowEdit.onEdit(row)}
                      sx={{ mr: 0.5 }}
                    >
                      <EditIcon />
                    </RowIconButton>
                  )}
                  {canRestore && !current && (
                    <RowIconButton
                      title={t('versions.restore')}
                      tooltip={restoreBlocked?.(row) ?? undefined}
                      disabled={!!restoreBlocked?.(row)}
                      onClick={() => setTarget(row)}
                    >
                      <RestoreIcon />
                    </RowIconButton>
                  )}
                </TableCell>
              </TableRow>
            );
          })}
        </TableBody>
      </Table>
      </Box>
    );
  }

  return (
    <>
      {body}

      <Dialog open={!!target} onClose={busy ? undefined : () => setTarget(null)} maxWidth="xs" fullWidth>
        <DialogTitle>{t('versions.restoreTitle', { version: target?.version })}</DialogTitle>
        <DialogContent>
          <Typography variant="body2" color="text.secondary" sx={{ mb: 1 }}>
            {t('versions.restoreSub')}
          </Typography>
          <Typography variant="body2" data-testid="version-restore-outcome">
            {restoreOutcome.bump
              ? t('versions.restoreConfirm', { next: restoreOutcome.next, from: target?.version })
              : t('versions.restoreConfirmInPlace', { head: restoreOutcome.head, from: target?.version })}
          </Typography>
        </DialogContent>
        <DialogActions>
          <Button variant="outlined" color="inherit" onClick={() => setTarget(null)} disabled={busy}>
            {t('action.cancel')}
          </Button>
          <Button variant="contained" onClick={() => void restore()} disabled={busy}>
            {t('versions.restoreAction')}
          </Button>
        </DialogActions>
      </Dialog>
    </>
  );
}
