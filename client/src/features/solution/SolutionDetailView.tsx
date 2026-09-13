import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  Alert,
  Autocomplete,
  Box,
  Button,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  IconButton,
  Link,
  Menu,
  MenuItem,
  Paper,
  Stack,
  Tab,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  Tabs,
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import { ArrowBack as ArrowBackIcon, ArrowUpward as ArrowUpwardIcon, ContentCopy as ContentCopyIcon, Edit as EditIcon, Lock as LockOutlinedIcon, PlayArrow as PlayArrowIcon, PushPin as PushPinOutlinedIcon, Restore as RestoreIcon, Stop as StopIcon } from '../../components/icons';
import { useTranslation } from 'react-i18next';
import { useNavigate, useParams } from 'react-router-dom';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../../features/ui/uiSlice';
import { apiClient, buildPageQuery, type ApiResponse } from '../../api/client';
import { ApiError, type Paged } from '../../api/types';
import { type components } from '../../api/types';
import { asStringArray } from '../master/capabilityList';
import { usePermission } from '../auth/usePermission';
import PromotionGateDialog from './PromotionGateDialog';
import VersionLineagePanel from './VersionLineagePanel';
import { isRunning, lifecycleChip, shortHash } from './solutionMeta';
import { RunModeSegment, SimulatorSelect } from './RunModeFields';
import { type SwInstanceRow, runModeOf, simulatorName, useSimulatorCandidates } from './runMode';
import { downloadBlob, fileNameSafe } from '../../components/master/downloadFile';

const SHEET_FORMATS = ['json', 'csv', 'xlsx'] as const;
type SheetFormat = (typeof SHEET_FORMATS)[number];

/**
 * 헤더 액션 한 칸 — `reason` 이 있으면 툴팁으로 말한다(#195 D8: 잠긴 버튼의 사유는 그 자리에).
 * MUI Tooltip 은 잠긴 버튼에 이벤트가 안 닿으므로 `span` 으로 감싼다. `asHint` 는 잠기지 않은 버튼의 보조 설명.
 */
function HeaderAction({ reason, asHint, children }: { reason: string | null; asHint?: boolean; children: React.ReactElement }) {
  if (!reason) return children;
  return (
    <Tooltip title={reason} placement="bottom" describeChild={asHint}>
      <span style={{ display: 'inline-flex' }}>{children}</span>
    </Tooltip>
  );
}
import { useMapVersion, useMapVersions } from './useMapVersions';
import { useOverlayDocument } from '../layout/useOverlayDocument';
import { type Protocol } from '../master/useProtocols';

type Solution = components['schemas']['Solution'];
type UpdateSolution = components['schemas']['UpdateSolution'];
type BackgroundMap = components['schemas']['Map'];
type SwPackage = components['schemas']['SwPackage'];
type RobotModel = components['schemas']['RobotModel'];
type AuditEntry = components['schemas']['AuditEntry'];

type TabKey = 'composition' | 'robots' | 'policies' | 'history';

/** 로봇 배정 행 — Draft=모델+수량(시뮬), Live=모델+인스턴스(실물 매핑). */
interface AssignmentRow {
  model_id: string;
  count?: number;
  instances?: string[];
}

function parseAssignments(value: unknown): AssignmentRow[] {
  if (!Array.isArray(value)) return [];
  return value.flatMap((item) => {
    if (typeof item !== 'object' || item === null) return [];
    const row = item as Record<string, unknown>;
    if (typeof row.model_id !== 'string') return [];
    return [
      {
        model_id: row.model_id,
        count: typeof row.count === 'number' ? row.count : undefined,
        instances: Array.isArray(row.instances)
          ? row.instances.filter((v): v is string => typeof v === 'string')
          : undefined,
      },
    ];
  });
}


/**
 * 솔루션 상세 — 탭 레이아웃 아키타입 (TASK-058E, J5 시안 / ui_spec §3.1.2 상세 행).
 *
 * 헤더 밴드 = 이름 + 승격 축 배지 + 실행 축 칩(Live만) + 배경 핀(@해시) + 액션.
 * lifecycle 문법: Draft = 편집+승격 / Live = 운영 액션+정의 잠금(복사 후 수정,
 * 로봇 배정만 예외) / Retired = 전부 읽기 전용 + 재활성화(롤백 = 재승격).
 * "배경 업데이트"(명시적 재핀)는 도메인 규칙(ADR-020 Live 불변)에 따라 Draft
 * 전용으로 렌더한다 — J5 시안의 Live 노출은 도메인 규칙이 우선한다(#092).
 */
