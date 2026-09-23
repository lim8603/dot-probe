import { Box, Chip, Table, TableBody, TableCell, TableHead, TableRow, Tooltip, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { Link as RouterLink } from 'react-router-dom';

export interface ReferenceRow {
  solutionId: string;
  solutionName: string;
  /** `draft` | `live` | `retired` */
  lifecycle: string;
  /** 핀한 버전 — 초안은 `null`(승격 때 머리를 핀한다 → 「예정」). */
  version: number | null;
  /** 행 끝 한 마디(규약 = 「n대」 배치 수). */
  note?: string;
}

/**
 * 「참조 솔루션」 표 — 넷(배경 · 규약 · 작업지시서 · 작업양식)이 같은 표를 쓴다
 * (디자인 A 답: 솔루션 · 상태 · 핀 버전). 핀이 최신보다 낮으면 ↑(경고색 + 글자)가 붙는다 —
 * 재핀은 솔루션 상세에서 한다. 버전 탭의 「참조 n」과 **같은 목록**에서 나온 숫자여야 한다.
 */
export default function ReferenceTable({
  rows,
  error,
  latest,
}: {
  /** `null` = 불러오는 중. */
  rows: ReferenceRow[] | null;
  error?: string | null;
  /** 최신(머리) 버전 — 이보다 낮은 핀에 ↑. */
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
      <Typography variant="body2" color="text.disabled">
        {t('references.empty')}
      </Typography>
    );
  }
  const hasNote = rows.some((r) => r.note);

  return (
    // 참조 표 = 테두리 카드 + 머리(시안 `refTable` · TASK-189 A9) — 카드 본문 위에 맨 표가 떠 있지 않다.
    <Box sx={{ border: 1, borderColor: 'divider', borderRadius: 1.5, overflow: 'hidden' }}>
    <Table size="small" aria-label={t('references.title')} sx={{ '& td, & th': { whiteSpace: 'nowrap', px: 1.25 } }}>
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
                  size="small"
                  label={t(`solutions.lifecycle.${row.lifecycle}`, { defaultValue: row.lifecycle })}
                  color={row.lifecycle === 'live' ? 'success' : 'default'}
                  variant={row.lifecycle === 'live' ? 'filled' : 'outlined'}
                  sx={{ height: 20, fontSize: 11 }}
                />
              </TableCell>
              <TableCell align="right">
                {row.version == null ? (
                  <Chip size="small" variant="outlined" label={t('references.pending')} sx={{ height: 20, fontSize: 11, borderStyle: 'dashed' }} />
                ) : outdated ? (
                  // ↑ = 최신보다 낮은 핀 — 글자로도 말한다(색만으로 뜻을 싣지 않는다).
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
