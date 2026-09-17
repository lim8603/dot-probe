import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useNavigate, useParams, useSearchParams } from 'react-router-dom';
import {
  Alert,
  Box,
  Button,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  IconButton,
  Stack,
  Tooltip,
  Typography,
} from '@mui/material';
import { useTranslation } from 'react-i18next';
import { MyLocation as CoordinateIcon, Redo as RedoIcon, Straighten as MeasureIcon, Undo as UndoIcon } from '../../components/icons';
import { CardRow, CardValue } from '../../components/master/CardRow';
import NumberField from '../../components/master/NumberField';
import { apiClient } from '../../api/client';
import { ApiError, type components } from '../../api/types';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { usePermission } from '../auth/usePermission';
import { formatCoordinate, formatScale } from '../layout/mapProjection';
import { awaitMapVersionJob } from '../master/mapVersionJobs';
import { useMapVersions } from '../master/useMapVersions';
import BackgroundCanvas, { type CanvasMark } from './BackgroundCanvas';
import {
  applyCrs,
  bearing,
  type CrsChange,
  crsChanges,
  distance,
  invertCrs,
  moveOrigin,
  nearestAxis,
  normalizeDegrees,
  type Point,
  rescale,
  rotateTo,
  rotationOf,
  sameCrs,
} from './crs';
import { type BackgroundDoc, useBackgroundHistory } from './useBackgroundHistory';
import { useMapVersionSource } from './useMapVersionSource';

type BackgroundMap = components['schemas']['Map'];
type MapVersion = components['schemas']['MapVersion'];
type MapVersionJob = components['schemas']['MapVersionJob'];
type PublishVectorVersion = components['schemas']['PublishVectorVersion'];

const LIST_PATH = '/master/backgrounds';

/** 배경 상세가 돌아온 편집기에서 받는 것 — 같은 행을 다시 고르고, 저장했으면 「버전」 탭을 연다. */
export interface BackgroundEditorReturn {
  selectId: string;
  /** 목록의 이름 필터 — 그 행이 첫 페이지에 오게 한다. */
  name: string;
  tab?: 'versions';
}

type PickKind = 'origin' | 'scale' | 'rotate';

/** 집기 단계별 힌트 — 리터럴로 병기한다(계산한 키는 타입이 넓어진다). */
const HINT_KEYS = {
  origin: ['backgrounds.editor.hint.origin', 'backgrounds.editor.hint.origin'],
  scale: ['backgrounds.editor.hint.scaleFirst', 'backgrounds.editor.hint.scaleSecond'],
  rotate: ['backgrounds.editor.hint.rotateFirst', 'backgrounds.editor.hint.rotateSecond'],
} as const satisfies Record<PickKind, readonly [string, string]>;

/** 사람이 읽는 수 — 꼬리 0 을 걷는다(0.001 · 0.0254 · 47). */
function fmt(value: number, digits = 3): string {
  const text = value.toFixed(digits).replace(/\.?0+$/, '');
  return text === '-0' ? '0' : text;
}

/**
 * 배경 편집기 (TASK-175 S1 · ADR-064) — 배경 페이지를 교체하는 전면 화면이다(디자인 D-B1).
 * 버튼은 「저장」 하나이고 저장 = v{n+1} 발행이다(D-B2 · 초안 버전은 서버에 없다). 이 슬라이스는
 * **보정**(원점 · 스케일 · 회전)까지 — 선분 · 레이어 편집은 S2.
 */
