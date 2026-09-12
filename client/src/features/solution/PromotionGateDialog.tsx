import { useCallback, useEffect, useState } from 'react';
import {
  Alert,
  Box,
  Button,
  Checkbox,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  FormControlLabel,
  List,
  ListItem,
  ListItemIcon,
  ListItemText,
  Stack,
  TextField,
  Typography,
} from '@mui/material';
import { Cancel as CancelOutlinedIcon, CheckCircle as CheckCircleOutlineIcon, LockOpen as LockOpenIcon, Schedule as ScheduleIcon, SwapHoriz as SwapHorizIcon } from '../../components/icons';
import { useTranslation } from 'react-i18next';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../../features/ui/uiSlice';
import { apiClient, buildPageQuery } from '../../api/client';
import type { Paged } from '../../api/types';
import { type components } from '../../api/types';
import { GATE_CHECKS, type GateCheckKey } from './solutionMeta';
import { useMapVersion } from './useMapVersions';

type Solution = components['schemas']['Solution'];
type PromoteOutcome = components['schemas']['PromoteOutcome'];
type PromotionGate = components['schemas']['PromotionGate'];

interface Props {
  solution: Solution;
  /** 핀한 배경 이름 — 후보 줄 「핀한 배경: 이름 · v{n}」(#195 11.4). 버전은 이 다이얼로그가 읽는다. */
  backgroundName: string | null;
  open: boolean;
  onClose: () => void;
  /** 승격 성공 시 — 상세/목록 재조회는 호출자 몫. */
  onPromoted: (outcome: PromoteOutcome) => void;
}

/** J6 체크 행 상태 표기 — 성공은 즉시 닫혀 렌더될 상태가 없다(리마운트 관용구). */
type Phase = 'idle' | 'checking' | 'failed';

/**
 * Promotion Gate 다이얼로그 (TASK-058E, J6 시안 / ui_spec §3.1.2 Promotion Gate 행).
 *
 * 게이트 = 검증 + 전환(ADR-020, 빌드 단계 없음) — 서버 `POST /promote`가 5체크
 * 평가와 라이브 스위칭을 원자로 수행하므로, "승격 실행"이 곧 검증 실행이다.
 * 실패 시 게이트 기록(체크별 결과)이 반환되어 실패 행 표시 + 강제 승인
 * (사유 필수 + 확인 체크, BR-SOL-03) 경로를 연다. 승격 권한 = Administrator.
 */
