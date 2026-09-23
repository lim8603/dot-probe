import { useCallback, useEffect, useState, type ReactElement } from 'react';
import {
  Alert,
  Box,
  Button,
  Checkbox,
  Chip,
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
  HourglassEmpty as HourglassEmptyIcon,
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
import { GATE_GROUPS } from './solutionMeta';
import { useMapVersion } from './useMapVersions';
import { useOverlayDocument } from '../layout/useOverlayDocument';
import { asStringArray } from '../master/capabilityList';
import { formatDateTime } from '../../lib/dateFormat';
import { fs } from '../../theme/tokens';

type Solution = components['schemas']['Solution'];
type PromoteOutcome = components['schemas']['PromoteOutcome'];
type PromotionGate = components['schemas']['PromotionGate'];
type CheckResult = components['schemas']['CheckResult'];
type CheckSpec = components['schemas']['CheckSpec'];
type GateWaiver = components['schemas']['GateWaiver'];
type SwPackage = components['schemas']['SwPackage'];

interface Props {
  solution: Solution;
  /** 핀한 배경 이름 — 후보 줄 「핀한 배경: 이름 · v{n}」(#195 11.4). 버전은 이 조각이 읽는다. */
  backgroundName: string | null;
  /** `solution:promote` — 없으면 판정만 읽는다(실행 버튼은 보이되 잠긴다). 예외 허용도 같은 권한이다(ADR-075). */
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

/** 체크리스트 한 행 — 판정 전에는 카탈로그 항목만, 판정 뒤에는 기록된 결과다. */
interface Row {
  key: string;
  group: CheckSpec['group'];
  severity: CheckSpec['severity'];
  result: CheckResult | null;
}

function waiversOf(solution: Solution): GateWaiver[] {
  return Array.isArray(solution.gate_waivers) ? (solution.gate_waivers as GateWaiver[]) : [];
}

/**
 * Promotion Gate 패널 (TASK-058E · ADR-020 / **탭으로 이전 — Master #198** / **검사 목록 — ADR-075**).
 *
 * 게이트 = 검증 + 전환(빌드 단계 없음) — 서버 `POST /promote` 가 검사 평가와 라이브
 * 스위칭을 원자로 수행하므로 「승격 실행」이 곧 검증 실행이다. 그래서 **검증만 미리
 * 돌려 보는 길은 없다**. 대신 이 패널은 열릴 때 `GET /promotion-gates` 로 **지난 판정
 * 기록**을 읽어 체크리스트를 채운다 — 다이얼로그였을 때는 창을 열기 전까지 아무것도
 * 알 수 없었고, 그것이 탭으로 옮긴 이유다.
 *
 * 체크리스트는 서버 카탈로그(`GET /promotion-gate-catalog`)가 든다 — 항목이 늘어도 화면
 * 코드는 그대로다. 결과는 통과 · 실패 · **미실행**(엔진이나 재료가 없어 보지 않았다 —
 * 초록불이 아니다) · **예외**(이 솔루션이 그 검사를 예외로 두었다) 넷 중 하나다.
 *
 * 기록은 **그 시점의 스냅샷**이다. 구성이 그 뒤로 바뀌었으면 지금 상태가 아니므로,
 * 판정 시각을 함께 적고 다시 검증된다는 것을 말한다(색만으로 말하지 않기 · 규칙 19).
 *
 * 실패하면 게이트 기록(체크별 결과)이 반환되어 실패 행 표시 + 강제 승인(사유 필수 +
 * 확인 체크, BR-SOL-03) 경로가 열린다. 실패 행 하나만 예외로 둘 수도 있다(ADR-075 결정 4
 * — 좁은 링크 하나 때문에 전체를 강제 승인하지 않는다). 둘 다 Administrator.
 */
export default function PromotionGatePanel({
  solution,
  backgroundName,
  canPromote,
  blockedReason,
  swPackages,
  onPromoted,
}: Props) {
  const { t } = useTranslation('solution');
  const { t: tCommon } = useTranslation('common');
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
  const [catalog, setCatalog] = useState<CheckSpec[]>([]);
  // 이 솔루션의 예외 — 프롭에서 시작하고, 예외를 쓰면 서버가 돌려준 솔루션으로 갱신한다.
  const [waivers, setWaivers] = useState<GateWaiver[]>(() => waiversOf(solution));
  const [waiving, setWaiving] = useState<{ key: string; reason: string } | null>(null);
  const [reason, setReason] = useState('');
  const [ack, setAck] = useState(false);
  const [requestError, setRequestError] = useState<string | null>(null);
  // 현장(배경)당 단일 라이브 — 전환으로 대체될 현재 라이브를 안내한다.
  const [currentLive, setCurrentLive] = useState<Solution | null>(null);

  useEffect(() => {
    setWaivers(waiversOf(solution));
  }, [solution]);

  useEffect(() => {
    let cancelled = false;
    void apiClient
      .get<CheckSpec[]>('/promotion-gate-catalog')
      .then((specs) => {
        if (!cancelled) setCatalog(specs);
      })
      .catch(() => {
        /* 카탈로그는 판정 전 미리보기 — 없으면 판정 기록이 채운다 */
      });
    return () => {
      cancelled = true;
    };
  }, []);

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

  // 행 = 판정 기록이 있으면 그 목록, 없으면 카탈로그(결과 없음). 그룹 순서는 J6 다섯 칸.
  const rows: Row[] = gate
    ? gate.checks.map((c) => ({ key: c.key, group: c.group, severity: c.severity, result: c }))
    : catalog.map((s) => ({ key: s.key, group: s.group, severity: s.severity, result: null }));
  const groups = GATE_GROUPS.map((group) => ({
    group,
    rows: rows.filter((r) => r.group === group),
  })).filter((g) => g.rows.length > 0);

  const failedChecks = gate
    ? gate.checks.filter((c) => c.status === 'failed' && c.severity === 'blocking')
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
          // 성공 뒤에도 행이 「검증 진행 중…」에 머물던 결함 — 판정은 끝났다.
          setPhase('idle');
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

  const checkName = (key: string) => t(`gate.checks.${key}`, { defaultValue: key });

  const submitWaiver = useCallback(async () => {
    if (!waiving || waiving.reason.trim().length === 0) return;
    setRequestError(null);
    try {
      const updated = await apiClient.put<Solution>(
        `/solutions/${solution.id}/gate-waivers/${waiving.key}`,
        { reason: waiving.reason.trim() },
      );
      setWaivers(waiversOf(updated));
      dispatch(
        notificationEnqueued(t('gate.waived', { name: checkName(waiving.key) }), 'success'),
      );
      setWaiving(null);
      // 예외는 판정의 입력을 바꿨다 — 강제 승인 경로를 닫고 보통 실행으로 되돌린다.
      // 방금 실패한 행이 예외가 됐으니 다음 판정은 그 행 없이 다시 서야 한다.
      setPhase('idle');
      setReason('');
      setAck(false);
    } catch (error) {
      setRequestError(error instanceof Error ? error.message : String(error));
    }
    // checkName 은 t 위에 선 순수 함수 — 의존성은 t 로 충분하다.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [waiving, solution.id, dispatch, t]);

  const removeWaiver = useCallback(
    async (key: string) => {
      setRequestError(null);
      try {
        const updated = await apiClient.del<Solution>(
          `/solutions/${solution.id}/gate-waivers/${key}`,
        );
        setWaivers(waiversOf(updated));
        dispatch(notificationEnqueued(t('gate.unwaived', { name: checkName(key) }), 'success'));
        setPhase('idle');
      } catch (error) {
        setRequestError(error instanceof Error ? error.message : String(error));
      }
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [solution.id, dispatch, t],
  );

  const checkIcon = (row: Row) => {
    if (phase === 'checking') return <CircularProgress size={18} />;
    if (!row.result) return <ScheduleIcon fontSize="small" color="disabled" />;
    switch (row.result.status) {
      case 'passed':
        return <CheckCircleOutlineIcon fontSize="small" color="success" />;
      case 'failed':
        return (
          <CancelOutlinedIcon
            fontSize="small"
            color={row.severity === 'blocking' ? 'error' : 'warning'}
          />
        );
      case 'waived':
        return <LockOpenIcon fontSize="small" color="warning" />;
      case 'skipped':
      default:
        // 미실행은 회색 모래시계 — 초록불이 아니다(ADR-075). 판정 전(시계)과 구분된다.
        return <HourglassEmptyIcon fontSize="small" color="disabled" />;
    }
  };

  const checkSecondary = (row: Row): string | undefined => {
    if (phase === 'checking') return t('gate.checkRunning');
    // 판정 전에는 둘째 줄을 비운다 — 행마다 같은 말을 반복하는 대신 체크리스트
    // 아래 한 줄이 「아직 판정한 적이 없습니다」를 한 번 말한다(#198 스크린샷).
    if (!row.result) return undefined;
    const { status, detail, waiver_reason } = row.result;
    const statusWord = t(`gate.status.${status}`);
    switch (status) {
      case 'passed':
        return t(`gate.results.${row.key}.pass`, { defaultValue: statusWord });
      case 'waived':
        // 실패 사유와 예외 사유를 둘 다 적는다 — 무엇을 눈감았는지가 기록이다.
        return [detail, waiver_reason ? t('gate.waiverReason', { reason: waiver_reason }) : null]
          .filter(Boolean)
          .join(' · ');
      case 'skipped':
        // 옛 기록은 작업 식별자(「MS-006 — …」)를 싣는다 — 화면 낱말로 다시 쓴다(규칙 37).
        if (!detail) return statusWord;
        return `${statusWord} — ${/MS-\d+/.test(detail) ? t('gate.skippedNoEngine') : detail}`;
      case 'failed':
      default:
        // 서버가 사유를 적어 보냈으면 그것을 보여준다 — 도달 불가 노드 이름처럼
        // 고칠 자리를 가리키는 정보는 요약문으로 대체할 수 없다(D3).
        return detail ? `${statusWord} — ${detail}` : statusWord;
    }
  };

  const secondaryColor = (row: Row) => {
    if (!row.result || phase === 'checking') return 'text.secondary';
    if (row.result.status === 'failed') return row.severity === 'blocking' ? 'error' : 'warning.main';
    if (row.result.status === 'waived') return 'warning.main';
    return 'text.secondary';
  };

  const submitLabel = phase === 'checking'
    ? t('gate.checking')
    : forceMode
      ? t('gate.forceSubmit')
      : t('gate.submit');
  const isLive = solution.lifecycle === 'live';
  // 종합 판정 — 검증 중이거나 판정이 없으면 「판정 전」, 막는 실패가 있으면 「승격 차단됨」.
  const overall: 'none' | 'blocked' | 'passed' =
    phase === 'checking' || !gate ? 'none' : failedChecks.length > 0 ? 'blocked' : 'passed';
  // 왜 못 누르는지 — 권한이 먼저고, 그다음이 상태다. **글자로 세운다**: 비활성 버튼
  // 하나만 두면 이유가 어디에도 없고(규칙 18), 툴팁만으로는 짚어 봐야 읽힌다.
  const submitReason = !canPromote ? t('gate.rbacCaption') : blockedReason;
  // 예외는 라이브가 아닐 때, 권한이 있을 때만 — 라이브의 게이트는 이미 기록이다.
  const canWaive = canPromote && !isLive;

  return (
    <Stack spacing={2} useFlexGap data-testid="solution-gate-panel">
      {/* 머리 = 전이(eyebrow) + 종합 판정 칩 — 이름은 상세 머리가 이미 든다. */}
      <Stack direction="row" alignItems="flex-start" spacing={1}>
        <Box sx={{ flex: 1, minWidth: 0 }}>
          <Typography variant="caption" color="text.secondary" fontWeight={600} component="div" data-testid="gate-transition">
            {/* 재활성화(보관 → 라이브, ADR-020 롤백) · 승격(초안 → 라이브) · 이미 라이브 —
                셋을 갈라 말한다. 라이브에 「초안 → 라이브」를 세우면 화면이 거짓말을 한다. */}
            {isLive
              ? t('gate.transitionAlreadyLive')
              : solution.lifecycle === 'retired'
                ? t('gate.transitionReactivate')
                : t('gate.transitionPromote')}
          </Typography>
        </Box>
        <Chip
          variant="outlined"
          color={overall === 'blocked' ? 'error' : overall === 'passed' ? 'success' : 'default'}
          label={t(`gate.overall.${overall}`)}
          data-testid="gate-overall"
        />
      </Stack>

      {/* 대상 요약(🧭 5차) — 칸 셋. 사람이 읽는 값만: 배경 「이름 · v」(해시 없음) · 오버레이 넷 · 소프트웨어 이름. */}
      <Box>
        <Typography variant="subtitle2" sx={{ mb: 1 }}>
          {t('gate.summary.title')}
        </Typography>
        <Box sx={{ display: 'grid', gridTemplateColumns: { xs: '1fr', sm: 'repeat(3, minmax(0, 1fr))' }, gap: 1 }}>
          {[
            {
              label: t('gate.summary.background'),
              testId: 'gate-candidate',
              value: pinnedVersion
                ? t('gate.candidate', { name: backgroundName ?? '', version: pinnedVersion.version_no })
                : t('gate.candidateNone'),
            },
            {
              label: t('gate.summary.overlay'),
              testId: 'gate-overlay',
              value: overlay.loading
                ? t('gate.overlayLoading')
                : t('gate.overlaySummary', {
                    nodes: overlay.doc.nodes.length,
                    links: overlay.doc.links.length,
                    zones: overlay.doc.zones.length,
                    equipments: overlay.doc.equipments.length,
                  }),
            },
            {
              label: t('gate.summary.software'),
              testId: 'gate-software',
              value: pinnedSoftware.length > 0 ? t('gate.softwareSummary', { names: pinnedSoftware.join(' · ') }) : t('gate.softwareNone'),
            },
          ].map((cell) => (
            <Box key={cell.testId} sx={{ px: 1.5, py: 1, border: 1, borderColor: 'divider', borderRadius: 1, minWidth: 0 }}>
              <Typography variant="caption" color="text.secondary" component="div">
                {cell.label}
              </Typography>
              <Typography variant="body2" fontWeight={600} noWrap title={cell.value} data-testid={cell.testId}>
                {cell.value}
              </Typography>
            </Box>
          ))}
        </Box>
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
        <Typography variant="subtitle2">{t('gate.checklist')}</Typography>
        {groups.map(({ group, rows: groupRows }) => (
          <Box key={group} sx={{ mb: 0.5 }} data-testid={`gate-group-${group}`}>
            <Typography variant="caption" color="probe.textFaint" sx={{ display: 'block', mt: 0.5 }}>
              {t(`gate.groups.${group}`)}
            </Typography>
            <List dense disablePadding>
              {groupRows.map((row) => {
                const waiver = waivers.find((w) => w.key === row.key) ?? null;
                const failedNow = row.result?.status === 'failed' && row.severity === 'blocking';
                const showWaive = canWaive && failedNow && !waiver && phase !== 'checking';
                return (
                  <ListItem
                    key={row.key}
                    disableGutters
                    data-testid={`gate-check-${row.key}`}
                    secondaryAction={
                      showWaive ? (
                        <Button
                          color="warning"
                          onClick={() => setWaiving({ key: row.key, reason: '' })}
                        >
                          {t('gate.waive')}
                        </Button>
                      ) : waiver && canWaive ? (
                        <Button onClick={() => void removeWaiver(row.key)}>
                          {t('gate.unwaive')}
                        </Button>
                      ) : undefined
                    }
                  >
                    {/* 판정 글리프는 36px 원 안에 선다(시안) — 글리프 자체는 icon-map 그대로. */}
                    <ListItemIcon sx={{ minWidth: 48 }}>
                      <Box
                        sx={{
                          width: 36,
                          height: 36,
                          borderRadius: '50%',
                          bgcolor: 'probe.bgSubtle',
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'center',
                        }}
                      >
                        {checkIcon(row)}
                      </Box>
                    </ListItemIcon>
                    <ListItemText
                      primary={
                        row.severity === 'advisory' ? (
                          // 경고 항목 = 이름 + 작은 회색 칩(뜻은 툴팁) — 행마다 같은 문장을 되풀이하지 않는다.
                          <Stack direction="row" alignItems="center" spacing={0.75} component="span">
                            <span>{checkName(row.key)}</span>
                            <Tooltip title={t('gate.advisoryHint')}>
                              <Chip component="span" label={t('gate.advisory')} sx={{ height: 18, fontSize: fs.badge, fontWeight: 700 }} />
                            </Tooltip>
                          </Stack>
                        ) : (
                          checkName(row.key)
                        )
                      }
                      secondary={
                        // 예외를 방금 등록했는데 판정은 아직 옛것이면 — 다음 판정부터
                        // 적용된다는 것을 그 행에서 말한다.
                        waiver && row.result?.status !== 'waived'
                          ? [checkSecondary(row), t('gate.waiverPending')].filter(Boolean).join(' · ')
                          : checkSecondary(row)
                      }
                      slotProps={{ secondary: { color: secondaryColor(row) } }}
                    />
                  </ListItem>
                );
              })}
            </List>
          </Box>
        ))}
        {/* 판정이 언제 것인지 말한다 — 기록은 스냅샷이고, 그 사이 구성이 바뀌었을 수 있다. */}
        <Typography variant="caption" color="probe.textFaint" data-testid="gate-verdict-age">
          {!verdict
            ? t('gate.neverRun')
            : verdict.historic
              ? // 라이브에는 「승격을 실행할 때 다시 검증합니다」가 닿을 곳이 없다 —
                // 실행 줄 자체가 없으므로 시각만 적는다.
                t(isLive ? 'gate.verdictAt' : 'gate.lastVerdict', {
                  when: formatDateTime(verdict.gate.created_at),
                })
              : t('gate.justRan')}
        </Typography>
      </Box>

      {waiving && (
        <Alert
          severity="warning"
          icon={false}
          sx={{ '& .MuiAlert-message': { width: '100%' } }}
          data-testid="gate-waive-form"
        >
          <Typography variant="subtitle2">{checkName(waiving.key)}</Typography>
          <Typography variant="body2" sx={{ mb: 1.5 }}>
            {t('gate.waiveCaption')}
          </Typography>
          <TextField
            label={t('gate.waiveReason')}
            required
            multiline
            minRows={2}
            fullWidth
            value={waiving.reason}
            onChange={(e) => setWaiving({ key: waiving.key, reason: e.target.value })}
          />
          <Stack direction="row" spacing={1} sx={{ mt: 1 }}>
            <Button
              variant="contained"
              color="warning"
              disabled={waiving.reason.trim().length === 0}
              onClick={() => void submitWaiver()}
            >
              {t('gate.waiveConfirm')}
            </Button>
            <Button variant="outlined" color="inherit" onClick={() => setWaiving(null)}>
              {tCommon('action.cancel')}
            </Button>
          </Stack>
        </Alert>
      )}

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
      // 실행 줄 = 스크롤 영역 바닥에 붙는 푸터(시안) — 안내 글 왼쪽 · 버튼 오른쪽. 스크롤 칸의 좌우 여백까지 덮는다.
      <Stack
        direction="row"
        spacing={1.5}
        alignItems="center"
        data-testid="gate-footer"
        sx={{
          position: 'sticky',
          bottom: 0,
          zIndex: 1,
          mx: -2.5,
          px: 2.5,
          py: 1.5,
          borderTop: 1,
          borderColor: 'divider',
          bgcolor: 'background.paper',
        }}
      >
        {/* 권한 · 상태 사유는 **막혔을 때만** 선다 — 늘 세워 두면 관리자가 상태 때문에 못 누를 때도
            「권한이 없어서」로 읽힌다(#198). 막히지 않았으면 이 실행이 무엇을 하는지 한 줄. */}
        <Typography
          variant="body2"
          color="text.secondary"
          sx={{ flex: 1, minWidth: 0 }}
          data-testid={submitReason ? 'gate-blocked-reason' : undefined}
        >
          {submitReason ?? t('gate.subtitle')}
        </Typography>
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
