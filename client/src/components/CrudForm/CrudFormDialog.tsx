import type { FormEventHandler, ReactNode } from 'react';
import { Alert, Button, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import FormDialogFrame from './FormDialogFrame';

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
  /** 짧은 추가 다이얼로그 — 440. */
  narrow?: boolean;
  /** 제출 버튼 글자 — 비우면 「저장」(저장 중에는 늘 「저장 중…」). */
  submitLabel?: string;
  children: ReactNode;
}

/**
 * 기준정보 생성/편집 다이얼로그 공통 프레임 (TASK-058A ③).
 *
 * 시각 기준 = Claude Design `CrudFormFrame.dc.html`(#087 JIT 시안). 골격
 * (헤더/배너/필드/푸터)은 [`FormDialogFrame`](./FormDialogFrame.tsx)이 담당
 * (#093 슬롯화)하고, 여기서는 CRUD 고유분 — 412 충돌 배너와 저장/취소 문구 —
 * 만 얹는다. react-hook-form + zod 는 호출자 소관. 삭제 확인은 별도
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
      submitDisabled={conflict}
      footerCaption={footerCaption}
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
