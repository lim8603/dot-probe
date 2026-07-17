import { useCallback, useEffect, useMemo, useState } from 'react';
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
  Typography,
} from '@mui/material';
import ArrowBackIcon from '@mui/icons-material/ArrowBack';
import ArrowUpwardIcon from '@mui/icons-material/ArrowUpward';
import ContentCopyIcon from '@mui/icons-material/ContentCopy';
import LockOutlinedIcon from '@mui/icons-material/LockOutlined';
import PlayArrowIcon from '@mui/icons-material/PlayArrow';
import PushPinOutlinedIcon from '@mui/icons-material/PushPinOutlined';
import RestoreIcon from '@mui/icons-material/Restore';
import StopIcon from '@mui/icons-material/Stop';
import { useTranslation } from 'react-i18next';
import { useNavigate, useParams } from 'react-router-dom';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../../features/ui/uiSlice';
import { apiClient, buildPageQuery } from '../../api/client';
import type { Paged } from '../../api/types';
import { type components } from '../../api/types';
import { usePermission } from '../auth/usePermission';
import PromotionGateDialog from './PromotionGateDialog';
import VersionLineagePanel from './VersionLineagePanel';
import { isRunning, lifecycleChip, shortHash } from './solutionMeta';

type Solution = components['schemas']['Solution'];
type UpdateSolution = components['schemas']['UpdateSolution'];
type Layout = components['schemas']['Layout'];
type WorldPackRow = components['schemas']['WorldPackRow'];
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

