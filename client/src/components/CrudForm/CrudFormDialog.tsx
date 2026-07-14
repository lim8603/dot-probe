import type { FormEventHandler, ReactNode } from 'react';
import {
  Alert,
  Button,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  IconButton,
  Stack,
  Typography,
} from '@mui/material';
import { Close as CloseIcon } from '@mui/icons-material';
import { useTranslation } from 'react-i18next';

export interface CrudFormDialogProps {
  open: boolean;
  /** 모드별 타이틀은 호출자가 i18n 으로 완성해 전달한다 (예: "로봇 모델 추가"). */
  title: string;
  /** rhf `handleSubmit(onValid)` 래퍼. */
  onSubmit: FormEventHandler<HTMLFormElement>;
  onClose: () => void;
  /** 저장 중 — 버튼 스피너 + 폼 비활성 (시안 `saving`). */
  saving?: boolean;
  /** 낙관적 잠금 충돌(412) — 경고 배너 표시 (시안 `conflict`). */
  conflict?: boolean;
  /** conflict 배너의 [최신 내용 다시 불러오기]. */
  onReload?: () => void;
  /** 편집 모드 푸터 좌측 캡션 (예: "마지막 수정: … "). */
  footerCaption?: string;
  children: ReactNode;
}

/**
 * 기준정보 생성/편집 다이얼로그 공통 프레임 (TASK-058A ③).
 *
 * 시각 기준 = Claude Design `CrudFormFrame.dc.html`(#087 JIT 시안): 헤더(타이틀+
 * 닫기) / 충돌 경고 배너 / 필드 영역(children — react-hook-form + zod 는 호출자
 * 소관) / 푸터(수정 캡션 · 취소 · 저장+스피너). 삭제 확인은 별도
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
  children,
}: CrudFormDialogProps) {
  const { t } = useTranslation('common');

  return (
    <Dialog open={open} onClose={saving ? undefined : onClose} maxWidth="sm" fullWidth>
      <form onSubmit={onSubmit} noValidate>
        <DialogTitle sx={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
          {title}
          <IconButton size="small" onClick={onClose} disabled={saving} aria-label={t('action.close')}>
            <CloseIcon fontSize="small" />
          </IconButton>
        </DialogTitle>
        <DialogContent dividers>
          {conflict && (
            <Alert
              severity="warning"
              sx={{ mb: 2 }}
              action={
                onReload && (
                  <Button color="inherit" size="small" onClick={onReload}>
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
          )}
          <Stack spacing={2} sx={saving ? { opacity: 0.55, pointerEvents: 'none' } : undefined}>
            {children}
          </Stack>
        </DialogContent>
        <DialogActions sx={{ justifyContent: 'space-between', px: 3, py: 1.5 }}>
          <Typography variant="caption" color="text.secondary">
            {footerCaption ?? ''}
          </Typography>
          <Stack direction="row" spacing={1.25}>
            <Button onClick={onClose} disabled={saving} color="inherit" variant="outlined">
              {t('action.cancel')}
            </Button>
            <Button
              type="submit"
              variant="contained"
              disabled={saving || conflict}
              startIcon={saving ? <CircularProgress size={14} color="inherit" /> : undefined}
            >
              {saving ? t('crud.saving') : t('action.save')}
            </Button>
          </Stack>
        </DialogActions>
      </form>
    </Dialog>
  );
}
