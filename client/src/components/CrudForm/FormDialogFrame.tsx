import type { FormEventHandler, ReactNode } from 'react';
import {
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
import { Close as CloseIcon } from '../icons';
import { useTranslation } from 'react-i18next';

export interface FormDialogFrameProps {
  open: boolean;
  title: string;
  /** 제목 아래 한 줄 — 무엇을 고치는지(대상 · 현재 값). */
  subtitle?: ReactNode;
  /** rhf `handleSubmit(onValid)` 래퍼. */
  onSubmit: FormEventHandler<HTMLFormElement>;
  onClose: () => void;
  /** 진행 중 — 제출 버튼 스피너 + 닫기 잠금. */
  busy?: boolean;
  /** 필드 영역 위 배너 슬롯 (충돌 경고·업로드 실패/성공 등). */
  banner?: ReactNode;
  /** 필드 영역을 비활성 표시(반투명+클릭 차단)할 조건 — 기본 = busy. */
  contentDimmed?: boolean;
  /** 필드 Stack 아래 슬롯 (진행 바 등). */
  belowFields?: ReactNode;
  /** 푸터 좌측 캡션 (수정 이력·권한 안내 등). */
  footerCaption?: ReactNode;
  cancelLabel?: string;
  submitLabel?: string;
  submitDisabled?: boolean;
  /** 필드가 몇 안 되는 추가 다이얼로그 — 440(폼은 560 · 요청 25 답 2). */
  narrow?: boolean;
  children: ReactNode;
}

/**
 * 폼 다이얼로그 공통 골격 (#093 — 058C 리뷰 백로그: CrudFormDialog 슬롯화).
 *
 * 시각 기준 = Claude Design `CrudFormFrame.dc.html`(#087 JIT 시안)의 프레임:
 * 헤더(타이틀+닫기) / 배너 슬롯 / 필드 영역(children) / 푸터(캡션 · 취소 ·
 * 제출+스피너). 기준정보 CRUD 는 [`CrudFormDialog`](./CrudFormDialog.tsx)
 * 래퍼를 쓰고, 프레임만 같고 배너/문구가 다른 폼(SW 업로드 등)은 이 골격을
 * 직접 조립한다 — J4 업로드 시안이 이 프레임에 정합하도록 설계된 근거.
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
  narrow = false,
  children,
}: FormDialogFrameProps) {
  const { t } = useTranslation('common');
  const dimmed = contentDimmed ?? busy;

  return (
    <Dialog open={open} onClose={busy ? undefined : onClose} maxWidth={narrow ? 'xs' : 'sm'} fullWidth>
      <form onSubmit={onSubmit} noValidate>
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
            <Button
              type="submit"
              variant="contained"
              disabled={busy || submitDisabled}
              startIcon={busy ? <CircularProgress size={14} color="inherit" /> : undefined}
            >
              {submitLabel ?? (busy ? t('crud.saving') : t('action.save'))}
            </Button>
          </Stack>
        </DialogActions>
      </form>
    </Dialog>
  );
}
