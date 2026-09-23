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
import type { VersionOrigin, VersionRow } from './versionRows';
import { fs } from '../../theme/tokens';

export interface VersionTabProps {
  /** 최신이 첫 행이어야 한다([[sortNewestFirst]]) — 첫 행이 「현재」다. `null` = 불러오는 중. */
  rows: VersionRow[] | null;
  error?: string | null;
  /** 표의 접근성 이름 — 「발행 배경 버전」처럼 도메인이 정한다. */
  label: string;
  /** 되돌리기를 내놓을지 — 권한 + 시스템 규약 아님은 호출자가 판정한다. */
  canRestore: boolean;
  /**
   * 되돌린 결과가 무엇이 되는지 — 다이얼로그가 그대로 말한다. 규약 · 작업지시서는
   * 핀 없으면 머리 번호 그대로 제자리(`bump: false`), 핀 있으면 `v{next}`. 배경 ·
   * 작업양식은 늘 `bump: true`(서버 규칙 — 화면은 알릴 뿐이다).
   */
  restoreOutcome: { bump: true; next: number } | { bump: false; head: number };
  /** 되돌리기 실행 — 실패 토스트는 호출자가, 다이얼로그는 성공 시 닫힌다. */
  onRestore: (row: VersionRow) => Promise<void>;
  /** 서버 상한 때문에 목록이 잘렸을 때 한 줄 알림. */
  truncated?: boolean;
  /**
   * 행의 「편집」 — 그 버전에서 출발하는 편집기가 있는 도메인만 준다(지금은 배경 · 디자인 6차 g).
   * `blocked` 가 사유를 돌려주면 꺼진 아이콘 + 그 사유다(지울 수 없는 행과 같은 규칙).
   */
  rowEdit?: { onEdit: (row: VersionRow) => void; blocked?: (row: VersionRow) => string | null };
}

/**
 * 「버전」 탭 — 넷(배경 · 규약 · 작업지시서 · 작업양식)이 같은 표를 쓴다 (ADR-065 Amendment 1 ·
 * 시안 `*MasterDetail` 버전 탭 · TASK-177 S1).
 *
 * 열 = 버전 · 발행 시각 · 발행자 · 출처 · 참조 n. 첫 행은 「현재」 칩, 옛 행은
 * 「이 버전으로 되돌리기」 — 확인만 받는다(결정 9: 설명 칸 없음). 되돌리면 옛 본문이
 * 머리가 되고 출처에 「v{n} 에서 복원」이 선다. 옛 행은 지워지지 않는다.
 */
export default function VersionTab({
  rows,
  error,
  label,
  canRestore,
  restoreOutcome,
  onRestore,
  truncated,
  rowEdit,
}: VersionTabProps) {
  const { t, i18n } = useTranslation('common');
  const [target, setTarget] = useState<VersionRow | null>(null);
  const [busy, setBusy] = useState(false);

  const originText = (origin: VersionOrigin) => {
    switch (origin.kind) {
      case 'restored':
        return t('versions.origin.restored', { from: origin.from });
      case 'import':
        return origin.format
          ? t('versions.origin.importFormat', { format: origin.format })
          : t('versions.origin.import');
      case 'editor':
        return t('versions.origin.editor');
      case 'blank':
        return t('versions.origin.blank');
      default:
        return t('versions.origin.save');
    }
  };

  const restore = async () => {
    if (!target) return;
    setBusy(true);
    try {
      await onRestore(target);
      setTarget(null);
    } catch {
      // 실패는 호출자의 토스트 — 다이얼로그는 남겨 다시 시도할 수 있게 한다.
    } finally {
      setBusy(false);
    }
  };

  let body: ReactNode;
  if (error) {
    body = (
      <Typography variant="body2" color="error">
        {t('versions.error')}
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
      <Typography variant="body2" color="text.disabled">
        {t('versions.empty')}
      </Typography>
    );
  } else {
    body = (
      // 카드 폭(≈560px)에 여섯 칸이 한 줄로 서야 한다 — 칸은 줄바꿈하지 않고, 좁으면 표가
      // 가로로 스크롤한다(시안 verHeadRow: 70 · 106 · 76 · 1fr · 44 · 126).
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
                  {new Date(row.publishedAt).toLocaleString(i18n.language, { dateStyle: 'short', timeStyle: 'short' })}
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
                  {/* 되돌리기 = 아이콘 버튼 28(icon-map §18 `rollback` — 되감기 `history` 와 다른 도형: 이것은 쓰기다). 툴팁이 뜻을 든다. */}
                  {canRestore && !current && (
                    <RowIconButton title={t('versions.restore')} onClick={() => setTarget(row)}>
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
      {truncated && (
        <Typography variant="caption" color="text.secondary" sx={{ mt: 1, display: 'block' }}>
          {t('versions.truncated')}
        </Typography>
      )}

      {/* 되돌리기 = 확인만(결정 9) — 입력 칸 없이, 결과가 무엇이 되는지 한 줄. */}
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
