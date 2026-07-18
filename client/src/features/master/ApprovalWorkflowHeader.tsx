import { useState } from 'react';
import {
  Box,
  Button,
  Chip,
  Dialog,
  DialogActions,
  DialogContent,
  DialogContentText,
  DialogTitle,
  Divider,
  IconButton,
  Stack,
  Tooltip,
  Typography,
} from '@mui/material';
import ContentCopyIcon from '@mui/icons-material/ContentCopy';
import WarningAmberIcon from '@mui/icons-material/WarningAmber';
import ContentCopyOutlinedIcon from '@mui/icons-material/ContentCopyOutlined';
import { useTranslation } from 'react-i18next';
import { statusChipColor } from './workInstructionMeta';

interface Props {
  name: string;
  /** 승인 상태 — Draft/Review/Approved/Superseded. */
  state: string;
  /** SHA-256 콘텐츠 해시(서버 계산). 표시 전용 — 앞 8자만 노출. */
  hash: string;
  /** Approved 일 때 승인 시각(ISO). */
  approvedAt: string | null;
  canWrite: boolean;
  /** 액션 진행 중 — 버튼 비활성. */
  busy: boolean;
  /** 미저장 변경 — 검토 요청 전 저장 유도. */
  dirty: boolean;
  onSubmit: () => void;
  onApprove: () => void;
  onReject: () => void;
  onClone: () => void;
}

/**
 * 작업지시서 상세 상단 — 승인 상태머신 + 해시 + 액션 헤더 (W2 시안
 * `ApprovalWorkflowHeader`, TASK-137 / brief §4).
 *
 * 상태별 액션: Draft→검토 요청 · Review→승인/반려 · Approved→새 버전(clone).
 * 승인은 BR-SOL-08(같은 계보 이전 Approved 자동 비활성)을 확인 다이얼로그로
 * 명시한다. 해시는 서버가 콘텐츠에서 계산하므로 여기선 표시만(위조 불가).
 * 버전 계보 패널은 이월(§F — 승인 이력 UI = B/C).
 */
export default function ApprovalWorkflowHeader({
  name,
  state,
  hash,
  approvedAt,
  canWrite,
  busy,
  dirty,
  onSubmit,
  onApprove,
  onReject,
  onClone,
}: Props) {
  const { t, i18n } = useTranslation('solution');
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [copied, setCopied] = useState(false);

  const isDraft = state === 'Draft';
  const isReview = state === 'Review';
  const isApproved = state === 'Approved';
  const isSuperseded = state === 'Superseded';
  const shortHash = hash ? hash.slice(0, 8) : '—';

  const copyHash = () => {
    void navigator.clipboard?.writeText(hash).catch(() => undefined);
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1200);
  };

  const confirmApprove = () => {
    setConfirmOpen(false);
    onApprove();
  };

  return (
    <Box sx={{ opacity: isSuperseded ? 0.85 : 1 }}>
      <Stack
        direction="row"
        spacing={1.5}
        alignItems="center"
        justifyContent="space-between"
        sx={{ flexWrap: 'wrap', gap: 1 }}
      >
        <Stack direction="row" spacing={1.5} alignItems="center" sx={{ minWidth: 0 }}>
          <Typography variant="h6" noWrap sx={{ fontWeight: 700 }}>
            {name}
          </Typography>
          <Chip
            size="small"
            color={statusChipColor(state)}
            variant={isSuperseded ? 'outlined' : 'filled'}
            label={t(`workInstructions.status.${state}`, state)}
          />
        </Stack>

        {canWrite && (
          <Stack direction="row" spacing={1} sx={{ flexWrap: 'wrap', gap: 1 }}>
            {isDraft && (
              <Tooltip title={dirty ? t('workInstructions.approval.saveBeforeSubmit') : ''}>
                <span>
                  <Button
                    variant="contained"
                    size="small"
                    disabled={busy || dirty}
                    onClick={onSubmit}
                  >
                    {t('workInstructions.approval.actions.requestReview')}
                  </Button>
                </span>
              </Tooltip>
            )}
            {isReview && (
              <>
                <Button variant="outlined" size="small" disabled={busy} onClick={onReject}>
                  {t('workInstructions.approval.actions.reject')}
                </Button>
                <Button
                  variant="contained"
                  size="small"
                  disabled={busy}
                  onClick={() => setConfirmOpen(true)}
                >
                  {t('workInstructions.approval.actions.approve')}
                </Button>
              </>
            )}
            {isApproved && (
              <Button
                variant="outlined"
                size="small"
                startIcon={<ContentCopyOutlinedIcon />}
                disabled={busy}
                onClick={onClone}
              >
                {t('workInstructions.approval.actions.newVersion')}
              </Button>
            )}
          </Stack>
        )}
      </Stack>

      {isReview && (
        <Typography variant="caption" color="text.disabled" sx={{ display: 'block', mt: 0.5 }}>
          {t('workInstructions.approval.rbacCaption')}
        </Typography>
      )}

      <Divider sx={{ my: 1.5 }} />

      <Stack direction="row" spacing={1} alignItems="center" sx={{ flexWrap: 'wrap', gap: 0.5 }}>
        <Typography variant="caption" color="text.secondary" sx={{ fontWeight: 600 }}>
          {t('workInstructions.approval.hashLabel')}
        </Typography>
        <Typography variant="body2" sx={{ fontFamily: 'monospace' }}>
          {copied ? t('workInstructions.approval.copied') : shortHash}
        </Typography>
        <Tooltip title={t('workInstructions.approval.copyHash')}>
          <span>
            <IconButton size="small" onClick={copyHash} disabled={!hash}>
              <ContentCopyIcon fontSize="inherit" />
            </IconButton>
          </span>
        </Tooltip>
        {(isDraft || dirty) && (
          <Typography variant="caption" color="text.disabled" sx={{ fontStyle: 'italic' }}>
            {t('workInstructions.approval.hashRecalcNote')}
          </Typography>
        )}
      </Stack>

      {isApproved && approvedAt && (
        <Typography variant="body2" color="text.secondary" sx={{ mt: 0.5 }}>
          {t('workInstructions.approval.approvedMeta', {
            when: new Date(approvedAt).toLocaleString(i18n.language),
          })}
        </Typography>
      )}

      {isSuperseded && (
        <Stack
          direction="row"
          spacing={0.75}
          alignItems="center"
          sx={{
            mt: 1,
            px: 1.25,
            py: 1,
            borderRadius: 1,
            bgcolor: 'action.hover',
            color: 'text.disabled',
          }}
        >
          <WarningAmberIcon fontSize="small" />
          <Typography variant="body2" sx={{ fontWeight: 600 }}>
            {t('workInstructions.approval.supersededNote')}
          </Typography>
        </Stack>
      )}

      <Dialog open={confirmOpen} onClose={() => setConfirmOpen(false)} maxWidth="xs" fullWidth>
        <DialogTitle>{t('workInstructions.approval.confirmTitle')}</DialogTitle>
        <DialogContent>
          <DialogContentText component="div">
            <Stack direction="row" spacing={1} alignItems="flex-start">
              <WarningAmberIcon color="warning" fontSize="small" sx={{ mt: 0.25 }} />
              <span>{t('workInstructions.approval.confirmBody')}</span>
            </Stack>
          </DialogContentText>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setConfirmOpen(false)}>
            {t('workInstructions.approval.confirmCancel')}
          </Button>
          <Button variant="contained" onClick={confirmApprove}>
            {t('workInstructions.approval.confirmApprove')}
          </Button>
        </DialogActions>
      </Dialog>
    </Box>
  );
}