function asStringIds(value: unknown): string[] {
  if (!Array.isArray(value)) return [];
  return value.filter((v): v is string => typeof v === 'string');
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
  const navigate = useNavigate();
  const dispatch = useAppDispatch();
  const canWrite = usePermission('solution:write');
  const canPromote = usePermission('solution:promote');

  const [solution, setSolution] = useState<Solution | null>(null);
  const [etag, setEtag] = useState<string | null>(null);
  const [layout, setLayout] = useState<Layout | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [tab, setTab] = useState<TabKey>('composition');
  const [busy, setBusy] = useState(false);

  const [gateOpen, setGateOpen] = useState(false);
  const [lineageOpen, setLineageOpen] = useState(false);
  const [repinOpen, setRepinOpen] = useState(false);

  const toast = useCallback(
    (message: string, severity: 'success' | 'error') =>
      dispatch(notificationEnqueued(message, severity)),
    [dispatch],
  );

  const load = useCallback(async () => {
    try {
      const { data, etag: nextEtag } = await apiClient.getWithMeta<Solution>(`/solutions/${id}`);
      setSolution(data);
      setEtag(nextEtag);
      setLoadError(null);
      return data;
    } catch (error) {
      setLoadError(error instanceof Error ? error.message : String(error));
      return null;
    }
  }, [id]);

  useEffect(() => {
    void load().then((data) => {
      if (!data) return;
      void apiClient
        .get<Layout>(`/layouts/${data.layout_id}`)
        .then(setLayout)
        .catch(() => {
          /* 배경 이름은 보조 표기 — 해시만으로도 성립 */
        });
    });
  }, [load]);

  /** 서버 액션 공통 래퍼 — 성공 시 상세 재조회(ETag 갱신). */
  const act = useCallback(
    async (action: () => Promise<unknown>, successMessage: string) => {
      setBusy(true);
      try {
        await action();
        toast(successMessage, 'success');
        await load();
      } catch (error) {
        toast(error instanceof Error ? error.message : String(error), 'error');
      } finally {
        setBusy(false);
      }
    },
    [toast, load],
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

  const startStop = running
    ? () =>
        void act(() => apiClient.post(`/solutions/${solution.id}/stop`), t('detail.stopped'))
    : () =>
        void act(() => apiClient.post(`/solutions/${solution.id}/start`), t('detail.started'));

  const cloneSolution = () => {
    setBusy(true);
    apiClient
      .post<Solution>(`/solutions/${solution.id}/clone`, {
        name: t('detail.cloneName', { name: solution.name }),
      })
      .then((copy) => {
        toast(t('detail.cloned'), 'success');
        void navigate(`/solutions/${copy.id}`);
      })
      .catch((error: unknown) =>
        toast(error instanceof Error ? error.message : String(error), 'error'),
      )
      .finally(() => setBusy(false));
  };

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
            />
            {isLive && (
              <Chip
                size="small"
                color={running ? 'success' : 'default'}
                variant="outlined"
                label={solution.state}
              />
            )}
          </Stack>
          <Stack alignItems="flex-end" spacing={0.5}>
            <Stack direction="row" spacing={1} flexWrap="wrap" useFlexGap>
              {isDraft && canPromote && (
                <Button
                  size="small"
                  variant="contained"
                  startIcon={<ArrowUpwardIcon />}
                  disabled={busy || running}
                  onClick={() => setGateOpen(true)}
                >
                  {t('detail.promote')}
                </Button>
              )}
              {isRetired && canPromote && (
                <Button
                  size="small"
                  variant="contained"
                  startIcon={<RestoreIcon />}
                  disabled={busy || running}
                  onClick={() => setGateOpen(true)}
                >
                  {t('detail.reactivate')}
                </Button>
              )}
              {isDraft && canWrite && (
                <Button size="small" variant="outlined" disabled={busy} onClick={() => setRepinOpen(true)}>
                  {t('detail.updateBackground')}
                </Button>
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
              {!isRetired && canWrite && (
                <Button
                  size="small"
                  variant="outlined"
                  color={running ? 'error' : 'primary'}
                  startIcon={running ? <StopIcon /> : <PlayArrowIcon />}
                  disabled={busy}
                  onClick={startStop}
                >
                  {running ? t('detail.stop') : t('detail.start')}
                </Button>
              )}
            </Stack>
            <Typography variant="caption" color="text.secondary">
              {t('detail.rbacCaption')}
            </Typography>
          </Stack>
        </Stack>
        <Stack direction="row" spacing={1} alignItems="center" sx={{ mt: 1.5 }}>
          <PushPinOutlinedIcon sx={{ fontSize: 15, color: 'text.secondary' }} />
          <Typography variant="body2" color="text.secondary">
            {t('detail.backgroundPin', { name: layout?.name ?? '' })}{' '}
            <Box component="span" sx={{ fontFamily: 'monospace' }}>
              @{shortHash(solution.world_pack_hash)}
            </Box>
          </Typography>
          {isDraft && (
            <Typography variant="caption" color="text.disabled" sx={{ pl: 1, borderLeft: 1, borderColor: 'divider' }}>
              {t('detail.repinCaption')}
            </Typography>
          )}
        </Stack>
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
              layout={layout}
              etag={etag}
              editable={isDraft && canWrite}
              busy={busy}
              act={act}
              onOpenLineage={() => setLineageOpen(true)}
            />
          )}
          {tab === 'robots' && (
            <RobotsTab
              solution={solution}
              etag={etag}
              editable={(isDraft || isLive) && canWrite}
              busy={busy}
              act={act}
            />
          )}
          {tab === 'policies' && (
            <PoliciesTab solution={solution} etag={etag} editable={isDraft && canWrite} busy={busy} act={act} />
          )}
          {tab === 'history' && <HistoryTab solutionId={solution.id} lifecycle={lifecycle} />}
        </Box>
      </Paper>

      {/* 다이얼로그 상태 리셋 = 열릴 때만 마운트(리마운트 관용구, lint set-state-in-effect 회피) */}
      {gateOpen && (
        <PromotionGateDialog
          solution={solution}
          open
          onClose={() => setGateOpen(false)}
          onPromoted={() => void load()}
        />
      )}
      {lineageOpen && (
        <VersionLineagePanel
          layout={layout}
          pinnedHash={solution.world_pack_hash}
          open
          onClose={() => setLineageOpen(false)}
        />
      )}
      {repinOpen && (
        <RepinDialog
          solution={solution}
          etag={etag}
          open
          onClose={() => setRepinOpen(false)}
          act={act}
        />
      )}
    </Box>
  );
}