export default function SolutionDetailView() {
  const { id = '' } = useParams();
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const navigate = useNavigate();
  const dispatch = useAppDispatch();
  const canWrite = usePermission('solution:write');
  // start/stop 은 운영 액션 — Manager 도 허용(솔루션 편집 불가여도). 서버
  // require_solution_operate 와 1:1 (#101 Sage: canWrite 게이팅이 미러 깨짐).
  const canOperate = usePermission('solution:operate');
  const canPromote = usePermission('solution:promote');

  const [solution, setSolution] = useState<Solution | null>(null);
  const [etag, setEtag] = useState<string | null>(null);
  const [map, setMap] = useState<BackgroundMap | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [tab, setTab] = useState<TabKey>('composition');
  const [busy, setBusy] = useState(false);

  const [gateOpen, setGateOpen] = useState(false);
  const [lineageOpen, setLineageOpen] = useState(false);
  const [repinOpen, setRepinOpen] = useState(false);
  const [sheetAnchor, setSheetAnchor] = useState<HTMLElement | null>(null);
  const [sheetBusy, setSheetBusy] = useState(false);

  // 연동 참조표(TASK-178 S0 ③ · #195 D9 초안도) — 서버 바이트를 그대로 파일로. 이름은 솔루션 이름을 따른다.
  const exportSheet = useCallback(
    async (format: SheetFormat) => {
      if (!solution) return;
      setSheetAnchor(null);
      setSheetBusy(true);
      try {
        const blob = await apiClient.getBlob(
          `/solutions/${solution.id}/reference-sheet?format=${format}`,
        );
        downloadBlob(`reference-sheet-${fileNameSafe(solution.name)}.${format}`, blob);
      } catch (e) {
        dispatch(
          notificationEnqueued(e instanceof ApiError ? e.message : t('detail.referenceSheetFailed'), 'error'),
        );
      } finally {
        setSheetBusy(false);
      }
    },
    [solution, dispatch, t],
  );

  const toast = useCallback(
    (message: string, severity: 'success' | 'error' | 'warning') =>
      dispatch(notificationEnqueued(message, severity)),
    [dispatch],
  );

  // 라우트가 바뀐 뒤(예: 복사 → 새 상세로 이동) 지연 도착한 구 응답이 새
  // 화면을 덮지 않도록, load 는 자신이 뜬 시점의 id 가 여전히 현재일 때만
  // 상태를 반영한다.
  const idRef = useRef(id);
  useEffect(() => {
    idRef.current = id;
  }, [id]);

  const load = useCallback(async () => {
    try {
      const { data, etag: nextEtag } = await apiClient.getWithMeta<Solution>(`/solutions/${id}`);
      if (idRef.current !== id) return null;
      setSolution(data);
      setEtag(nextEtag);
      setLoadError(null);
      return data;
    } catch (error) {
      if (idRef.current === id) {
        setLoadError(error instanceof Error ? error.message : String(error));
      }
      return null;
    }
  }, [id]);

  useEffect(() => {
    void load().then((data) => {
      if (!data) return;
      void apiClient
        .get<BackgroundMap>(`/maps/${data.map_id}`)
        .then(setMap)
        .catch(() => {
          /* 배경 이름은 보조 표기 — 해시만으로도 성립 */
        });
    });
  }, [load]);

  // 탭 사전(소프트웨어·로봇 모델)은 해당 탭 첫 활성화 때 로드하고, 성공하면
  // 상세 수명 동안 재사용한다 — 탭 전환 리마운트마다 재조회하지 않는다(#092
  // 리뷰 백로그). 실패는 null 로 남겨 탭 재진입 때 재시도한다 — 1회 실패가
  // 세션 내내 빈 사전으로 굳지 않게(구 per-tab 자가회복 보존, #093 Sage 리뷰).
  // 로봇 모델은 로봇 탭 전용이라 미방문 시 조회 자체가 없다.
  const [swPackages, setSwPackages] = useState<SwPackage[] | null>(null);
  // 규약 사전 — 「규약 핀」 행이 id 를 이름으로 읽는다 (ADR-063). SW 사전과 같은 수명.
  const [protocols, setProtocols] = useState<Protocol[] | null>(null);
  const [models, setModels] = useState<RobotModel[] | null>(null);
  useEffect(() => {
    if (tab !== 'composition' || swPackages !== null) return;
    let cancelled = false;
    void apiClient
      .get<Paged<SwPackage>>(`/sw-packages${buildPageQuery({ page: 0, pageSize: 100, filters: {} })}`)
      .then((paged) => {
        if (!cancelled) setSwPackages(paged.items);
      })
      .catch(() => {
        /* SW 사전 실패 시 id 로만 표기 — 탭 재진입 때 재시도 */
      });
    return () => {
      cancelled = true;
    };
  }, [tab, swPackages]);
  useEffect(() => {
    if (tab !== 'composition' || protocols !== null) return;
    let cancelled = false;
    void apiClient
      .get<Paged<Protocol>>(`/protocols${buildPageQuery({ page: 0, pageSize: 100, filters: {} })}`)
      .then((paged) => {
        if (!cancelled) setProtocols(paged.items);
      })
      .catch(() => {
        /* 규약 사전 실패 시 id 로만 표기 — 탭 재진입 때 재시도 */
      });
    return () => {
      cancelled = true;
    };
  }, [tab, protocols]);
  useEffect(() => {
    if (tab !== 'robots' || models !== null) return;
    let cancelled = false;
    void apiClient
      .get<Paged<RobotModel>>(`/robot-models${buildPageQuery({ page: 0, pageSize: 100, filters: {} })}`)
      .then((paged) => {
        if (!cancelled) setModels(paged.items);
      })
      .catch(() => {
        /* 모델 사전 실패 시 id 로만 표기 — 탭 재진입 때 재시도 */
      });
    return () => {
      cancelled = true;
    };
  }, [tab, models]);

  /**
   * 서버 액션 공통 래퍼 — 성공 여부를 돌려준다.
   * 412 = 낙관 잠금 충돌(coding_convention) → 경고 토스트, 그 외 = 에러 토스트.
   * sync 모드가 성공 후 동기화를 명시한다(#093 Sage — null 컨벤션은 타입으로
   * 강제되지 않아 오용 함정):
   * - 'apply'  = 액션이 돌려준 갱신 엔티티+ETag 를 그대로 반영(재조회 왕복
   *              제거) — 서버가 ETag 를 반환하는 put/postWithMeta 호출에 쓴다
   *              (#101 ⑥부터 전이 응답도 ETag 반환).
   * - 'reload' = 재조회 동기화(기본).
   * - 'none'   = 화면을 떠나는 액션(복사 → 새 상세 이동), 구 화면 재조회 생략.
   * 실패 시에는 모드와 무관하게 재조회한다 — 상태와 ETag 를 재동기화해
   * 재시도가 연쇄 412 로 빠지지 않는다(#092 Sage 리뷰).
   */
  const act = useCallback(
    async (
      action: () => Promise<ApiResponse<Solution> | void>,
      successMessage: string,
      sync: 'apply' | 'reload' | 'none' = 'reload',
    ): Promise<boolean> => {
      setBusy(true);
      try {
        const result = await action();
        if (sync === 'apply' && result && result.etag && idRef.current === id) {
          setSolution(result.data);
          setEtag(result.etag);
        } else if (sync !== 'none') {
          await load();
        }
        toast(successMessage, 'success');
        return true;
      } catch (error) {
        if (error instanceof ApiError && error.status === 412) {
          toast(tc('crud.conflictTitle'), 'warning');
        } else {
          toast(error instanceof Error ? error.message : String(error), 'error');
        }
        await load();
        return false;
      } finally {
        setBusy(false);
      }
    },
    [toast, tc, load, id],
  );

  /** 정의(전체 치환 PUT) 저장 — ETag/updateBody 는 여기서만 다룬다. */
  const saveDefinition = useCallback(
    (patch: Partial<UpdateSolution>, successMessage: string): Promise<boolean> => {
      const current = solution;
      if (!current) return Promise.resolve(false);
      return act(
        () =>
          apiClient.putWithMeta<Solution>(
            `/solutions/${current.id}`,
            updateBody(current, patch),
            etag ? { ifMatch: etag } : undefined,
          ),
        successMessage,
        'apply',
      );
    },
    [act, solution, etag],
  );

  /**
   * 실행 모드 저장 (ADR-070 결정 2) — 전용 엔드포인트다. `update` 로는 바꿀 수 없고,
   * **라이브로 갈 때 서버가 시뮬레이터 둘을 비운다**(지시에 모호함이 없으므로 거절이
   * 아니라 정리). 초안에서만 열린다 — 그 뒤로는 승격 축이 프로파일을 정한다.
   */
  const saveProfile = useCallback(
    (profile: string, successMessage: string): Promise<boolean> => {
      const current = solution;
      if (!current) return Promise.resolve(false);
      return act(
        () =>
          apiClient.putWithMeta<Solution>(
            `/solutions/${current.id}/environment-profile`,
            { profile },
            etag ? { ifMatch: etag } : undefined,
          ),
        successMessage,
        'apply',
      );
    },
    [act, solution, etag],
  );

  // 시뮬레이터 후보는 **한 번만** 읽어 두 탭이 나눠 쓴다 — 배정 탭은 이름을 비추기만
  // 하고 고르지 않는다(실행 모드와 함께 구성 탭이 든다).
  const simulators = useSimulatorCandidates();

  /** 로봇 배정 저장 — draft·live 공용 전용 엔드포인트. */
  const saveAssignments = useCallback(
    (rows: AssignmentRow[], successMessage: string): Promise<boolean> => {
      const current = solution;
      if (!current) return Promise.resolve(false);
      return act(
        () =>
          apiClient.putWithMeta<Solution>(
            `/solutions/${current.id}/robot-assignments`,
            { robot_assignments: rows },
            etag ? { ifMatch: etag } : undefined,
          ),
        successMessage,
        'apply',
      );
    },
    [act, solution, etag],
  );

  if (loadError) {
    return (
      <Box sx={{ p: 2 }}>
        <Alert severity="error">{loadError}</Alert>
        <Button startIcon={<ArrowBackIcon />} onClick={() => void navigate('/solutions')} sx={{ mt: 2 }}>
          {t('detail.backToList')}
        </Button>
      </Box>
    );
  }
  if (!solution) {
    return (
      <Box sx={{ p: 4, display: 'flex', justifyContent: 'center' }}>
        <CircularProgress />
      </Box>
    );
  }

  const lifecycle = solution.lifecycle;
  const isDraft = lifecycle === 'draft';
  const isLive = lifecycle === 'live';
  const isRetired = lifecycle === 'retired';
  const running = isRunning(solution.state);
  const chip = lifecycleChip(lifecycle);

  // 전이 응답도 ETag 를 싣게 되어(#101 ⑥ — 서버 json_with_version_etag) 재조회
  // 없이 'apply' 로 직반영한다. If-Match 는 서버 전이 술어에 원자 탑재(#097 B4).
  const startStop = running
    ? () =>
        void act(
          () =>
            apiClient.postWithMeta<Solution>(
              `/solutions/${solution.id}/stop`,
              undefined,
              etag ? { ifMatch: etag } : undefined,
            ),
          t('detail.stopped'),
          'apply',
        )
    : () =>
        void act(
          () =>
            apiClient.postWithMeta<Solution>(
              `/solutions/${solution.id}/start`,
              undefined,
              etag ? { ifMatch: etag } : undefined,
            ),
          t('detail.started'),
          'apply',
        );

  const cloneSolution = () =>
    void act(
      async () => {
        const copy = await apiClient.post<Solution>(`/solutions/${solution.id}/clone`, {
          name: t('detail.cloneName', { name: solution.name }),
        });
        void navigate(`/solutions/${copy.id}`);
      },
      t('detail.cloned'),
      'none',
    );

  return (
    <Box sx={{ p: 2 }}>
      {/* ── 헤더 밴드 (J5) ── */}
      <Paper variant="outlined" sx={{ p: 2 }}>
        <Stack direction="row" spacing={2} alignItems="flex-start" justifyContent="space-between" flexWrap="wrap" useFlexGap>
          <Stack direction="row" spacing={1.25} alignItems="center" flexWrap="wrap" useFlexGap>
            <IconButton size="small" onClick={() => void navigate('/solutions')} aria-label={t('detail.backToList')}>
              <ArrowBackIcon fontSize="small" />
            </IconButton>
            <Typography variant="h6">{solution.name}</Typography>
            <Chip
              size="small"
              label={t(`solutions.lifecycle.${lifecycle}`, { defaultValue: lifecycle })}
              color={chip.color}
              variant={chip.variant}
              data-testid="solution-lifecycle-chip"
            />
            {isLive && (
              <Chip
                size="small"
                color={running ? 'success' : 'default'}
                variant="outlined"
                label={solution.state}
              />
            )}
            {/* 실행 모드 = 이 솔루션이 무엇을 켜는가(ADR-070) — 신원에 가까운 사실이라
                머리에 선다. 시뮬레이터 둘은 올리지 않는다: 그것은 구성이다.
                **승격된 솔루션에는 세우지 않는다** — 라이프사이클 칩이 이미 「라이브」라고
                말하고 있어, 같은 낱말의 칩 둘은 정보가 아니라 소음이다. */}
            {!isLive && (
              <Chip
                size="small"
                variant="outlined"
                label={t(`solutions.runMode.${runModeOf(solution.environment_profile)}`)}
                data-testid="solution-run-mode-chip"
              />
            )}
          </Stack>
          <Stack alignItems="flex-end" spacing={0.5}>
            {/*
             * #195 D8 — 권한이 없으면 숨기고, 상태 때문에 못 쓰면 **보이되 잠그고 사유를 툴팁**으로 말한다.
             * 그래서 라이브 · 보관에서도 「레이아웃 편집」이 보이고, 왜 안 되는지가 그 자리에 있다.
             */}
            <Stack direction="row" spacing={1} flexWrap="wrap" useFlexGap>
              {canPromote && (
                <HeaderAction
                  reason={running ? t('detail.reasons.running') : !isDraft && !isRetired ? t('detail.reasons.notDraft') : null}
                >
                  <Button
                    size="small"
                    variant="contained"
                    startIcon={isRetired ? <RestoreIcon /> : <ArrowUpwardIcon />}
                    disabled={busy || running || isLive}
                    onClick={() => setGateOpen(true)}
                  >
                    {isRetired ? t('detail.reactivate') : t('detail.promote')}
                  </Button>
                </HeaderAction>
              )}
              {canWrite && (
                <HeaderAction reason={isDraft ? null : t('detail.reasons.notDraft')}>
                  <Button
                    size="small"
                    variant="outlined"
                    startIcon={<EditIcon />}
                    disabled={busy || !isDraft}
                    onClick={() => void navigate(`/solutions/${solution.id}/layout`)}
                  >
                    {t('detail.editLayout')}
                  </Button>
                </HeaderAction>
              )}
              {canWrite && (
                <HeaderAction reason={isDraft ? null : t('detail.reasons.notDraft')}>
                  <Button size="small" variant="outlined" disabled={busy || !isDraft} onClick={() => setRepinOpen(true)}>
                    {t('detail.updateBackground')}
                  </Button>
                </HeaderAction>
              )}
              {canWrite && (
                <Button
                  size="small"
                  variant="outlined"
                  startIcon={<ContentCopyIcon />}
                  disabled={busy}
                  onClick={cloneSolution}
                >
                  {t('detail.clone')}
                </Button>
              )}
              {/* 참조표는 라이프사이클과 무관하게 낸다(#195 D9) — 초안은 시트 머리가 「승격 전」을 말한다. */}
              <HeaderAction reason={isDraft ? t('detail.referenceSheetHint') : null} asHint>
                <Button
                  size="small"
                  variant="outlined"
                  disabled={sheetBusy}
                  data-testid="solution-reference-sheet"
                  onClick={(e) => setSheetAnchor(e.currentTarget)}
                >
                  {t('detail.referenceSheet')}
                </Button>
              </HeaderAction>
              <Menu anchorEl={sheetAnchor} open={sheetAnchor !== null} onClose={() => setSheetAnchor(null)}>
                {SHEET_FORMATS.map((format) => (
                  <MenuItem key={format} onClick={() => void exportSheet(format)}>
                    {t(`detail.referenceSheetFormats.${format}`)}
                  </MenuItem>
                ))}
              </Menu>
              {canOperate && (
                <HeaderAction reason={isRetired ? t('detail.reasons.retired') : null}>
                  <Button
                    size="small"
                    variant="outlined"
                    color={running ? 'error' : 'primary'}
                    startIcon={running ? <StopIcon /> : <PlayArrowIcon />}
                    disabled={busy || isRetired}
                    onClick={startStop}
                  >
                    {running ? t('detail.stop') : t('detail.start')}
                  </Button>
                </HeaderAction>
              )}
            </Stack>
            <Typography variant="caption" color="text.secondary">
              {t('detail.rbacCaption')}
            </Typography>
          </Stack>
        </Stack>
        {/* 머리의 배경 핀 줄은 걷었다(마스터 1차 수정) — 같은 값이 구성 탭 첫 행에 선다. */}
      </Paper>

      {/* ── 탭 ── */}
      <Paper variant="outlined" sx={{ mt: 2 }}>
        <Tabs value={tab} onChange={(_, value: TabKey) => setTab(value)} sx={{ borderBottom: 1, borderColor: 'divider', px: 2 }}>
          <Tab value="composition" label={t('detail.tabs.composition')} />
          <Tab value="robots" label={t('detail.tabs.robots')} />
          <Tab value="policies" label={t('detail.tabs.policies')} />
          <Tab value="history" label={t('detail.tabs.history')} />
        </Tabs>
        <Box sx={{ p: 2 }}>
          {tab === 'composition' && (
            <CompositionTab
              solution={solution}
              map={map}
              swPackages={swPackages ?? []}
              protocols={protocols ?? []}
              editable={isDraft && canWrite}
              busy={busy}
              saveDefinition={saveDefinition}
              saveProfile={saveProfile}
              simulators={simulators}
              onOpenLineage={() => setLineageOpen(true)}
            />
          )}
          {tab === 'robots' && (
            <RobotsTab
              solution={solution}
              models={models ?? []}
              editable={(isDraft || isLive) && canWrite}
              busy={busy}
              saveAssignments={saveAssignments}
              simulators={simulators}
            />
          )}
          {tab === 'policies' && (
            <PoliciesTab
              solution={solution}
              editable={isDraft && canWrite}
              busy={busy}
              saveDefinition={saveDefinition}
            />
          )}
          {tab === 'history' && <HistoryTab solutionId={solution.id} version={solution.version} />}
        </Box>
      </Paper>

      {/* 다이얼로그 상태 리셋 = 열릴 때만 마운트(리마운트 관용구, lint set-state-in-effect 회피) */}
      {gateOpen && (
        <PromotionGateDialog
          solution={solution}
          backgroundName={map?.name ?? null}
          open
          onClose={() => setGateOpen(false)}
          onPromoted={() => void load()}
        />
      )}
      {lineageOpen && (
        <VersionLineagePanel
          map={map}
          pinnedHash={solution.world_pack_hash ?? null}
          open
          onClose={() => setLineageOpen(false)}
        />
      )}
      {repinOpen && (
        <RepinDialog
          solution={solution}
          open
          onClose={() => setRepinOpen(false)}
          saveDefinition={saveDefinition}
        />
      )}
    </Box>
  );
}