export default function BackgroundEditorView() {
  const { id } = useParams<{ id: string }>();
  const [search] = useSearchParams();
  const navigate = useNavigate();
  const { t } = useTranslation('solution');
  const versions = useMapVersions(id);
  const from = search.get('from');
  const fromVersion = versions.versions.find((version) => version.id === from) ?? versions.versions[0] ?? null;
  const source = useMapVersionSource(id, fromVersion?.id ?? null);
  const [map, setMap] = useState<BackgroundMap | null>(null);

  useEffect(() => {
    if (!id) return undefined;
    let cancelled = false;
    void apiClient
      .get<BackgroundMap>(`/maps/${id}`)
      .then((found) => {
        if (!cancelled) setMap(found);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [id]);

  const baseline = useMemo<BackgroundDoc | null>(
    () => (source.source ? { source: source.source.source, crs: source.source.crs } : null),
    [source.source],
  );

  if (!id) return null;
  const close = (back: Omit<BackgroundEditorReturn, 'name'>) =>
    navigate(LIST_PATH, { state: { ...back, name: map?.name ?? '' } satisfies BackgroundEditorReturn });

  let problem: string | null = null;
  if (versions.error || (source.error && !source.raster)) problem = t('backgrounds.editor.loadFailed');
  else if (source.raster) problem = t('backgrounds.editor.rasterOnly');
  else if (!versions.loading && !fromVersion) problem = t('backgrounds.editor.noVersion');

  return (
    <Box sx={{ p: 2, height: '100%', boxSizing: 'border-box', display: 'flex' }}>
      <Stack
        data-testid="background-editor"
        sx={{
          flex: 1,
          minWidth: 0,
          minHeight: 0,
          border: 1,
          borderColor: 'divider',
          borderRadius: 2.5,
          overflow: 'hidden',
          bgcolor: 'background.paper',
        }}
      >
        {baseline && fromVersion ? (
          <EditorBody
            key={fromVersion.id}
            mapId={id}
            mapName={map?.name ?? ''}
            fromVersion={fromVersion}
            nextVersionNo={(versions.versions[0]?.version_no ?? fromVersion.version_no) + 1}
            baseline={baseline}
            onClose={close}
          />
        ) : (
          <>
            <HeaderBand>
              <Button size="small" variant="outlined" color="inherit" onClick={() => close({ selectId: id })} data-testid="background-editor-close">
                {t('backgrounds.editor.close')}
              </Button>
              <Typography variant="subtitle1" fontWeight={700} noWrap>
                {map?.name}
              </Typography>
            </HeaderBand>
            <Box sx={{ flex: 1, display: 'flex', alignItems: 'center', justifyContent: 'center', p: 3 }}>
              {problem ? (
                <Alert severity={source.raster ? 'info' : 'error'} data-testid="background-editor-problem">
                  {problem}
                </Alert>
              ) : (
                <Stack direction="row" spacing={1.5} alignItems="center">
                  <CircularProgress size={18} />
                  <Typography variant="body2" color="text.secondary">
                    {t('backgrounds.editor.loading')}
                  </Typography>
                </Stack>
              )}
            </Box>
          </>
        )}
      </Stack>
    </Box>
  );
}

function HeaderBand({ children }: { children: React.ReactNode }) {
  return (
    <Stack
      direction="row"
      alignItems="center"
      spacing={1.25}
      sx={{ flex: 'none', px: 2, height: 56, borderBottom: 1, borderColor: 'divider' }}
    >
      {children}
    </Stack>
  );
}

function EditorBody({
  mapId,
  mapName,
  fromVersion,
  nextVersionNo,
  baseline,
  onClose,
}: {
  mapId: string;
  mapName: string;
  fromVersion: MapVersion;
  nextVersionNo: number;
  baseline: BackgroundDoc;
  onClose: (back: Omit<BackgroundEditorReturn, 'name'>) => void;
}) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const canWrite = usePermission('solution:write');
  const history = useBackgroundHistory(baseline);
  const { doc } = history;

  // 겹쳐 보기가 뜻을 갖는 자리는 보정이다(디자인 B 답) — 이 슬라이스의 도구는 보정 하나라 켠 채 연다.
  const [ghost, setGhost] = useState(true);
  // 집은 점은 **도면 좌표**로 든다 — 보정이 바뀌어도(되돌리기 포함) 같은 자리를 가리킨다.
  const [pick, setPick] = useState<{ kind: PickKind; first: Point | null } | null>(null);
  const [scalePair, setScalePair] = useState<[Point, Point] | null>(null);
  const [rotatePair, setRotatePair] = useState<[Point, Point] | null>(null);
  const [cursor, setCursor] = useState<Point | null>(null);
  const [resolution, setResolution] = useState<number | undefined>(undefined);
  const [saveOpen, setSaveOpen] = useState(false);
  const [closeOpen, setCloseOpen] = useState(false);
  const [saving, setSaving] = useState<string | null>(null);
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);

  const changes = useMemo(() => crsChanges(baseline.crs, doc.crs), [baseline.crs, doc.crs]);
  const setCrs = useCallback(
    (crs: BackgroundDoc['crs'] | null) => {
      if (crs) history.apply({ ...doc, crs });
    },
    [history, doc],
  );

  const togglePick = (kind: PickKind) => setPick((prev) => (prev?.kind === kind ? null : { kind, first: null }));

  const handlePick = useCallback(
    (site: Point) => {
      if (!pick) return;
      if (pick.kind === 'origin') {
        setCrs(moveOrigin(doc.crs, site));
        setPick(null);
        return;
      }
      const at = invertCrs(doc.crs, site);
      if (!pick.first) {
        setPick({ kind: pick.kind, first: at });
        return;
      }
      if (pick.first.x === at.x && pick.first.y === at.y) return;
      if (pick.kind === 'scale') setScalePair([pick.first, at]);
      else setRotatePair([pick.first, at]);
      setPick(null);
    },
    [pick, doc.crs, setCrs],
  );

  const scaleSite = useMemo(
    () => (scalePair ? scalePair.map((p) => applyCrs(doc.crs, p.x, p.y)) : null),
    [scalePair, doc.crs],
  );
  const rotateSite = useMemo(
    () => (rotatePair ? rotatePair.map((p) => applyCrs(doc.crs, p.x, p.y)) : null),
    [rotatePair, doc.crs],
  );
  const marks = useMemo<CanvasMark[]>(() => {
    const out: CanvasMark[] = [];
    if (scaleSite) out.push({ id: 'scale', points: scaleSite, label: `${fmt(distance(scaleSite[0], scaleSite[1]))} m` });
    if (rotateSite) out.push({ id: 'rotate', points: rotateSite, label: `${fmt(bearing(rotateSite[0], rotateSite[1]), 2)}°` });
    if (pick?.first) out.push({ id: 'pending', points: [applyCrs(doc.crs, pick.first.x, pick.first.y)] });
    return out;
  }, [scaleSite, rotateSite, pick, doc.crs]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      if (target && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable)) return;
      if (event.key === 'Escape') {
        setPick(null);
        return;
      }
      if (!(event.ctrlKey || event.metaKey)) return;
      const key = event.key.toLowerCase();
      if (key === 'z' && !event.shiftKey) {
        event.preventDefault();
        history.undo();
      } else if ((key === 'z' && event.shiftKey) || key === 'y') {
        event.preventDefault();
        history.redo();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [history]);

  // 탭을 닫거나 새로 고칠 때도 초안은 사라진다 — 브라우저의 확인을 빌린다.
  useEffect(() => {
    if (!history.dirty) return undefined;
    const warn = (event: BeforeUnloadEvent) => event.preventDefault();
    window.addEventListener('beforeunload', warn);
    return () => window.removeEventListener('beforeunload', warn);
  }, [history.dirty]);

  const requestClose = () => {
    if (history.dirty) setCloseOpen(true);
    else onClose({ selectId: mapId });
  };

  const save = async () => {
    setSaving('rendering');
    try {
      const body: PublishVectorVersion = { source: doc.source, crs: doc.crs };
      const job = await apiClient.post<MapVersionJob>(`/maps/${mapId}/versions/vector`, body);
      const published = await awaitMapVersionJob(mapId, job, {
        onStatus: (status) => {
          if (alive.current) setSaving(status);
        },
        isAlive: () => alive.current,
        failedText: t('backgrounds.editor.saveDialog.failed'),
      });
      dispatch(notificationEnqueued(t('backgrounds.editor.saveDialog.saved', { version: published.version_no }), 'success'));
      onClose({ selectId: mapId, tab: 'versions' });
    } catch (error) {
      if (!alive.current) return;
      setSaving(null);
      const duplicate = error instanceof ApiError && error.status === 409;
      const detail = error instanceof Error ? error.message : String(error);
      dispatch(
        notificationEnqueued(
          duplicate ? t('backgrounds.editor.saveDialog.duplicate') : tc('crud.failed', { detail }),
          duplicate ? 'warning' : 'error',
        ),
      );
    }
  };

  const changeText = (change: CrsChange) => {
    switch (change.kind) {
      case 'origin':
        return t('backgrounds.editor.saveDialog.changeOrigin', {
          fromX: fmt(change.from.x),
          fromY: fmt(change.from.y),
          toX: fmt(change.to.x),
          toY: fmt(change.to.y),
        });
      case 'scale':
        return t('backgrounds.editor.saveDialog.changeScale', { from: fmt(change.from, 6), to: fmt(change.to, 6) });
      default:
        return t('backgrounds.editor.saveDialog.changeRotation', { from: fmt(change.from, 2), to: fmt(change.to, 2) });
    }
  };

  const sub = t('backgrounds.editor.saveDialog.sub', { name: mapName, version: fromVersion.version_no });
  const hint = pick ? t(HINT_KEYS[pick.kind][pick.first ? 1 : 0]) : null;
  const pickButton = (kind: PickKind, icon: React.ReactNode, label: string) =>
    canWrite ? (
      <Button
        size="small"
        variant="outlined"
        color={pick?.kind === kind ? 'primary' : 'inherit'}
        startIcon={icon}
        aria-pressed={pick?.kind === kind}
        data-testid={`calibrate-pick-${kind}`}
        onClick={() => togglePick(kind)}
        sx={{ whiteSpace: 'nowrap', py: 0.125, fontSize: 11.5 }}
      >
        {pick?.kind === kind ? t('backgrounds.editor.calibrate.cancelPick') : label}
      </Button>
    ) : null;

  return (
    <>
      <HeaderBand>
        <Tooltip title={t('backgrounds.editor.closeTip')}>
          <Button size="small" variant="outlined" color="inherit" onClick={requestClose} data-testid="background-editor-close" sx={{ whiteSpace: 'nowrap' }}>
            {t('backgrounds.editor.close')}
          </Button>
        </Tooltip>
        <Typography variant="subtitle1" fontWeight={700} noWrap>
          {mapName}
        </Typography>
        <Chip size="small" label={t('backgrounds.editor.from', { version: fromVersion.version_no })} data-testid="background-editor-from" />
        <Box sx={{ flex: 1 }} />
        <Button
          size="small"
          variant="outlined"
          color={ghost ? 'primary' : 'inherit'}
          aria-pressed={ghost}
          data-testid="background-editor-ghost"
          onClick={() => setGhost((prev) => !prev)}
          sx={{ whiteSpace: 'nowrap' }}
        >
          {t('backgrounds.editor.ghost')}
        </Button>
        {canWrite && (
          <>
            <Tooltip title={t('backgrounds.editor.undo')}>
              <span>
                <IconButton size="small" aria-label={t('backgrounds.editor.undo')} disabled={!history.canUndo} onClick={history.undo}>
                  <UndoIcon fontSize="small" />
                </IconButton>
              </span>
            </Tooltip>
            <Tooltip title={t('backgrounds.editor.redo')}>
              <span>
                <IconButton size="small" aria-label={t('backgrounds.editor.redo')} disabled={!history.canRedo} onClick={history.redo}>
                  <RedoIcon fontSize="small" />
                </IconButton>
              </span>
            </Tooltip>
            <Button variant="contained" size="small" disabled={!history.dirty} onClick={() => setSaveOpen(true)} data-testid="background-editor-save">
              {t('backgrounds.editor.save')}
            </Button>
          </>
        )}
      </HeaderBand>

      <Stack direction="row" sx={{ flex: 1, minHeight: 0 }}>
        {/* 도구 열 — 이 슬라이스는 보정 하나(선택 · 선분 · 레이어 = S2). */}
        <Stack alignItems="center" spacing={0.5} sx={{ flex: 'none', width: 52, py: 1.25, borderRight: 1, borderColor: 'divider', bgcolor: 'action.hover' }}>
          <Tooltip title={t('backgrounds.editor.tools.calibrate')} placement="right">
            <IconButton size="small" color="primary" aria-pressed aria-label={t('backgrounds.editor.tools.calibrate')} sx={{ border: 1, borderColor: 'primary.main', borderRadius: 1.5 }}>
              <CoordinateIcon fontSize="small" />
            </IconButton>
          </Tooltip>
        </Stack>

        <Stack sx={{ flex: 1, minWidth: 0 }}>
          <Box sx={{ flex: 1, minHeight: 0, position: 'relative' }}>
            <BackgroundCanvas
              source={doc.source}
              crs={doc.crs}
              ghostCrs={ghost && !sameCrs(doc.crs, baseline.crs) ? baseline.crs : null}
              ghostLabel={t('backgrounds.editor.ghostTag', { version: fromVersion.version_no })}
              originLabel={t('backgrounds.editor.calibrate.originMark')}
              marks={marks}
              picking={!!pick}
              onPickPoint={handlePick}
              onPointerMove={setCursor}
              onResolutionChange={setResolution}
            />
          </Box>
          <Stack
            direction="row"
            alignItems="center"
            spacing={2}
            sx={{ flex: 'none', height: 30, px: 1.5, borderTop: 1, borderColor: 'divider', fontSize: 12, color: 'text.secondary' }}
          >
            <Box sx={{ flex: 1, minWidth: 0, color: 'primary.main', fontWeight: 600 }} data-testid="background-editor-hint">
              {hint}
            </Box>
            <Box sx={{ fontVariantNumeric: 'tabular-nums' }}>{formatCoordinate(cursor ? [cursor.x, cursor.y] : undefined)}</Box>
            <Box sx={{ fontVariantNumeric: 'tabular-nums' }}>{formatScale(resolution)}</Box>
          </Stack>
        </Stack>

        <Stack sx={{ flex: 'none', width: 300, borderLeft: 1, borderColor: 'divider', overflow: 'auto' }}>
          <Box sx={{ px: 1.75, py: 1.5, borderBottom: 1, borderColor: 'divider', bgcolor: 'action.hover' }}>
            <Typography sx={{ fontSize: 13, fontWeight: 700 }}>{t('backgrounds.editor.calibrate.title')}</Typography>
          </Box>

          <PanelBlock title={t('backgrounds.editor.calibrate.origin')} action={pickButton('origin', <CoordinateIcon sx={{ fontSize: 13 }} />, t('backgrounds.editor.calibrate.pickPoint'))}>
            <CardRow label="X" labelWidth={84}>
              <NumberField
                value={doc.crs.origin_x}
                unit="m"
                readOnly={!canWrite}
                ariaLabel={t('backgrounds.editor.calibrate.originX')}
                testId="calibrate-origin-x"
                onCommit={(next) => next !== null && setCrs({ ...doc.crs, origin_x: next })}
              />
            </CardRow>
            <CardRow label="Y" labelWidth={84}>
              <NumberField
                value={doc.crs.origin_y}
                unit="m"
                readOnly={!canWrite}
                ariaLabel={t('backgrounds.editor.calibrate.originY')}
                testId="calibrate-origin-y"
                onCommit={(next) => next !== null && setCrs({ ...doc.crs, origin_y: next })}
              />
            </CardRow>
          </PanelBlock>

          <PanelBlock title={t('backgrounds.editor.calibrate.scale')} action={pickButton('scale', <MeasureIcon sx={{ fontSize: 13 }} />, t('backgrounds.editor.calibrate.pickTwo'))}>
            {scaleSite && (
              <>
                <SpanLine points={scaleSite} />
                <CardRow label={t('backgrounds.editor.calibrate.measured')} labelWidth={84}>
                  <NumberField
                    value={distance(scaleSite[0], scaleSite[1])}
                    unit="m"
                    readOnly={!canWrite}
                    ariaLabel={t('backgrounds.editor.calibrate.measured')}
                    testId="calibrate-measured"
                    onCommit={(next) => next !== null && setCrs(rescale(doc.crs, scaleSite[0], scaleSite[1], next))}
                  />
                </CardRow>
              </>
            )}
            <CardRow label={t('backgrounds.editor.calibrate.unit')} labelWidth={84} testId="calibrate-unit">
              <CardValue>{t('backgrounds.editor.calibrate.unitValue', { metres: fmt(doc.crs.unit_scale, 6) })}</CardValue>
            </CardRow>
          </PanelBlock>

          <PanelBlock title={t('backgrounds.editor.calibrate.rotation')} action={pickButton('rotate', <MeasureIcon sx={{ fontSize: 13 }} />, t('backgrounds.editor.calibrate.pickTwo'))}>
            {rotateSite && (
              <>
                <SpanLine points={rotateSite} />
                <CardRow label={t('backgrounds.editor.calibrate.alignTo')} labelWidth={84}>
                  <NumberField
                    // 값을 비워 두고 가장 가까운 현장 축을 자리표시로 — 같은 수를 적어도 반영된다.
                    key={`${rotationOf(doc.crs)}`}
                    value={null}
                    placeholder={fmt(nearestAxis(bearing(rotateSite[0], rotateSite[1])), 2)}
                    unit="°"
                    readOnly={!canWrite}
                    ariaLabel={t('backgrounds.editor.calibrate.alignTo')}
                    testId="calibrate-align"
                    onCommit={(next) => next !== null && setCrs(rotateTo(doc.crs, rotateSite[0], rotateSite[1], next))}
                  />
                </CardRow>
              </>
            )}
            <CardRow label="θ" labelWidth={84}>
              <NumberField
                value={rotationOf(doc.crs)}
                unit="°"
                readOnly={!canWrite}
                ariaLabel={t('backgrounds.editor.calibrate.rotation')}
                testId="calibrate-rotation"
                onCommit={(next) => next !== null && setCrs({ ...doc.crs, rotation_deg: normalizeDegrees(next) })}
              />
            </CardRow>
          </PanelBlock>

          {canWrite && (
            <Box sx={{ p: 1.75 }}>
              <Button size="small" variant="outlined" color="inherit" disabled={changes.length === 0} onClick={() => setCrs(baseline.crs)} data-testid="calibrate-reset">
                {t('backgrounds.editor.calibrate.reset')}
              </Button>
            </Box>
          )}
        </Stack>
      </Stack>

      {/* 저장 = v{n+1} 발행 하나 — 설명 칸은 없다(ADR-064 Amendment 1). */}
      <Dialog open={saveOpen} onClose={saving ? undefined : () => setSaveOpen(false)} maxWidth="xs" fullWidth>
        <DialogTitle sx={{ pb: 0.5 }}>{t('backgrounds.editor.saveDialog.title')}</DialogTitle>
        <DialogContent>
          <Typography variant="body2" color="text.secondary" sx={{ mb: 1.5 }}>
            {sub}
          </Typography>
          <Typography variant="body2" fontWeight={700} sx={{ mb: 1.5 }} data-testid="background-save-outcome">
            {t('backgrounds.editor.saveDialog.outcome', { next: nextVersionNo })}
          </Typography>
          <Stack spacing={0.75} sx={{ p: 1.5, border: 1, borderColor: 'divider', borderRadius: 1.5, bgcolor: 'action.hover' }}>
            <Typography sx={{ fontSize: 11, fontWeight: 700, color: 'text.secondary' }}>{t('backgrounds.editor.saveDialog.changes')}</Typography>
            {changes.map((change) => (
              <Stack key={change.kind} direction="row" spacing={1} alignItems="center" data-testid={`background-change-${change.kind}`}>
                <Chip size="small" variant="outlined" color="primary" label={t('backgrounds.editor.saveDialog.kindCalibrate')} sx={{ height: 19, fontSize: 11, fontWeight: 700 }} />
                <Typography variant="body2" noWrap>
                  {changeText(change)}
                </Typography>
              </Stack>
            ))}
          </Stack>
        </DialogContent>
        <DialogActions sx={{ px: 3, pb: 2 }}>
          <Typography variant="caption" color="text.secondary" sx={{ flex: 1, minWidth: 0 }} noWrap>
            {saving === 'storing'
              ? t('backgrounds.editor.saveDialog.storing')
              : saving
                ? t('backgrounds.editor.saveDialog.rendering')
                : t('backgrounds.editor.saveDialog.foot')}
          </Typography>
          <Button variant="outlined" color="inherit" onClick={() => setSaveOpen(false)} disabled={!!saving}>
            {tc('action.cancel')}
          </Button>
          <Button variant="contained" onClick={() => void save()} disabled={!!saving} data-testid="background-save-confirm">
            {t('backgrounds.editor.save')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog open={closeOpen} onClose={() => setCloseOpen(false)} maxWidth="xs" fullWidth>
        <DialogTitle sx={{ pb: 0.5 }}>{t('backgrounds.editor.closeDialog.title')}</DialogTitle>
        <DialogContent>
          <Typography variant="body2" color="text.secondary" sx={{ mb: 1.5 }}>
            {sub}
          </Typography>
          <Typography variant="body2" fontWeight={700}>
            {t('backgrounds.editor.closeDialog.message')}
          </Typography>
        </DialogContent>
        <DialogActions sx={{ px: 3, pb: 2 }}>
          <Typography variant="caption" color="text.secondary" sx={{ flex: 1 }} data-testid="background-close-lost">
            {t('backgrounds.editor.closeDialog.lost', { n: changes.length })}
          </Typography>
          <Button variant="outlined" color="inherit" onClick={() => setCloseOpen(false)}>
            {tc('action.cancel')}
          </Button>
          <Button variant="contained" color="error" onClick={() => onClose({ selectId: mapId })} data-testid="background-close-discard">
            {t('backgrounds.editor.closeDialog.discard')}
          </Button>
        </DialogActions>
      </Dialog>
    </>
  );
}

function PanelBlock({ title, action, children }: { title: string; action: React.ReactNode; children: React.ReactNode }) {
  return (
    <Box sx={{ px: 1.75, pt: 1.5, pb: 1, borderBottom: 1, borderColor: 'divider' }}>
      <Stack direction="row" alignItems="center" justifyContent="space-between" sx={{ mb: 0.5, minHeight: 26 }}>
        <Typography sx={{ fontSize: 12, fontWeight: 700, color: 'text.secondary' }}>{title}</Typography>
        {action}
      </Stack>
      {children}
    </Box>
  );
}

/** 집은 두 점 — 현장 m 로 읽는다. */
function SpanLine({ points }: { points: Point[] }) {
  const { t } = useTranslation('solution');
  return (
    <Typography sx={{ fontSize: 12, fontWeight: 600, color: 'primary.main', fontVariantNumeric: 'tabular-nums', py: 0.5 }} data-testid="calibrate-span">
      {t('backgrounds.editor.calibrate.span', {
        x1: fmt(points[0].x, 2),
        y1: fmt(points[0].y, 2),
        x2: fmt(points[1].x, 2),
        y2: fmt(points[1].y, 2),
      })}
    </Typography>
  );
}