type ActFn = (action: () => Promise<unknown>, successMessage: string) => Promise<void>;

/** 정의 전체 갱신 바디 — 서버 UpdateSolution은 전체 치환 계약이라 현재 값을 승계한다. */
function updateBody(solution: Solution, patch: Partial<UpdateSolution>): UpdateSolution {
  return {
    name: solution.name,
    robot_assignments: solution.robot_assignments,
    policy_json: solution.policy_json,
    sw_package_ids: solution.sw_package_ids,
    ...patch,
  };
}

// ── 구성 탭 — Run Bundle 핀 매니페스트 (J5) ─────────────────────────────

function CompositionTab({
  solution,
  layout,
  etag,
  editable,
  busy,
  act,
  onOpenLineage,
}: {
  solution: Solution;
  layout: Layout | null;
  etag: string | null;
  editable: boolean;
  busy: boolean;
  act: ActFn;
  onOpenLineage: () => void;
}) {
  const { t } = useTranslation('solution');
  const [swPackages, setSwPackages] = useState<SwPackage[]>([]);
  useEffect(() => {
    let cancelled = false;
    void apiClient
      .get<Paged<SwPackage>>(`/sw-packages${buildPageQuery({ page: 0, pageSize: 100, filters: {} })}`)
      .then((paged) => {
        if (!cancelled) setSwPackages(paged.items);
      })
      .catch(() => {
        /* SW 사전 실패 시 id 로만 표기 */
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const pinnedIds = asStringIds(solution.sw_package_ids);
  const pinned = pinnedIds.map(
    (pid) => swPackages.find((p) => p.id === pid) ?? null,
  );
  const policyCount = useMemo(() => {
    const value = solution.policy_json;
    if (Array.isArray(value)) return value.length;
    if (value && typeof value === 'object') return Object.keys(value).length;
    return 0;
  }, [solution.policy_json]);

  const rows: Array<{ label: string; content: React.ReactNode }> = [
    {
      label: t('detail.manifest.background'),
      content: (
        <Stack direction="row" spacing={1} alignItems="center">
          <Typography variant="body2">
            {layout?.name ?? ''}{' '}
            <Box component="span" sx={{ fontFamily: 'monospace', color: 'text.secondary' }}>
              @{shortHash(solution.world_pack_hash)}
            </Box>
          </Typography>
          <Link component="button" type="button" variant="body2" onClick={onOpenLineage}>
            {t('detail.manifest.viewLineage')}
          </Link>
        </Stack>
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
        <Autocomplete
          multiple
          size="small"
          options={swPackages}
          getOptionLabel={(p) => `${p.name} ${p.version}`}
          isOptionEqualToValue={(a, b) => a.id === b.id}
          value={swPackages.filter((p) => pinnedIds.includes(p.id))}
          disabled={busy}
          onChange={(_, value) =>
            void act(
              () =>
                apiClient.put(
                  `/solutions/${solution.id}`,
                  updateBody(solution, { sw_package_ids: value.map((p) => p.id) }),
                  etag ? { ifMatch: etag } : undefined,
                ),
              t('detail.manifest.swUpdated'),
            )
          }
          renderInput={(params) => (
            <TextField {...params} placeholder={t('detail.manifest.swPlaceholder')} sx={{ minWidth: 320 }} />
          )}
        />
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
              label={p ? `${p.name} ${p.version}` : shortHash(pinnedIds[index])}
            />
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
  etag,
  editable,
  busy,
  act,
}: {
  solution: Solution;
  etag: string | null;
  editable: boolean;
  busy: boolean;
  act: ActFn;
}) {
  const { t } = useTranslation('solution');
  const isDraft = solution.lifecycle === 'draft';
  const rows = parseAssignments(solution.robot_assignments);
  const [models, setModels] = useState<RobotModel[]>([]);
  const [newModelId, setNewModelId] = useState('');
  const [newCount, setNewCount] = useState('1');
  const [newInstances, setNewInstances] = useState('');

  useEffect(() => {
    let cancelled = false;
    void apiClient
      .get<Paged<RobotModel>>(`/robot-models${buildPageQuery({ page: 0, pageSize: 100, filters: {} })}`)
      .then((paged) => {
        if (!cancelled) setModels(paged.items);
      })
      .catch(() => {
        /* 모델 사전 실패 시 id 로만 표기 */
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const modelName = (mid: string) => models.find((m) => m.id === mid)?.name ?? shortHash(mid);

  const save = (next: AssignmentRow[], message: string) =>
    void act(
      () =>
        apiClient.put(
          `/solutions/${solution.id}/robot-assignments`,
          { robot_assignments: next },
          etag ? { ifMatch: etag } : undefined,
        ),
      message,
    );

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

  return (
    <Stack spacing={2}>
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
  etag,
  editable,
  busy,
  act,
}: {
  solution: Solution;
  etag: string | null;
  editable: boolean;
  busy: boolean;
  act: ActFn;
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
    void act(
      () =>
        apiClient.put(
          `/solutions/${solution.id}`,
          updateBody(solution, { policy_json: parsed }),
          etag ? { ifMatch: etag } : undefined,
        ),
      t('detail.policies.saved'),
    );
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

function HistoryTab({ solutionId, lifecycle }: { solutionId: string; lifecycle: string }) {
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
    // lifecycle 전이(승격/재활성화) 직후 갱신되도록 의존성에 포함한다.
  }, [solutionId, lifecycle]);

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
  etag,
  open,
  onClose,
  act,
}: {
  solution: Solution;
  etag: string | null;
  open: boolean;
  onClose: () => void;
  act: ActFn;
}) {
  const { t, i18n } = useTranslation('solution');
  const [packs, setPacks] = useState<WorldPackRow[]>([]);
  const [selected, setSelected] = useState('');

  useEffect(() => {
    if (!open) return;
    let cancelled = false;
    void apiClient
      .get<Paged<WorldPackRow>>(
        `/layouts/${solution.layout_id}/world-packs${buildPageQuery({
          page: 0,
          pageSize: 100,
          sort: 'created_at:desc',
          filters: {},
        })}`,
      )
      .then((paged) => {
        if (!cancelled) setPacks(paged.items);
      })
      .catch(() => setPacks([]));
    return () => {
      cancelled = true;
    };
  }, [open, solution.layout_id]);

  const repin = () => {
    if (!selected) return;
    void act(
      () =>
        apiClient.put(
          `/solutions/${solution.id}`,
          updateBody(solution, { world_pack_hash: selected }),
          etag ? { ifMatch: etag } : undefined,
        ),
      t('detail.repin.done'),
    ).then(onClose);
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
          label={t('detail.repin.version')}
          value={selected}
          onChange={(e) => setSelected(e.target.value)}
        >
          {packs.map((p) => (
            <MenuItem key={p.world_pack_hash} value={p.world_pack_hash} disabled={p.world_pack_hash === solution.world_pack_hash}>
              {`${new Date(p.created_at).toLocaleString(i18n.language)} · @${shortHash(p.world_pack_hash)}`}
              {p.world_pack_hash === solution.world_pack_hash ? ` (${t('detail.repin.current')})` : ''}
            </MenuItem>
          ))}
        </TextField>
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{t('gate.cancel')}</Button>
        <Button variant="contained" disabled={!selected} onClick={repin}>
          {t('detail.repin.submit')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
