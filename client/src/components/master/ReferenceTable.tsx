import { Box, Chip, Table, TableBody, TableCell, TableHead, TableRow, Tooltip, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { Link as RouterLink } from 'react-router-dom';
import { fs } from '../../theme/tokens';

export interface ReferenceRow {
  solutionId: string;
  solutionName: string;
  /** `draft` | `live` | `retired`. */
  lifecycle: string;
  /** Pinned version; `null` for drafts, which pin the head on promotion (shown as planned). */
  version: number | null;
  /** Trailing note, e.g. a protocol's placement count. */
  note?: string;
}

/**
 * Referencing-solutions table shared by backgrounds, protocols, work instructions and job
 * templates: solution, state, pinned version. A pin older than the latest gets an up arrow;
 * re-pinning happens on the solution. Counts must come from the same list as the version
 * tab's reference column.
 */
export default function ReferenceTable({
  rows,
  error,
  latest,
}: {
  /** `null` while loading. */
  rows: ReferenceRow[] | null;
  error?: string | null;
  /** Latest (head) version; lower pins get the up arrow. */
  latest?: number | null;
}) {
  const { t } = useTranslation('solution');

  if (error) {
    return (
      <Typography variant="body2" color="error">
        {t('references.error')}
      </Typography>
    );
  }
  if (rows === null) {
    return (
      <Typography variant="body2" color="text.secondary">
        {t('references.loading')}
      </Typography>
    );
  }
  if (rows.length === 0) {
    return (
      <Typography variant="body2" color="probe.textFaint">
        {t('references.empty')}
      </Typography>
    );
  }
  const hasNote = rows.some((r) => r.note);

  return (
    <Box sx={{ border: 1, borderColor: 'divider', borderRadius: 1.5, overflow: 'hidden' }}>
    <Table aria-label={t('references.title')} sx={{ '& td, & th': { whiteSpace: 'nowrap', px: 1.25 } }}>
      <TableHead>
        <TableRow>
          <TableCell sx={{ width: '100%' }}>{t('references.solution')}</TableCell>
          <TableCell>{t('references.lifecycle')}</TableCell>
          <TableCell align="right">{t('references.pin')}</TableCell>
          {hasNote && <TableCell align="right" />}
        </TableRow>
      </TableHead>
      <TableBody>
        {rows.map((row) => {
          const outdated = row.version != null && latest != null && row.version < latest;
          return (
            <TableRow key={row.solutionId} data-reference-row={row.solutionId}>
              <TableCell sx={{ whiteSpace: 'normal' }}>
                <Typography
                  variant="body2"
                  component={RouterLink}
                  to={`/solutions/${row.solutionId}`}
                  sx={{ color: 'primary.main', textDecoration: 'none', fontWeight: 600 }}
                >
                  {row.solutionName}
                </Typography>
              </TableCell>
              <TableCell>
                <Chip
                  label={t(`solutions.lifecycle.${row.lifecycle}`, { defaultValue: row.lifecycle })}
                  color={row.lifecycle === 'live' ? 'success' : 'default'}
                  variant={row.lifecycle === 'live' ? 'filled' : 'outlined'}
                  sx={{ height: 20, fontSize: fs.tag }}
                />
              </TableCell>
              <TableCell align="right">
                {row.version == null ? (
                  <Chip variant="outlined" label={t('references.pending')} sx={{ height: 20, fontSize: fs.tag, borderStyle: 'dashed' }} />
                ) : outdated ? (
                  // The arrow is also spelled out; color alone never carries meaning.
                  <Tooltip title={t('references.outdatedHint', { latest })}>
                    <Box component="span" sx={{ color: 'warning.main', fontWeight: 700 }}>
                      v{row.version} ↑
                      <Box component="span" sx={{ position: 'absolute', width: 1, height: 1, overflow: 'hidden', clip: 'rect(0 0 0 0)' }}>
                        {t('references.outdated')}
                      </Box>
                    </Box>
                  </Tooltip>
                ) : (
                  `v${row.version}`
                )}
              </TableCell>
              {hasNote && (
                <TableCell align="right">
                  <Typography variant="caption" color="text.secondary">
                    {row.note}
                  </Typography>
                </TableCell>
              )}
            </TableRow>
          );
        })}
      </TableBody>
    </Table>
    </Box>
  );
}
