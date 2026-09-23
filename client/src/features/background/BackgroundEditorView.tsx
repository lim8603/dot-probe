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
import {
  GridOn as SnapIcon,
  Layers as LayersIcon,
  MyLocation as CoordinateIcon,
  NearMe as CursorIcon,
  Redo as RedoIcon,
  type SvgIconComponent,
  Timeline as SegmentIcon,
  Undo as UndoIcon,
} from '../../components/icons';
import { apiClient } from '../../api/client';
import { ApiError, type components } from '../../api/types';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { usePermission } from '../auth/usePermission';
import { formatCoordinate, formatScale } from '../layout/mapProjection';
import { awaitMapVersionJob } from '../master/mapVersionJobs';
import { useMapVersions } from '../master/useMapVersions';
import BackgroundCanvas, { type BackgroundTiles, type BackgroundTool, type CanvasMark } from './BackgroundCanvas';
import { CalibratePanel, LayerPanel, SegmentDrawPanel, SegmentPanel, type PickKind, type PickState } from './backgroundPanels';
import {
  addSegment,
  type BackgroundDoc,
  type DocChange,
  type EditorSource,
  fromVectorSource,
  newId,
  removeSegment,
  toVectorSource,
  updateSegment,
} from './backgroundDoc';
import { applyCrs, bearing, distance, fmt, invertCrs, moveOrigin, type Point, sameCrs } from './crs';
import { useBackgroundHistory } from './useBackgroundHistory';
import { useMapVersionSource } from './useMapVersionSource';
import { fs } from '../../theme/tokens';

type BackgroundMap = components['schemas']['Map'];
type MapVersion = components['schemas']['MapVersion'];
type MapVersionJob = components['schemas']['MapVersionJob'];
type PublishVectorVersion = components['schemas']['PublishVectorVersion'];
type RepublishVersion = components['schemas']['RepublishVersion'];

const LIST_PATH = '/master/backgrounds';

/** 배경 상세가 돌아온 편집기에서 받는 것 — 같은 행을 다시 고르고, 저장했으면 「버전」 탭을 연다. */
export interface BackgroundEditorReturn {
  selectId: string;
  /** 목록의 이름 필터 — 그 행이 첫 페이지에 오게 한다. */
  name: string;
  tab?: 'versions';
}

/** 도구 열 — 아이콘은 icon-map §4-b. 라벨 키는 리터럴로 병기한다(계산한 키는 타입이 넓어진다). */
const TOOLS = [
  { key: 'select', icon: CursorIcon, label: 'backgrounds.editor.tools.select' },
  { key: 'segment', icon: SegmentIcon, label: 'backgrounds.editor.tools.segment' },
  { key: 'layer', icon: LayersIcon, label: 'backgrounds.editor.tools.layer' },
  { key: 'calibrate', icon: CoordinateIcon, label: 'backgrounds.editor.tools.calibrate' },
] as const satisfies readonly { key: BackgroundTool; icon: SvgIconComponent; label: string }[];

const PICK_HINTS = {
  origin: ['backgrounds.editor.hint.origin', 'backgrounds.editor.hint.origin'],
  scale: ['backgrounds.editor.hint.scaleFirst', 'backgrounds.editor.hint.scaleSecond'],
  rotate: ['backgrounds.editor.hint.rotateFirst', 'backgrounds.editor.hint.rotateSecond'],
} as const satisfies Record<PickKind, readonly [string, string]>;

const TOOL_HINTS = {
  select: 'backgrounds.editor.hint.select',
  segment: 'backgrounds.editor.hint.segment',
} as const;