type SaveDefinitionFn = (
  patch: Partial<UpdateSolution>,
  successMessage: string,
) => Promise<boolean>;
type SaveAssignmentsFn = (rows: AssignmentRow[], successMessage: string) => Promise<boolean>;
type SaveProfileFn = (profile: string, successMessage: string) => Promise<boolean>;

/** 정의 전체 갱신 바디 — 서버 UpdateSolution은 전체 치환 계약이라 현재 값을 승계한다. */
function updateBody(solution: Solution, patch: Partial<UpdateSolution>): UpdateSolution {
  return {
    name: solution.name,
    robot_assignments: solution.robot_assignments,
    policy_json: solution.policy_json,
    sw_package_ids: solution.sw_package_ids,
    // 서버가 그대로 덮는 열들이라 **보내지 않으면 지워진다**(`map_version_id` 만
    // `COALESCE` 로 지켜진다). 시뮬레이터 둘이 합류하면서 이것이 값을 잃는 자리가
    // 됐다 — 조직 라벨은 그전부터 그랬다.
    organization_id: solution.organization_id,
    sim_order_sw_instance_id: solution.sim_order_sw_instance_id,
    sim_robot_sw_instance_id: solution.sim_robot_sw_instance_id,
    ...patch,
  };
}

// ── 구성 탭 — Run Bundle 핀 매니페스트 (J5) ─────────────────────────────

