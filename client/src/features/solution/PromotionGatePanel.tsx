import { useCallback, useEffect, useState, type ReactElement } from 'react';
import {
  Alert,
  Box,
  Button,
  Checkbox,
  CircularProgress,
  FormControlLabel,
  List,
  ListItem,
  ListItemIcon,
  ListItemText,
  Stack,
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import {
  Cancel as CancelOutlinedIcon,
  CheckCircle as CheckCircleOutlineIcon,
  LockOpen as LockOpenIcon,
  Schedule as ScheduleIcon,
  SwapHoriz as SwapHorizIcon,
} from '../../components/icons';
import { useTranslation } from 'react-i18next';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../../features/ui/uiSlice';
import { apiClient, buildPageQuery } from '../../api/client';
import type { Paged } from '../../api/types';
import { type components } from '../../api/types';
import { GATE_CHECKS, type GateCheckKey } from './solutionMeta';
import { useMapVersion } from './useMapVersions';
import { useOverlayDocument } from '../layout/useOverlayDocument';
import { asStringArray } from '../master/capabilityList';

type Solution = components['schemas']['Solution'];
type PromoteOutcome = components['schemas']['PromoteOutcome'];
type PromotionGate = components['schemas']['PromotionGate'];
type SwPackage = components['schemas']['SwPackage'];

interface Props {
  solution: Solution;
  /** 핀한 배경 이름 — 후보 줄 「핀한 배경: 이름 · v{n}」(#195 11.4). 버전은 이 조각이 읽는다. */
  backgroundName: string | null;
  /** `solution:promote` — 없으면 판정만 읽는다(실행 버튼은 보이되 잠긴다). */
  canPromote: boolean;
  /** 상태 때문에 실행할 수 없을 때의 사유 — 없으면 `null`. */
  blockedReason: string | null;
  /** SW 사전 — 핀한 패키지 id 를 이름으로 읽는다(🧭 5차 · 대상 요약). `null` 이면 id 로 적는다. */
  swPackages: SwPackage[] | null;
  /** 승격 성공 시 — 상세 · 목록 재조회는 호출자 몫. */
  onPromoted: (outcome: PromoteOutcome) => void;
}

/** 체크 행 상태 표기 — `failed` 는 방금 판정이 실패해 강제 승인 경로가 열린 상태다. */
type Phase = 'idle' | 'checking' | 'failed';

/**
 * Promotion Gate 패널 (TASK-058E · ADR-020 / **탭으로 이전 — Master #198**).
 *
 * 게이트 = 검증 + 전환(빌드 단계 없음) — 서버 `POST /promote` 가 5체크 평가와 라이브
 * 스위칭을 원자로 수행하므로 「승격 실행」이 곧 검증 실행이다. 그래서 **검증만 미리
 * 돌려 보는 길은 없다**. 대신 이 패널은 열릴 때 `GET /promotion-gates` 로 **지난 판정
 * 기록**을 읽어 체크리스트를 채운다 — 다이얼로그였을 때는 창을 열기 전까지 아무것도
 * 알 수 없었고, 그것이 탭으로 옮긴 이유다.
 *
 * 기록은 **그 시점의 스냅샷**이다. 구성이 그 뒤로 바뀌었으면 지금 상태가 아니므로,
 * 판정 시각을 함께 적고 다시 검증된다는 것을 말한다(색만으로 말하지 않기 · 규칙 19).
 *
 * 실패하면 게이트 기록(체크별 결과)이 반환되어 실패 행 표시 + 강제 승인(사유 필수 +
 * 확인 체크, BR-SOL-03) 경로가 열린다. 승격 권한 = Administrator.
 */
export default function PromotionGatePanel({
  solution,
  backgroundName,
  canPromote,
  blockedReason,
  swPackages,
  onPromoted,
}: Props) {
  const { t, i18n } = useTranslation('solution');
  const dispatch = useAppDispatch();
  const pinnedVersion = useMapVersion(solution.map_id, solution.map_version_id);
  // 대상 요약(🧭 5차) — 사람이 읽는 값만: 배경 「이름 · v」(해시 없음) · 오버레이 넷 · 소프트웨어 이름.
  const overlay = useOverlayDocument(solution.id);
  const pinnedSoftware = asStringArray(solution.sw_package_ids).map(
    (id) => swPackages?.find((p) => p.id === id)?.name ?? id,
  );
  const [phase, setPhase] = useState<Phase>('idle');
  /**
   * 체크리스트가 무엇을 보여 주는가 — 판정 하나와 **그것이 언제 것인가**를 한 조각으로
   * 든다. 둘을 따로 두면 「방금 돌린 결과」가 「지난 기록」으로 표시되는 어긋남이 가능하다.
   */
  const [verdict, setVerdict] = useState<{ gate: PromotionGate; historic: boolean } | null>(null);
  const gate = verdict?.gate ?? null;
  const [reason, setReason] = useState('');
  const [ack, setAck] = useState(false);
  const [requestError, setRequestError] = useState<string | null>(null);
  // 현장(배경)당 단일 라이브 — 전환으로 대체될 현재 라이브를 안내한다.
  const [currentLive, setCurrentLive] = useState<Solution | null>(null);

  useEffect(() => {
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
  }, [solution.map_id]);

  // 지난 판정 — 가장 최근 기록 하나. 방금 돌린 결과가 있으면 덮지 않는다.
  useEffect(() => {
    let cancelled = false;
    void apiClient
      .get<Paged<PromotionGate>>(
        `/solutions/${solution.id}/promotion-gates${buildPageQuery({
          page: 0,
          pageSize: 1,
          sort: 'created_at:desc',
        })}`,
      )
      .then((paged) => {
        const last = paged.items[0];
        if (cancelled || !last) return;
        // 이 조회가 늦게 닿는 동안 사람이 이미 승격을 돌렸을 수 있다 — 그 결과를 덮지 않는다.
        setVerdict((current) => current ?? { gate: last, historic: true });
      })
      .catch(() => {
        /* 지난 판정은 보조 정보 — 없으면 「아직 판정하지 않았습니다」로 선다 */
      });
    return () => {
      cancelled = true;
    };
  }, [solution.id]);

  const failedChecks = gate
    ? GATE_CHECKS.filter((key) => !(gate[key satisfies GateCheckKey] as boolean))
    : [];
  // 강제 승인은 **방금 돌려서 실패한** 경우에만 연다 — 지난 기록의 실패는 그 사이
  // 고쳤을 수 있으므로, 먼저 다시 돌려 지금 판정을 받는 것이 순서다.
  const forceMode = phase === 'failed';
  const canSubmit =
    canPromote &&
    !blockedReason &&
    (phase === 'idle' || (forceMode && reason.trim().length > 0 && ack));

  const runPromote = useCallback(
    async (force: boolean) => {
      setPhase('checking');
      setRequestError(null);
      try {
        const outcome = await apiClient.post<PromoteOutcome>(
          `/solutions/${solution.id}/promote`,
          force ? { force_approved: true, force_reason: reason.trim() } : {},
        );
        setVerdict({ gate: outcome.gate, historic: false });
        if (outcome.promoted) {
          dispatch(notificationEnqueued(t('gate.promoted', { name: solution.name }), 'success'));
          onPromoted(outcome);
        } else {
          setPhase('failed');
        }
      } catch (error) {
        setPhase(gate ? 'failed' : 'idle');
        setRequestError(error instanceof Error ? error.message : String(error));
      }
    },
    [solution.id, solution.name, reason, gate, dispatch, t, onPromoted],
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
    // 판정 전에는 둘째 줄을 비운다 — 다섯 행이 같은 말을 반복하는 대신 체크리스트
    // 아래 한 줄이 「아직 판정한 적이 없습니다」를 한 번 말한다(#198 스크린샷).
    if (!gate) return undefined;
    if (gate[key] as boolean) return t(`gate.results.${key}.pass`);
    // 서버가 실패 사유를 적어 보냈으면 일반 문구 대신 그것을 보여준다 — 도달
    // 불가 노드 이름처럼 고칠 자리를 가리키는 정보는 요약문으로 대체할 수 없다
    // (D3, `layout_integrity_detail`).
    if (key === 'layout_integrity_passed' && gate.layout_integrity_detail) {
      return gate.layout_integrity_detail;
    }
    return t(`gate.results.${key}.fail`);
  };

  const submitLabel = phase === 'checking'
    ? t('gate.checking')
    : forceMode
      ? t('gate.forceSubmit')
      : t('gate.submit');
  const isLive = solution.lifecycle === 'live';
  // 왜 못 누르는지 — 권한이 먼저고, 그다음이 상태다. **글자로 세운다**: 비활성 버튼
  // 하나만 두면 이유가 어디에도 없고(규칙 18), 툴팁만으로는 짚어 봐야 읽힌다.
  const submitReason = !canPromote ? t('gate.rbacCaption') : blockedReason;

  return (
    <Stack spacing={2} sx={{ maxWidth: 620 }} data-testid="solution-gate-panel">
      <Box>
        <Typography variant="body2" color="text.secondary" data-testid="gate-transition">
          {/* 재활성화(보관 → 라이브, ADR-020 롤백) · 승격(초안 → 라이브) · 이미 라이브 —
              셋을 갈라 말한다. 라이브에 「초안 → 라이브」를 세우면 화면이 거짓말을 한다. */}
          {isLive
            ? t('gate.transitionAlreadyLive')
            : solution.lifecycle === 'retired'
              ? t('gate.transitionReactivate')
              : t('gate.transitionPromote')}
        </Typography>
        {!isLive && (
          <Typography variant="body2" color="text.secondary">
            {t('gate.subtitle')}
          </Typography>
        )}
        <Typography variant="body2" color="text.secondary" data-testid="gate-candidate">
          {pinnedVersion
            ? t('gate.candidate', { name: backgroundName ?? '', version: pinnedVersion.version_no })
            : t('gate.candidateNone')}
        </Typography>
        <Typography variant="body2" color="text.secondary" data-testid="gate-overlay">
          {overlay.loading
            ? t('gate.overlayLoading')
            : t('gate.overlaySummary', {
                nodes: overlay.doc.nodes.length,
                links: overlay.doc.links.length,
                zones: overlay.doc.zones.length,
                equipments: overlay.doc.equipments.length,
              })}
        </Typography>
        <Typography variant="body2" color="text.secondary" data-testid="gate-software">
          {pinnedSoftware.length > 0
            ? t('gate.softwareSummary', { names: pinnedSoftware.join(' · ') })
            : t('gate.softwareNone')}
        </Typography>
      </Box>

      {/* 대체 안내 — 배경당 단일 라이브(ADR-022). 자기 자신이 그 라이브면 대체할 것이
          없으므로 줄을 세우지 않는다. */}
      {!isLive && (
        <Stack
          direction="row"
          spacing={1}
          alignItems="center"
          sx={{ p: 1.25, borderRadius: 1, bgcolor: 'action.hover' }}
          data-testid="gate-replace"
        >
          <SwapHorizIcon fontSize="small" color="action" />
          <Typography variant="body2" color="text.secondary">
            {currentLive ? t('gate.replaceLive', { name: currentLive.name }) : t('gate.firstLive')}
          </Typography>
        </Stack>
      )}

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
        {/* 판정이 언제 것인지 말한다 — 기록은 스냅샷이고, 그 사이 구성이 바뀌었을 수 있다. */}
        <Typography variant="caption" color="text.disabled" data-testid="gate-verdict-age">
          {!verdict
            ? t('gate.neverRun')
            : verdict.historic
              ? // 라이브에는 「승격을 실행할 때 다시 검증합니다」가 닿을 곳이 없다 —
                // 실행 줄 자체가 없으므로 시각만 적는다.
                t(isLive ? 'gate.verdictAt' : 'gate.lastVerdict', {
                  when: new Date(verdict.gate.created_at).toLocaleString(i18n.language),
                })
              : t('gate.justRan')}
        </Typography>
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

      {/* 이미 라이브면 실행 줄이 없다 — 규칙 18 의 「못 쓰면 보이되 비활성」은 **막힌**
          경우의 규칙이고, 여기는 할 일이 끝난 경우다. 초안으로 되돌리는 길도 없다
          (라이브는 복사해서 고친다). 맨 윗줄이 이미 그 사실을 말하고 있다. */}
      {!isLive && (
      <Stack direction="row" spacing={1.5} alignItems="center" flexWrap="wrap" useFlexGap>
        <GateAction reason={submitReason}>
          <Button
            variant="contained"
            color={forceMode ? 'warning' : 'primary'}
            // `canSubmit` 이 이미 검증 중을 거른다(`idle` 또는 실패 후 강제 조건).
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
            {submitLabel}
          </Button>
        </GateAction>
        {/* 권한 안내는 **권한이 없을 때만** 선다 — 늘 세워 두면 관리자가 상태 때문에 못
            누를 때도 「권한이 없어서」로 읽힌다(#198 스크린샷). */}
        {submitReason && (
          <Typography variant="body2" color="text.secondary" data-testid="gate-blocked-reason">
            {submitReason}
          </Typography>
        )}
      </Stack>
      )}
    </Stack>
  );
}

/** 잠긴 버튼은 사유를 툴팁으로 든다 — 상세 머리의 `HeaderAction` 과 같은 관용구. */
function GateAction({
  reason,
  children,
}: {
  reason: string | null;
  children: ReactElement;
}) {
  if (!reason) return children;
  return (
    <Tooltip title={reason} placement="bottom">
      <span style={{ display: 'inline-flex' }}>{children}</span>
    </Tooltip>
  );
}