/**
 * 배경 편집기 (TASK-175 · ADR-064) — 배경 페이지를 교체하는 전면 화면이다(디자인 D-B1).
 * 버튼은 「저장」 하나이고 저장 = v{n+1} 발행이다(D-B2 · 초안 버전은 서버에 없다).
 * 도구 넷 = 선택(끝점 이동) · 선분 · 레이어 · 보정(원점 · 스케일 · 회전).
 * 래스터(PNG)는 **보정만**이다(B68) — 도구는 보정 하나, 문서는 그림의 틀, 저장은 같은 그림을 새
 * 보정으로 다시 발행하는 `republish` 다. 타일은 발행 자리에 깔려 집기의 바탕이 된다.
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
    () => (source.source ? { source: fromVectorSource(source.source.source), crs: source.source.crs } : null),
    [source.source],
  );

  if (!id) return null;
  const close = (back: Omit<BackgroundEditorReturn, 'name'>) =>
    navigate(LIST_PATH, { state: { ...back, name: map?.name ?? '' } satisfies BackgroundEditorReturn });

  let problem: string | null = null;
  if (versions.error || source.error) problem = t('backgrounds.editor.loadFailed');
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
            raster={source.raster}
            onClose={close}
          />
        ) : (
          <>
            <HeaderBand>
              <Button variant="outlined" color="inherit" onClick={() => close({ selectId: id })} data-testid="background-editor-close">
                {t('backgrounds.editor.close')}
              </Button>
              <Typography variant="subtitle1" fontWeight={700} noWrap>
                {map?.name}
              </Typography>
            </HeaderBand>
            <Box sx={{ flex: 1, display: 'flex', alignItems: 'center', justifyContent: 'center', p: 3 }}>
              {problem ? (
                <Alert severity="error" data-testid="background-editor-problem">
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
  raster,
  onClose,
}: {
  mapId: string;
  mapName: string;
  fromVersion: MapVersion;
  nextVersionNo: number;
  baseline: BackgroundDoc;
  /** 래스터(PNG) — 보정만 · 저장 = republish (B68). */
  raster: boolean;
  onClose: (back: Omit<BackgroundEditorReturn, 'name'>) => void;
}) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const canWrite = usePermission('solution:write');
  const history = useBackgroundHistory(baseline);
  const { doc, changes } = history;

  const [tool, setTool] = useState<BackgroundTool>(raster ? 'calibrate' : 'select');
  // 겹쳐 보기가 뜻을 갖는 자리는 보정뿐이다(디자인 B 답) — 상태가 아니라 도구에 물린다. 머리 토글로 언제든 뒤집는다.
  const [ghost, setGhost] = useState(raster);
  const [snap, setSnap] = useState(true);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [hiddenLayers, setHiddenLayers] = useState<ReadonlySet<string>>(() => new Set());
  const [drawLayerId, setDrawLayerId] = useState<string | null>(null);
  // 집은 점은 **도면 좌표**로 든다 — 보정이 바뀌어도(되돌리기 포함) 같은 자리를 가리킨다.
  const [pick, setPick] = useState<PickState | null>(null);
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

  // 래스터의 도구 열은 보정 하나다 — 선분도 레이어도 없다.
  const tools = raster ? TOOLS.filter((item) => item.key === 'calibrate') : TOOLS;

  const chooseTool = (next: BackgroundTool) => {
    setTool(next);
    setGhost(next === 'calibrate');
    setPick(null);
    if (next !== 'select') setSelectedId(null);
  };

  const setSource = useCallback((source: EditorSource) => history.apply({ ...doc, source }), [history, doc]);
  const setCrs = useCallback(
    (crs: BackgroundDoc['crs'] | null) => {
      if (crs) history.apply({ ...doc, crs });
    },
    [history, doc],
  );

  // 되돌리기로 사라진 선분을 고른 채 두지 않는다 — 렌더에서 걸러 읽는다.
  const selected = selectedId ? (doc.source.segments.find((segment) => segment.id === selectedId) ?? null) : null;
  // 그릴 레이어 = 고른 것, 없거나 지워졌으면 첫 레이어.
  const drawLayer = doc.source.layers.find((layer) => layer.id === drawLayerId) ?? doc.source.layers[0] ?? null;

  // 집는 바탕의 보정 — 래스터는 타일이 **발행 자리**에 깔려 있으니 집은 점을 출발 보정으로 되돌려야
  // 그 픽셀이다. 벡터는 문서가 현재 보정으로 다시 그려지므로 현재 보정이다.
  const viewCrs = raster ? baseline.crs : doc.crs;

  const handlePick = useCallback(
    (site: Point) => {
      if (!pick) return;
      const at = invertCrs(viewCrs, site);
      if (pick.kind === 'origin') {
        const under = applyCrs(doc.crs, at.x, at.y);
        setCrs(moveOrigin(doc.crs, under));
        setPick(null);
        return;
      }
      if (!pick.first) {
        setPick({ kind: pick.kind, first: at });
        return;
      }
      if (pick.first.x === at.x && pick.first.y === at.y) return;
      if (pick.kind === 'scale') setScalePair([pick.first, at]);
      else setRotatePair([pick.first, at]);
      setPick(null);
    },
    [pick, doc.crs, viewCrs, setCrs],
  );

  const handleDraw = useCallback(
    (a: Point, b: Point) => {
      if (!drawLayer) return;
      const p1 = invertCrs(doc.crs, a);
      const p2 = invertCrs(doc.crs, b);
      setSource(addSegment(doc.source, { id: newId('segment'), layerId: drawLayer.id, x1: p1.x, y1: p1.y, x2: p2.x, y2: p2.y }));
    },
    [doc, drawLayer, setSource],
  );

  const handleMove = useCallback(
    (id: string, a: Point, b: Point) => {
      const p1 = invertCrs(doc.crs, a);
      const p2 = invertCrs(doc.crs, b);
      setSource(updateSegment(doc.source, id, { x1: p1.x, y1: p1.y, x2: p2.x, y2: p2.y }));
    },
    [doc, setSource],
  );

  const deleteSelected = useCallback(() => {
    if (!selected) return;
    setSource(removeSegment(doc.source, selected.id));
    setSelectedId(null);
  }, [selected, doc.source, setSource]);

  const scaleSite = useMemo(
    () => (scalePair ? scalePair.map((p) => applyCrs(viewCrs, p.x, p.y)) : null),
    [scalePair, viewCrs],
  );
  const rotateSite = useMemo(
    () => (rotatePair ? rotatePair.map((p) => applyCrs(viewCrs, p.x, p.y)) : null),
    [rotatePair, viewCrs],
  );
  const marks = useMemo<CanvasMark[]>(() => {
    if (tool !== 'calibrate') return [];
    const out: CanvasMark[] = [];
    if (scaleSite) out.push({ id: 'scale', points: scaleSite, label: `${fmt(distance(scaleSite[0], scaleSite[1]))} m` });
    if (rotateSite) out.push({ id: 'rotate', points: rotateSite, label: `${fmt(bearing(rotateSite[0], rotateSite[1]), 2)}°` });
    if (pick?.first) out.push({ id: 'pending', points: [applyCrs(viewCrs, pick.first.x, pick.first.y)] });
    return out;
  }, [tool, scaleSite, rotateSite, pick, viewCrs]);

  const tiles = useMemo<BackgroundTiles | null>(
    () =>
      raster
        ? {
            mapId,
            versionId: fromVersion.id,
            maxZoom: fromVersion.tile_max_zoom,
            extent: [fromVersion.extent.min_x, fromVersion.extent.min_y, fromVersion.extent.max_x, fromVersion.extent.max_y],
          }
        : null,
    [raster, mapId, fromVersion],
  );

  const ghostDoc = useMemo(
    () => (ghost && (doc.source !== baseline.source || !sameCrs(doc.crs, baseline.crs)) ? baseline : null),
    [ghost, doc, baseline],
  );

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      if (target && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable)) return;
      if (event.key === 'Escape') {
        setPick(null);
        setSelectedId(null);
        return;
      }
      if ((event.key === 'Delete' || event.key === 'Backspace') && canWrite) {
        deleteSelected();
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
  }, [history, deleteSelected, canWrite]);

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
      // 래스터는 그림을 다시 싣지 않는다 — 저장된 원본을 새 보정으로 다시 발행한다(B68).
      const job = raster
        ? await apiClient.post<MapVersionJob>(`/maps/${mapId}/versions/${fromVersion.id}/republish`, {
            crs: doc.crs,
          } satisfies RepublishVersion)
        : await apiClient.post<MapVersionJob>(`/maps/${mapId}/versions/vector`, {
            source: toVectorSource(doc.source),
            crs: doc.crs,
          } satisfies PublishVectorVersion);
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

  /** 변경 한 줄 = 종류 칩 + 글. 보정만 primary 칩이다(좌표가 아니라 좌표계를 고친 것). */
  const changeRow = (change: DocChange): { kind: string; text: string; calibrate: boolean } => {
    const d = 'backgrounds.editor.saveDialog';
    switch (change.kind) {
      case 'segmentsAdded':
        return { kind: t(`${d}.kindAdd`), text: t(`${d}.segments`, { n: change.count }), calibrate: false };
      case 'segmentsRemoved':
        return { kind: t(`${d}.kindRemove`), text: t(`${d}.segments`, { n: change.count }), calibrate: false };
      case 'segmentsMoved':
        return { kind: t(`${d}.kindMove`), text: t(`${d}.segments`, { n: change.count }), calibrate: false };
      case 'segmentsRelayered':
        return { kind: t(`${d}.kindLayer`), text: t(`${d}.segmentsRelayered`, { n: change.count }), calibrate: false };
      case 'layersAdded':
        return { kind: t(`${d}.kindAdd`), text: t(`${d}.layers`, { n: change.count }), calibrate: false };
      case 'layersRemoved':
        return { kind: t(`${d}.kindRemove`), text: t(`${d}.layers`, { n: change.count }), calibrate: false };
      case 'layersChanged':
        return { kind: t(`${d}.kindLayer`), text: t(`${d}.layersChanged`, { n: change.count }), calibrate: false };
      case 'origin':
        return {
          kind: t(`${d}.kindCalibrate`),
          text: t(`${d}.changeOrigin`, { fromX: fmt(change.from.x), fromY: fmt(change.from.y), toX: fmt(change.to.x), toY: fmt(change.to.y) }),
          calibrate: true,
        };
      case 'scale':
        return { kind: t(`${d}.kindCalibrate`), text: t(`${d}.changeScale`, { from: fmt(change.from, 6), to: fmt(change.to, 6) }), calibrate: true };
      default:
        return { kind: t(`${d}.kindCalibrate`), text: t(`${d}.changeRotation`, { from: fmt(change.from, 2), to: fmt(change.to, 2) }), calibrate: true };
    }
  };

  const sub = t('backgrounds.editor.saveDialog.sub', { name: mapName, version: fromVersion.version_no });
  const hint = pick
    ? t(PICK_HINTS[pick.kind][pick.first ? 1 : 0])
    : canWrite && (tool === 'select' || tool === 'segment')
      ? t(TOOL_HINTS[tool])
      : null;

  return (
    <>
      <HeaderBand>
        <Tooltip title={t('backgrounds.editor.closeTip')}>
          <Button variant="outlined" color="inherit" onClick={requestClose} data-testid="background-editor-close" sx={{ whiteSpace: 'nowrap' }}>
            {t('backgrounds.editor.close')}
          </Button>
        </Tooltip>
        <Typography variant="subtitle1" fontWeight={700} noWrap>
          {mapName}
        </Typography>
        <Chip label={t('backgrounds.editor.from', { version: fromVersion.version_no })} data-testid="background-editor-from" />
        {raster && (
          <Chip variant="outlined" label={t('backgrounds.editor.calibrateOnly')} data-testid="background-editor-raster" />
        )}
        <Box sx={{ flex: 1 }} />
        {/* 켜짐은 색만이 아니라 글자로도 말한다(규칙 19) — 켜져 있으면 누르는 일이 「끄기」다. */}
        <Button
          variant="outlined"
          color="inherit"
          aria-pressed={ghost}
          data-testid="background-editor-ghost"
          onClick={() => setGhost((prev) => !prev)}
          sx={{ whiteSpace: 'nowrap' }}
        >
          {ghost ? t('backgrounds.editor.ghostOff') : t('backgrounds.editor.ghost')}
        </Button>
        {canWrite && (
          <>
            <Tooltip title={t('backgrounds.editor.undo')}>
              <span>
                <IconButton aria-label={t('backgrounds.editor.undo')} disabled={!history.canUndo} onClick={history.undo}>
                  <UndoIcon fontSize="small" />
                </IconButton>
              </span>
            </Tooltip>
            <Tooltip title={t('backgrounds.editor.redo')}>
              <span>
                <IconButton aria-label={t('backgrounds.editor.redo')} disabled={!history.canRedo} onClick={history.redo}>
                  <RedoIcon fontSize="small" />
                </IconButton>
              </span>
            </Tooltip>
            <Button variant="contained" disabled={!history.dirty} onClick={() => setSaveOpen(true)} data-testid="background-editor-save">
              {t('backgrounds.editor.save')}
            </Button>
          </>
        )}
      </HeaderBand>

      <Stack direction="row" sx={{ flex: 1, minHeight: 0 }}>
        <Stack alignItems="center" spacing={0.5} sx={{ flex: 'none', width: 52, py: 1.25, borderRight: 1, borderColor: 'divider', bgcolor: 'action.hover' }}>
          {tools.map(({ key, icon: Icon, label }) => (
            <RailButton key={key} label={t(label)} on={tool === key} testId={`background-tool-${key}`} onClick={() => chooseTool(key)}>
              <Icon fontSize="small" />
            </RailButton>
          ))}
          {!raster && (
            <>
              <Box sx={{ width: 24, height: '1px', bgcolor: 'divider', my: 0.5 }} />
              <RailButton
                label={snap ? t('backgrounds.editor.tools.snapOn') : t('backgrounds.editor.tools.snapOff')}
                on={snap}
                testId="background-tool-snap"
                onClick={() => setSnap((prev) => !prev)}
              >
                <SnapIcon fontSize="small" />
              </RailButton>
            </>
          )}
        </Stack>

        <Stack sx={{ flex: 1, minWidth: 0 }}>
          <Box sx={{ flex: 1, minHeight: 0, position: 'relative' }}>
            <BackgroundCanvas
              source={doc.source}
              crs={doc.crs}
              ghost={ghostDoc}
              ghostLabel={t('backgrounds.editor.ghostTag', { version: fromVersion.version_no })}
              originLabel={t('backgrounds.editor.calibrate.originMark')}
              hiddenLayers={hiddenLayers}
              tool={canWrite ? tool : 'layer'}
              snap={snap}
              selectedId={selected?.id ?? null}
              onSelect={setSelectedId}
              onDrawSegment={handleDraw}
              onMoveSegment={handleMove}
              marks={marks}
              picking={!!pick}
              onPickPoint={handlePick}
              onPointerMove={setCursor}
              onResolutionChange={setResolution}
              tiles={tiles}
            />
          </Box>
          <Stack
            direction="row"
            alignItems="center"
            spacing={2}
            sx={{ flex: 'none', height: 30, px: 1.5, borderTop: 1, borderColor: 'divider', fontSize: fs.caption, color: 'text.secondary' }}
          >
            <Box sx={{ flex: 1, minWidth: 0, color: 'text.secondary', fontWeight: 600 }} data-testid="background-editor-hint">
              {hint}
            </Box>
            <Box sx={{ fontVariantNumeric: 'tabular-nums' }}>{formatCoordinate(cursor ? [cursor.x, cursor.y] : undefined)}</Box>
            <Box sx={{ fontVariantNumeric: 'tabular-nums' }}>{formatScale(resolution)}</Box>
          </Stack>
        </Stack>

        <Stack sx={{ flex: 'none', width: 300, borderLeft: 1, borderColor: 'divider', overflow: 'auto' }} data-testid="background-editor-panel">
          {tool === 'select' && (
            <SegmentPanel doc={doc} segment={selected} readOnly={!canWrite} onChange={setSource} onDelete={deleteSelected} />
          )}
          {tool === 'segment' && (
            <SegmentDrawPanel layers={doc.source.layers} layerId={drawLayer?.id ?? ''} snap={snap} onLayer={setDrawLayerId} />
          )}
          {tool === 'layer' && (
            <LayerPanel
              source={doc.source}
              hidden={hiddenLayers}
              readOnly={!canWrite}
              onChange={setSource}
              onToggleHidden={(layerId) =>
                setHiddenLayers((prev) => {
                  const next = new Set(prev);
                  if (!next.delete(layerId)) next.add(layerId);
                  return next;
                })
              }
            />
          )}
          {tool === 'calibrate' && (
            <CalibratePanel
              crs={doc.crs}
              baseline={baseline.crs}
              readOnly={!canWrite}
              pick={pick}
              scaleSite={scaleSite}
              rotateSite={rotateSite}
              onPick={(kind) => setPick((prev) => (prev?.kind === kind ? null : { kind, first: null }))}
              onCrs={setCrs}
            />
          )}
          {raster && (
            <Typography
              variant="body2"
              sx={{ m: 1.75, p: 1.25, borderRadius: 1.5, bgcolor: 'action.hover', color: 'text.secondary', fontWeight: 600 }}
              data-testid="background-editor-raster-note"
            >
              {t('backgrounds.editor.rasterNote')}
            </Typography>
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
            <Typography sx={{ fontSize: fs.help, fontWeight: 700, color: 'text.secondary' }}>{t('backgrounds.editor.saveDialog.changes')}</Typography>
            {changes.map((change) => {
              const row = changeRow(change);
              return (
                <Stack key={change.kind} direction="row" spacing={1} alignItems="center" data-testid={`background-change-${change.kind}`}>
                  <Chip variant="outlined" color={row.calibrate ? 'primary' : 'default'} label={row.kind} sx={{ height: 19, fontSize: fs.tag, fontWeight: 700 }} />
                  <Typography variant="body2" noWrap>
                    {row.text}
                  </Typography>
                </Stack>
              );
            })}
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

function RailButton({
  label,
  on,
  testId,
  onClick,
  children,
}: {
  label: string;
  on: boolean;
  testId: string;
  onClick: () => void;
  children: React.ReactNode;
}) {
  return (
    <Tooltip title={label} placement="right">
      <IconButton
        color={on ? 'primary' : 'default'}
        aria-pressed={on}
        aria-label={label}
        data-testid={testId}
        onClick={onClick}
        sx={{ border: 1, borderColor: on ? 'primary.main' : 'transparent', borderRadius: 1.5 }}
      >
        {children}
      </IconButton>
    </Tooltip>
  );
}