/** `solutions.protocol_pins` — 서버가 승격 때 쓰는 `[{ protocol_id, version }]`; 모양이 어긋난 항목은 버린다. */
function parseProtocolPins(value: unknown): Array<{ protocol_id: string; version: number }> {
  if (!Array.isArray(value)) return [];
  return value.flatMap((item) => {
    if (!item || typeof item !== 'object') return [];
    const pin = item as Record<string, unknown>;
    return typeof pin.protocol_id === 'string' && typeof pin.version === 'number'
      ? [{ protocol_id: pin.protocol_id, version: pin.version }]
      : [];
  });
}

function CompositionTab({
  solution,
  map,
  swPackages,
  protocols,
  editable,
  busy,
  saveDefinition,
  saveProfile,
  simulators,
  onOpenLineage,
}: {
  solution: Solution;
  map: BackgroundMap | null;
  swPackages: SwPackage[];
  protocols: Protocol[];
  editable: boolean;
  busy: boolean;
  saveDefinition: SaveDefinitionFn;
  saveProfile: SaveProfileFn;
  simulators: { items: SwInstanceRow[]; loading: boolean };
  onOpenLineage: () => void;
}) {
  const { t } = useTranslation('solution');
  const pinnedVersion = useMapVersion(solution.map_id, solution.map_version_id);

  // 오버레이는 ADR-020 합성 5요소 중 **솔루션이 유일하게 소유하고 편집하는**
  // 부분인데 매니페스트에서 빠져 있었다(#111 시안 대조). 배경·정책·SW 핀만
  // 보이면 "이 번들이 고정한 구성"을 읽고도 레이아웃을 그렸는지조차 알 수 없다.
  const overlay = useOverlayDocument(solution.id);
  // 다섯 객체 수 전부(#195 11.5) — 비었는지 판정도 같은 다섯으로.
  const overlayCounts = overlay.loading
    ? null
    : {
        nodes: overlay.doc.nodes.length,
        links: overlay.doc.links.length,
        zones: overlay.doc.zones.length,
        equipments: overlay.doc.equipments.length,
        ports: overlay.doc.ports.length,
      };
  const overlayEmpty =
    overlayCounts !== null && Object.values(overlayCounts).every((n) => n === 0);

  const pinnedIds = asStringArray(solution.sw_package_ids);
  // 규약 핀 (ADR-063 결정 6): 초안은 승격 때 오버레이 참조를 핀하므로 참조 수만 보이고,
  // 라이브·은퇴는 `{protocol_id, version}` 그대로 — 핀이 곧 스냅샷이다.
  const protocolPins = parseProtocolPins(solution.protocol_pins);
  const overlayProtocolRefs = [
    ...new Set(overlay.doc.ports.flatMap((p) => (p.direct_comm ? [p.direct_comm.protocol_id] : []))),
  ];
  const protocolName = (id: string) => protocols.find((p) => p.id === id)?.name ?? shortHash(id);
  const pinned = pinnedIds.map(
    (pid) => swPackages.find((p) => p.id === pid) ?? null,
  );
  const policyCount = useMemo(() => {
    const value = solution.policy_json;
    if (Array.isArray(value)) return value.length;
    if (value && typeof value === 'object') return Object.keys(value).length;
    return 0;
  }, [solution.policy_json]);

  const runMode = runModeOf(solution.environment_profile);
  // 실행 모드는 **초안에서만** 바뀐다(그 뒤로는 승격 축이 정한다) — 도는 중에도 잠긴다.
  const profileLocked = !editable || isRunning(solution.state) || busy;
  const simNames = [
    simulatorName(solution.sim_order_sw_instance_id, simulators.items),
    simulatorName(solution.sim_robot_sw_instance_id, simulators.items),
  ];

  const rows: Array<{ label: string; content: React.ReactNode }> = [
    {
      label: t('detail.manifest.runMode'),
      content: (
        <Stack spacing={0.75} sx={{ minWidth: 320 }} data-testid="solution-run-mode-row">
          <Stack direction="row" spacing={1} alignItems="center" flexWrap="wrap" useFlexGap>
            <RunModeSegment
              value={runMode}
              disabled={profileLocked}
              onChange={(next) => void saveProfile(next, t('solutions.runModeLabel'))}
            />
            {!editable && (
              <Typography variant="caption" color="text.disabled">
                {t('detail.manifest.runModeDraftOnly')}
              </Typography>
            )}
          </Stack>
          {/* 라이브로 넘기면 서버가 시뮬레이터를 비운다 — 누르기 전에 그 사실을 말한다. */}
          {!profileLocked && runMode === 'SIMULATION' && simNames.some(Boolean) && (
            <Typography variant="caption" color="text.disabled">
              {t('solutions.simulator.cleared')}
            </Typography>
          )}
          {runMode === 'SIMULATION' &&
            (editable ? (
              <Stack direction="row" spacing={1} flexWrap="wrap" useFlexGap>
                <SimulatorSelect
                  which="order"
                  value={solution.sim_order_sw_instance_id ?? ''}
                  items={simulators.items}
                  loading={simulators.loading}
                  disabled={busy}
                  onChange={(next) =>
                    void saveDefinition(
                      { sim_order_sw_instance_id: next || null },
                      t('solutions.simulator.order'),
                    )
                  }
                />
                <SimulatorSelect
                  which="robot"
                  value={solution.sim_robot_sw_instance_id ?? ''}
                  items={simulators.items}
                  loading={simulators.loading}
                  disabled={busy}
                  onChange={(next) =>
                    void saveDefinition(
                      { sim_robot_sw_instance_id: next || null },
                      t('solutions.simulator.robot'),
                    )
                  }
                />
              </Stack>
            ) : (
              <Typography variant="body2" color={simNames.some(Boolean) ? undefined : 'text.disabled'}>
                {simNames.some(Boolean)
                  ? simNames.map((n) => n ?? '—').join(' · ')
                  : t('detail.manifest.runModeSimulators')}
              </Typography>
            ))}
        </Stack>
      ),
    },
    {
      label: t('detail.manifest.background'),
      content: (
        <Stack direction="row" spacing={1} alignItems="center">
          <Typography variant="body2" data-testid="solution-background-pin">
            {map?.name ?? ''}{' '}
            {pinnedVersion && <Box component="span" data-testid="solution-pinned-version">v{pinnedVersion.version_no} </Box>}
            {/* 해시 = 승격 산출물(ADR-067): 라이브·보관만 갖고, 초안은 승격 때 생긴다 */}
            {solution.world_pack_hash ? (
              <Box component="span" sx={{ fontFamily: 'monospace', color: 'text.secondary' }}>
                @{shortHash(solution.world_pack_hash)}
              </Box>
            ) : (
              <Box component="span" sx={{ color: 'text.secondary' }} data-testid="solution-pack-pending">
                · {t('detail.manifest.packPending')}
              </Box>
            )}
          </Typography>
          <Link component="button" type="button" variant="body2" onClick={onOpenLineage}>
            {t('detail.manifest.viewLineage')}
          </Link>
        </Stack>
      ),
    },
    {
      label: t('detail.manifest.overlay'),
      content: overlayCounts === null ? (
        <Typography variant="body2" color="text.secondary">
          {t('detail.manifest.overlayLoading')}
        </Typography>
      ) : (
        <Typography variant="body2" color={overlayEmpty ? 'text.disabled' : undefined}>
          {overlayEmpty
            ? t('detail.manifest.overlayEmpty')
            : t('detail.manifest.overlayCounts', overlayCounts)}
        </Typography>
      ),
    },
    {
      label: t('detail.manifest.policies'),
      content: (
        <Typography variant="body2">
          {policyCount > 0
            ? t('detail.manifest.policyCount', { count: policyCount })
            : t('detail.manifest.noPolicies')}
        </Typography>
      ),
    },
    {
      label: t('detail.manifest.swPins'),
      content: editable ? (
        <Stack spacing={0.5} sx={{ minWidth: 320 }}>
          <Autocomplete
            multiple
            size="small"
            options={swPackages}
            getOptionLabel={(p) => p.name}
            isOptionEqualToValue={(a, b) => a.id === b.id}
            value={swPackages.filter((p) => pinnedIds.includes(p.id))}
            disabled={busy}
            onChange={(_, value) => {
              // Autocomplete 가 못 보는 핀(사전 100건 밖·사전 로드 실패)은
              // 저장 시 원본을 보존한다 — 058D capabilityList 와 동일 규칙.
              const known = new Set(swPackages.map((p) => p.id));
              const preserved = pinnedIds.filter((pid) => !known.has(pid));
              const next = [...new Set([...value.map((p) => p.id), ...preserved])];
              void saveDefinition({ sw_package_ids: next }, t('detail.manifest.swUpdated'));
            }}
            renderInput={(params) => (
              <TextField {...params} placeholder={t('detail.manifest.swPlaceholder')} />
            )}
          />
          {pinnedIds.some((pid) => !swPackages.some((p) => p.id === pid)) &&
            swPackages.length > 0 && (
              <Typography variant="caption" color="text.disabled">
                {t('detail.manifest.swPreserved', {
                  count: pinnedIds.filter((pid) => !swPackages.some((p) => p.id === pid)).length,
                })}
              </Typography>
            )}
        </Stack>
      ) : (
        <Stack direction="row" spacing={0.5} flexWrap="wrap" useFlexGap>
          {pinned.length === 0 && (
            <Typography variant="body2" color="text.disabled">
              {t('detail.manifest.noSwPins')}
            </Typography>
          )}
          {pinned.map((p, index) => (
            <Chip
              key={pinnedIds[index]}
              size="small"
              label={p ? p.name : shortHash(pinnedIds[index])}
            />
          ))}
        </Stack>
      ),
    },
    {
      label: t('detail.manifest.protocolPins'),
      // 시안 B: 초안의 칩은 라이브와 같은 자리·크기로 서되 **점선 테두리 + 「예정」** 을
      // 달고 행 끝에 「승격 시 head 버전으로 핀합니다」 — 미리보기이지 핀이 아니다.
      // 색으로 가르지 않는다(WCAG). 라이브·은퇴는 실선 `이름@v{n}`.
      content:
        solution.lifecycle === 'draft' ? (
          <Stack direction="row" spacing={0.75} alignItems="center" flexWrap="wrap" useFlexGap data-protocol-pins="draft">
            {overlayProtocolRefs.length === 0 && (
              <Typography variant="body2" color="text.disabled">
                {t('detail.manifest.protocolPinsDraftNone')}
              </Typography>
            )}
            {overlayProtocolRefs.map((id) => (
              <Chip
                key={id}
                size="small"
                variant="outlined"
                sx={{ borderStyle: 'dashed', color: 'text.secondary' }}
                label={
                  <>
                    <Box component="span" sx={{ fontSize: 11, fontWeight: 700, mr: 0.5 }}>
                      {t('detail.manifest.protocolPinsPlanned')}
                    </Box>
                    {protocolName(id)}
                  </>
                }
              />
            ))}
            {overlayProtocolRefs.length > 0 && (
              <Typography variant="caption" color="text.secondary" fontWeight={600}>
                {t('detail.manifest.protocolPinsDraftNote')}
              </Typography>
            )}
          </Stack>
        ) : (
          <Stack direction="row" spacing={0.75} alignItems="center" flexWrap="wrap" useFlexGap data-protocol-pins="pinned">
            {protocolPins.length === 0 && (
              <Typography variant="body2" color="text.disabled">
                {t('detail.manifest.noProtocolPins')}
              </Typography>
            )}
            {protocolPins.map((pin) => (
              <Chip key={`${pin.protocol_id}@${pin.version}`} size="small" variant="outlined" label={`${protocolName(pin.protocol_id)}@v${pin.version}`} />
            ))}
          </Stack>
        ),
    },
  ];

  return (
    <Stack spacing={0.5}>
      <Typography variant="caption" color="text.disabled" sx={{ mb: 1 }}>
        {t('detail.manifest.caption')}
      </Typography>
      {rows.map((row) => (
        <Stack key={row.label} direction="row" spacing={1.5} alignItems="center" sx={{ py: 1, borderBottom: 1, borderColor: 'divider' }}>
          <PushPinOutlinedIcon sx={{ fontSize: 14, color: 'text.disabled' }} />
          <Typography variant="body2" sx={{ width: 110, fontWeight: 600, color: 'text.secondary', flexShrink: 0 }}>
            {row.label}
          </Typography>
          <Box sx={{ flex: 1, minWidth: 0 }}>{row.content}</Box>
        </Stack>
      ))}
    </Stack>
  );
}