export default function PromotionGateDialog({ solution, backgroundName, open, onClose, onPromoted }: Props) {
  const { t } = useTranslation('solution');
  const dispatch = useAppDispatch();
  const pinnedVersion = useMapVersion(solution.map_id, solution.map_version_id);
  const [phase, setPhase] = useState<Phase>('idle');
  const [gate, setGate] = useState<PromotionGate | null>(null);
  const [reason, setReason] = useState('');
  const [ack, setAck] = useState(false);
  const [requestError, setRequestError] = useState<string | null>(null);
  // 현장(배경)당 단일 라이브 — 전환으로 대체될 현재 라이브를 안내한다.
  const [currentLive, setCurrentLive] = useState<Solution | null>(null);

  // 리셋은 리마운트로 — 호출자가 열릴 때만 마운트한다(SwPackagesView key 관용구).
  useEffect(() => {
    if (!open) return;
    let cancelled = false;
    void apiClient
      .get<Paged<Solution>>(
        `/solutions${buildPageQuery({
          page: 0,
          pageSize: 1,
          filters: { map_id: solution.map_id, lifecycle: 'live' },
        })}`,
      )
      .then((paged) => {
        if (!cancelled) setCurrentLive(paged.items[0] ?? null);
      })
      .catch(() => {
        /* 대체 안내는 보조 정보 — 실패해도 승격 흐름은 막지 않는다 */
      });
    return () => {
      cancelled = true;
    };
  }, [open, solution.map_id]);

  const failedChecks = gate
    ? GATE_CHECKS.filter((key) => !(gate[key satisfies GateCheckKey] as boolean))
    : [];
  const forceMode = phase === 'failed';
  const canSubmit =
    phase === 'idle' || (forceMode && reason.trim().length > 0 && ack);

  const runPromote = useCallback(
    async (force: boolean) => {
      setPhase('checking');
      setRequestError(null);
      try {
        const outcome = await apiClient.post<PromoteOutcome>(
          `/solutions/${solution.id}/promote`,
          force ? { force_approved: true, force_reason: reason.trim() } : {},
        );
        setGate(outcome.gate);
        if (outcome.promoted) {
          dispatch(notificationEnqueued(t('gate.promoted', { name: solution.name }), 'success'));
          onPromoted(outcome);
          onClose();
        } else {
          setPhase('failed');
        }
      } catch (error) {
        setPhase(gate ? 'failed' : 'idle');
        setRequestError(error instanceof Error ? error.message : String(error));
      }
    },
    [solution.id, solution.name, reason, gate, dispatch, t, onClose, onPromoted],
  );

  const checkIcon = (key: GateCheckKey) => {
    if (phase === 'checking') return <CircularProgress size={18} />;
    if (!gate) return <ScheduleIcon fontSize="small" color="disabled" />;
    return (gate[key] as boolean) ? (
      <CheckCircleOutlineIcon fontSize="small" color="success" />
    ) : (
      <CancelOutlinedIcon fontSize="small" color="error" />
    );
  };

  const checkSecondary = (key: GateCheckKey) => {
    if (phase === 'checking') return t('gate.checkRunning');
    if (!gate) return t('gate.checkPending');
    if (gate[key] as boolean) return t(`gate.results.${key}.pass`);
    // 서버가 실패 사유를 적어 보냈으면 일반 문구 대신 그것을 보여준다 — 도달
    // 불가 노드 이름처럼 고칠 자리를 가리키는 정보는 요약문으로 대체할 수 없다
    // (D3, `layout_integrity_detail`).
    if (key === 'layout_integrity_passed' && gate.layout_integrity_detail) {
      return gate.layout_integrity_detail;
    }
    return t(`gate.results.${key}.fail`);
  };

  return (
    <Dialog open={open} onClose={phase === 'checking' ? undefined : onClose} maxWidth="sm" fullWidth>
      <DialogTitle>
        {/* 재활성화(retired→live, ADR-020 롤백)와 승격(draft→live)의 문구 구분 — #092 리뷰. */}
        {solution.lifecycle === 'retired'
          ? t('gate.titleReactivate', { name: solution.name })
          : t('gate.title', { name: solution.name })}
        <Typography variant="body2" color="text.secondary" sx={{ mt: 0.5 }}>
          {t('gate.subtitle')}
        </Typography>
        <Typography variant="body2" color="text.secondary" data-testid="gate-candidate">
          {pinnedVersion
            ? t('gate.candidate', { name: backgroundName ?? '', version: pinnedVersion.version_no })
            : t('gate.candidateNone')}
        </Typography>
      </DialogTitle>
      <DialogContent dividers>
        <Stack spacing={2}>
          <Stack
            direction="row"
            spacing={1}
            alignItems="center"
            sx={{ p: 1.25, borderRadius: 1, bgcolor: 'action.hover' }}
          >
            <SwapHorizIcon fontSize="small" color="action" />
            <Typography variant="body2" color="text.secondary">
              {currentLive
                ? t('gate.replaceLive', { name: currentLive.name })
                : t('gate.firstLive')}
            </Typography>
          </Stack>

          <Box>
            <Typography variant="overline" color="text.secondary">
              {t('gate.checklist')}
            </Typography>
            <List dense disablePadding>
              {GATE_CHECKS.map((key) => (
                <ListItem key={key} disableGutters>
                  <ListItemIcon sx={{ minWidth: 34 }}>{checkIcon(key)}</ListItemIcon>
                  <ListItemText
                    primary={t(`gate.checks.${key}`)}
                    secondary={checkSecondary(key)}
                    slotProps={{
                      secondary: {
                        color:
                          gate && !(gate[key] as boolean) && phase !== 'checking'
                            ? 'error'
                            : 'text.secondary',
                      },
                    }}
                  />
                </ListItem>
              ))}
            </List>
          </Box>

          {requestError && <Alert severity="error">{requestError}</Alert>}

          {forceMode && (
            <Alert severity="warning" icon={false} sx={{ '& .MuiAlert-message': { width: '100%' } }}>
              <Typography variant="subtitle2">{t('gate.forceTitle')}</Typography>
              <Typography variant="body2" sx={{ mb: 1.5 }}>
                {t('gate.forceCaption', { count: failedChecks.length })}
              </Typography>
              <TextField
                label={t('gate.forceReason')}
                required
                multiline
                minRows={2}
                fullWidth
                value={reason}
                onChange={(e) => setReason(e.target.value)}
                placeholder={t('gate.forceReasonPlaceholder')}
              />
              <FormControlLabel
                sx={{ mt: 0.5 }}
                control={<Checkbox checked={ack} onChange={(e) => setAck(e.target.checked)} />}
                label={t('gate.forceAck')}
              />
            </Alert>
          )}
        </Stack>
      </DialogContent>
      <DialogActions sx={{ justifyContent: 'space-between', px: 3 }}>
        <Chip size="small" variant="outlined" label={t('gate.rbacCaption')} />
        <Stack direction="row" spacing={1}>
          <Button onClick={onClose} disabled={phase === 'checking'}>
            {t('gate.cancel')}
          </Button>
          <Button
            variant="contained"
            color={forceMode ? 'warning' : 'primary'}
            disabled={!canSubmit}
            startIcon={
              phase === 'checking' ? (
                <CircularProgress size={16} color="inherit" />
              ) : forceMode ? (
                <LockOpenIcon fontSize="small" />
              ) : undefined
            }
            onClick={() => void runPromote(forceMode)}
          >
            {phase === 'checking'
              ? t('gate.checking')
              : forceMode
                ? t('gate.forceSubmit')
                : t('gate.submit')}
          </Button>
        </Stack>
      </DialogActions>
    </Dialog>
  );
}
