import {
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
  /** 삭제 대상의 표시 이름 — 확인 문구에 그대로 들어간다. */
  targetName: string;
  onConfirm: () => void;
  onClose: () => void;
  deleting?: boolean;
}

/**
 * 삭제 확인 다이얼로그 (TASK-058A ③ — CrudFormFrame 시안 `delete-confirm` 상태).
 * 참조 무결성 거부(서버 409/422)가 있을 수 있음을 캡션으로 안내한다.
 */
export default function ConfirmDeleteDialog({
  open,
  targetName,
  onConfirm,
  onClose,
  deleting = false,
}: ConfirmDeleteDialogProps) {
  const { t } = useTranslation('common');

  // 호출부는 닫는 순간 대상 행을 비우는데 Dialog 는 아직 페이드아웃 중이다 —
  // 마지막 이름을 유지해 닫힘 애니메이션 동안 문구가 공백이 되지 않게 한다.
  const [shownName, setShownName] = useState(targetName);
  if (targetName && targetName !== shownName) {
    setShownName(targetName);
  }

  return (
    <Dialog open={open} onClose={deleting ? undefined : onClose} maxWidth="xs" fullWidth>
      <DialogTitle>{t('crud.deleteTitle')}</DialogTitle>
      <DialogContent>
        <Typography variant="body2">{t('crud.deleteMessage', { name: shownName })}</Typography>
        <Typography variant="caption" color="text.secondary" sx={{ mt: 1, display: 'block' }}>
          {t('crud.deleteCaption')}
        </Typography>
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
          {t('action.delete')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