// ── 로봇 배정 탭 (J5) ────────────────────────────────────────────────

function RobotsTab({
  solution,
  models,
  editable,
  busy,
  saveAssignments,
  simulators,
}: {
  solution: Solution;
  models: RobotModel[];
  editable: boolean;
  busy: boolean;
  saveAssignments: SaveAssignmentsFn;
  simulators: { items: SwInstanceRow[]; loading: boolean };
}) {
  const { t } = useTranslation('solution');
  const isDraft = solution.lifecycle === 'draft';
  const rows = parseAssignments(solution.robot_assignments);
  const [newModelId, setNewModelId] = useState('');
  const [newCount, setNewCount] = useState('1');
  const [newInstances, setNewInstances] = useState('');

  const modelName = (mid: string) => models.find((m) => m.id === mid)?.name ?? shortHash(mid);

  const save = (next: AssignmentRow[], message: string) => void saveAssignments(next, message);

  const addRow = () => {
    if (!newModelId) return;
    const row: AssignmentRow = isDraft
      ? { model_id: newModelId, count: Math.max(1, Number(newCount) || 1) }
      : {
          model_id: newModelId,
          instances: newInstances
            .split(',')
            .map((s) => s.trim())
            .filter(Boolean),
        };
    save([...rows, row], t('detail.robots.added'));
    setNewModelId('');
    setNewCount('1');
    setNewInstances('');
  };

  const runMode = runModeOf(solution.environment_profile);
  const simNames = [
    simulatorName(solution.sim_order_sw_instance_id, simulators.items),
    simulatorName(solution.sim_robot_sw_instance_id, simulators.items),
  ].filter(Boolean);

  return (
    <Stack spacing={2}>
      {/* 실행 모드와 시뮬레이터는 여기서 **비추기만** 한다 — 배정은 로봇을 정하는 자리이고,
          무엇으로 도는가는 구성이 정한다(ADR-070). 읽기인 이유를 그 자리에서 말한다. */}
      <Stack
        direction="row"
        spacing={1}
        alignItems="center"
        flexWrap="wrap"
        useFlexGap
        data-testid="solution-run-mode-mirror"
      >
        <Chip size="small" variant="outlined" label={t(`solutions.runMode.${runMode}`)} />
        {runMode === 'SIMULATION' && (
          <Typography variant="caption" color={simNames.length > 0 ? 'text.secondary' : 'warning.main'}>
            {simNames.length > 0 ? simNames.join(' · ') : t('detail.manifest.runModeSimulators')}
          </Typography>
        )}
        <Box sx={{ flex: 1 }} />
        <Typography variant="caption" color="text.disabled">
          {t('detail.robots.runModeNote')}
        </Typography>
      </Stack>
      <Typography variant="caption" color="text.disabled">
        {solution.lifecycle === 'retired'
          ? t('detail.robots.retiredNote')
          : isDraft
            ? t('detail.robots.simNote')
            : t('detail.robots.liveNote')}
      </Typography>

      {editable && (
        <Stack direction="row" spacing={1.5} alignItems="center" sx={{ p: 1.5, bgcolor: 'action.hover', borderRadius: 1 }}>
          <TextField
            select
            size="small"
            label={t('detail.robots.model')}
            value={newModelId}
            onChange={(e) => setNewModelId(e.target.value)}
            sx={{ width: 200 }}
          >
            {models.map((m) => (
              <MenuItem key={m.id} value={m.id}>
                {m.name}
              </MenuItem>
            ))}
          </TextField>
          {isDraft ? (
            <TextField
              size="small"
              type="number"
              label={t('detail.robots.count')}
              value={newCount}
              onChange={(e) => setNewCount(e.target.value)}
              sx={{ width: 100 }}
              slotProps={{ htmlInput: { min: 1 } }}
            />
          ) : (
            <TextField
              size="small"
              label={t('detail.robots.instances')}
              placeholder={t('detail.robots.instancesPlaceholder')}
              value={newInstances}
              onChange={(e) => setNewInstances(e.target.value)}
              sx={{ flex: 1 }}
            />
          )}
          <Button variant="contained" size="small" disabled={busy || !newModelId} onClick={addRow}>
            {t('detail.robots.add')}
          </Button>
        </Stack>
      )}

      <Table size="small">
        <TableHead>
          <TableRow>
            <TableCell>{t('detail.robots.model')}</TableCell>
            <TableCell>{isDraft ? t('detail.robots.count') : t('detail.robots.assignedInstances')}</TableCell>
            <TableCell align="right">{t('detail.robots.actions')}</TableCell>
          </TableRow>
        </TableHead>
        <TableBody>
          {rows.length === 0 && (
            <TableRow>
              <TableCell colSpan={3}>
                <Typography variant="body2" color="text.disabled">
                  {t('detail.robots.empty')}
                </Typography>
              </TableCell>
            </TableRow>
          )}
          {rows.map((row, index) => (
            <TableRow key={`${row.model_id}-${String(index)}`}>
              <TableCell>{modelName(row.model_id)}</TableCell>
              <TableCell sx={{ fontFamily: row.instances ? 'monospace' : undefined }}>
                {row.instances ? row.instances.join(', ') : t('detail.robots.countValue', { count: row.count ?? 0 })}
              </TableCell>
              <TableCell align="right">
                {editable ? (
                  <Button
                    size="small"
                    disabled={busy}
                    onClick={() =>
                      save(
                        rows.filter((_, i) => i !== index),
                        t('detail.robots.removed'),
                      )
                    }
                  >
                    {t('detail.robots.remove')}
                  </Button>
                ) : (
                  <Typography variant="body2" color="text.disabled">
                    —
                  </Typography>
                )}
              </TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </Stack>
  );
}

// ── 정책 탭 (J5) ─────────────────────────────────────────────────────

function PoliciesTab({
  solution,
  editable,
  busy,
  saveDefinition,
}: {
  solution: Solution;
  editable: boolean;
  busy: boolean;
  saveDefinition: SaveDefinitionFn;
}) {
  const { t } = useTranslation('solution');
  const [draft, setDraft] = useState(() => JSON.stringify(solution.policy_json ?? {}, null, 2));
  const [jsonError, setJsonError] = useState<string | null>(null);

  const savePolicies = () => {
    let parsed: unknown;
    try {
      parsed = JSON.parse(draft) as unknown;
    } catch {
      setJsonError(t('detail.policies.invalidJson'));
      return;
    }
    setJsonError(null);
    void saveDefinition({ policy_json: parsed }, t('detail.policies.saved'));
  };

  if (!editable) {
    return (
      <Stack spacing={1.5}>
        <Stack direction="row" spacing={1} alignItems="center" sx={{ p: 1.25, borderRadius: 1, bgcolor: 'action.hover' }}>
          <LockOutlinedIcon sx={{ fontSize: 15, color: 'text.disabled' }} />
          <Typography variant="body2" color="text.secondary">
            {solution.lifecycle === 'retired'
              ? t('detail.policies.retiredLock')
              : t('detail.policies.liveLock')}
          </Typography>
        </Stack>
        <Box component="pre" sx={{ m: 0, p: 1.5, borderRadius: 1, bgcolor: 'action.hover', fontFamily: 'monospace', fontSize: 13, overflow: 'auto' }}>
          {JSON.stringify(solution.policy_json ?? {}, null, 2)}
        </Box>
      </Stack>
    );
  }

  return (
    <Stack spacing={1.5}>
      <Typography variant="caption" color="text.disabled">
        {t('detail.policies.draftNote')}
      </Typography>
      <TextField
        multiline
        minRows={8}
        value={draft}
        onChange={(e) => setDraft(e.target.value)}
        error={!!jsonError}
        helperText={jsonError ?? t('detail.policies.jsonHelp')}
        slotProps={{ input: { sx: { fontFamily: 'monospace', fontSize: 13 } } }}
      />
      <Box>
        <Button variant="contained" size="small" disabled={busy} onClick={savePolicies}>
          {t('detail.policies.save')}
        </Button>
      </Box>
    </Stack>
  );
}

// ── 실행 이력 탭 — 감사 타임라인 (J5, 두 축 혼재 #092 확정) ─────────────

function HistoryTab({ solutionId, version }: { solutionId: string; version: number }) {
  const { t, i18n } = useTranslation('solution');
  const [entries, setEntries] = useState<AuditEntry[]>([]);
  const [loadError, setLoadError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    void apiClient
      .get<AuditEntry[]>(`/solutions/${solutionId}/history`)
      .then((data) => {
        if (!cancelled) setEntries(data);
      })
      .catch((error: unknown) => {
        if (!cancelled) setLoadError(error instanceof Error ? error.message : String(error));
      });
    return () => {
      cancelled = true;
    };
    // version 은 모든 전이(시작/정지/승격/재핀)마다 증가한다 — 탭을 열어둔 채
    // 수행한 액션의 감사 기록이 곧바로 타임라인에 반영되게 한다(#092 리뷰).
  }, [solutionId, version]);

  if (loadError) return <Alert severity="error">{loadError}</Alert>;

  return (
    <Table size="small">
      <TableHead>
        <TableRow>
          <TableCell sx={{ width: 180 }}>{t('detail.history.time')}</TableCell>
          <TableCell>{t('detail.history.event')}</TableCell>
          <TableCell>{t('detail.history.detail')}</TableCell>
        </TableRow>
      </TableHead>
      <TableBody>
        {entries.length === 0 && (
          <TableRow>
            <TableCell colSpan={3}>
              <Typography variant="body2" color="text.disabled">
                {t('detail.history.empty')}
              </Typography>
            </TableCell>
          </TableRow>
        )}
        {entries.map((entry) => {
          const detail = (entry.detail ?? {}) as Record<string, unknown>;
          const transition =
            typeof detail.from === 'string' && typeof detail.to === 'string'
              ? `${detail.from} → ${detail.to}`
              : typeof detail.from === 'string'
                ? `${detail.from} → live`
                : '';
          return (
            <TableRow key={entry.id}>
              <TableCell sx={{ whiteSpace: 'nowrap' }}>
                {new Date(entry.created_at).toLocaleString(i18n.language)}
              </TableCell>
              <TableCell>
                <Chip
                  size="small"
                  variant="outlined"
                  label={t(`detail.history.actions.${entry.action}`, { defaultValue: entry.action })}
                />
              </TableCell>
              <TableCell>
                <Typography variant="body2" color="text.secondary">
                  {transition}
                  {detail.forced === true && ` · ${t('detail.history.forced')}`}
                </Typography>
              </TableCell>
            </TableRow>
          );
        })}
      </TableBody>
    </Table>
  );
}

// ── 배경 업데이트(재핀) 다이얼로그 — Draft 전용 (ADR-020) ────────────────

function RepinDialog({
  solution,
  open,
  onClose,
  saveDefinition,
}: {
  solution: Solution;
  open: boolean;
  onClose: () => void;
  saveDefinition: SaveDefinitionFn;
}) {
  const { t } = useTranslation('solution');
  const { versions } = useMapVersions(open ? solution.map_id : null);
  const [selectedVersion, setSelectedVersion] = useState('');

  // 성공했을 때만 닫는다 — 실패를 성공처럼 닫아 선택을 폐기하지 않는다(#092 리뷰).
  // 축은 배경 버전 하나다(ADR-067 결정 4) — 월드팩은 승격이 다시 만든다.
  const repin = () => {
    if (!selectedVersion) return;
    void saveDefinition({ map_version_id: selectedVersion }, t('detail.repin.done')).then((ok) => {
      if (ok) onClose();
    });
  };

  return (
    <Dialog open={open} onClose={onClose} maxWidth="xs" fullWidth>
      <DialogTitle>{t('detail.repin.title')}</DialogTitle>
      <DialogContent dividers>
        <Typography variant="body2" color="text.secondary" sx={{ mb: 1.5 }}>
          {t('detail.repin.caption')}
        </Typography>
        <TextField
          select
          fullWidth
          size="small"
          label={t('detail.repin.mapVersion')}
          value={selectedVersion}
          onChange={(e) => setSelectedVersion(e.target.value)}
          sx={{ mb: 1.5 }}
          inputProps={{ 'data-testid': 'repin-map-version' }}
        >
          {versions.length === 0 && (
            <MenuItem value="" disabled>
              {t('solutions.form.noMapVersions')}
            </MenuItem>
          )}
          {versions.map((v) => (
            <MenuItem key={v.id} value={v.id} disabled={v.id === solution.map_version_id}>
              v{v.version_no} · {shortHash(v.content_hash)}
              {v.id === solution.map_version_id ? ` (${t('detail.repin.current')})` : ''}
            </MenuItem>
          ))}
        </TextField>
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{t('gate.cancel')}</Button>
        <Button variant="contained" disabled={!selectedVersion} onClick={repin}>
          {t('detail.repin.submit')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
