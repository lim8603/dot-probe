/**
 * 레이아웃 편집기 (TASK-059A, `ui_spec` §4 / ADR-020 / ADR-023).
 *
 * **레이아웃 = 애그리거트가 아니라 합성**이다 — 이 화면은 빈 캔버스가 아니라
 * 솔루션이 핀한 배경(전역 마스터, 불변) 위에 솔루션 소유 오버레이를 편집한다.
 * 배경 자체는 여기서 절대 수정되지 않는다(임포트는 기준정보 > 배경 소관).
 *
 * 이번 슬라이스(059A tracer) = **존 폴리곤 1종**. 나머지 도구 6종(노드·링크·
 * 앵커·장비·좌표계·측정)은 툴바에 자리만 잡아두고 후속으로 넘긴다 — 나중에
 * 켜질 자리를 미리 확보해 두는 편이 UI 재배치보다 싸다.
 */
import { useCallback, useEffect, useMemo, useState } from 'react';
import { useParams } from 'react-router-dom';
import {
  Alert,
  Box,
  Button,
  Chip,
  CircularProgress,
  Divider,
  IconButton,
  MenuItem,
  Stack,
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import DeleteOutlineIcon from '@mui/icons-material/DeleteOutline';
import LayersIcon from '@mui/icons-material/Layers';
import LockIcon from '@mui/icons-material/Lock';
import PushPinIcon from '@mui/icons-material/PushPin';
import RedoIcon from '@mui/icons-material/Redo';
import UndoIcon from '@mui/icons-material/Undo';
import VisibilityIcon from '@mui/icons-material/Visibility';
import VisibilityOffIcon from '@mui/icons-material/VisibilityOff';
import { useTranslation } from 'react-i18next';

import { usePermission } from '../auth/usePermission';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import LayoutCanvas, { type EditorTool } from './LayoutCanvas';
import { EDITOR_TOOLS, FUTURE_OVERLAY_LAYERS } from './editorTools';
import { formatCoordinate, formatScale } from './mapProjection';
import { ZONE_TAXONOMY, type OverlayZone, type Vertex, type ZoneTaxonomy } from './overlayTypes';
import { useEditorHistory } from './useEditorHistory';
import { useOverlayDocument } from './useOverlayDocument';
import { useSolutionPin } from './useSolutionPin';

export default function LayoutEditorView() {
  const { id } = useParams<{ id: string }>();
  const { t } = useTranslation('solution');
  const dispatch = useAppDispatch();
  const canWrite = usePermission('solution:write');

  const overlay = useOverlayDocument(id);
  const pin = useSolutionPin(id);
  const history = useEditorHistory();
  const { reset } = history;

  const [tool, setTool] = useState<EditorTool>('select');
  const [selectedZoneId, setSelectedZoneId] = useState<string | null>(null);
  const [pointer, setPointer] = useState<number[] | undefined>(undefined);
  const [resolution, setResolution] = useState<number | undefined>(undefined);

  // 서버 판이 도착/재도착하면 이력을 비우고 그 위에서 다시 편집한다.
  useEffect(() => {
    if (!overlay.loading) reset(overlay.doc);
  }, [overlay.loading, overlay.doc, reset]);

  // live/retired 솔루션은 편집 자체가 거부되므로 읽기 전용으로 연다(ADR-020).
  const lifecycleLocked = pin.lifecycle !== null && pin.lifecycle !== 'draft';
  const readOnly = !canWrite || lifecycleLocked;

  const selectedZone = useMemo(
    () => history.doc.zones.find((z) => z.id === selectedZoneId) ?? null,
    [history.doc.zones, selectedZoneId],
  );

  const handleDrawZone = useCallback(
    (polygon: Vertex[]) => {
      const zone: OverlayZone = {
        id: crypto.randomUUID(),
        name: t('layoutEditor.newZoneName'),
        taxonomy: 'work',
        polygon,
      };
      history.run({ kind: 'add-zone', zone });
      setSelectedZoneId(zone.id);
      setTool('select');
    },
    [history, t],
  );

  const handleReshapeZone = useCallback(
    (zoneId: string, polygon: Vertex[]) => {
      const before = history.doc.zones.find((z) => z.id === zoneId)?.polygon;
      if (!before) return;
      // OL 이 피처를 이미 고쳐놨다 — 다시 그리면 드래그 상호작용이 끊긴다.
      history.run(
        { kind: 'reshape-zone', id: zoneId, before, after: polygon },
        { canvasAlreadyUpdated: true },
      );
    },
    [history],
  );

  const handleDeleteZone = useCallback(() => {
    if (!selectedZone) return;
    const index = history.doc.zones.findIndex((z) => z.id === selectedZone.id);
    history.run({ kind: 'delete-zone', zone: selectedZone, index });
    setSelectedZoneId(null);
  }, [history, selectedZone]);

  const handleEditZone = useCallback(
    (patch: Partial<Pick<OverlayZone, 'name' | 'taxonomy'>>) => {
      if (!selectedZone) return;
      const before = { name: selectedZone.name, taxonomy: selectedZone.taxonomy };
      history.run({ kind: 'edit-zone', id: selectedZone.id, before, after: { ...before, ...patch } });
    },
    [history, selectedZone],
  );

  const handleSave = useCallback(async () => {
    const outcome = await overlay.save(history.doc);
    if (outcome === 'saved') {
      reset(history.doc);
      dispatch(notificationEnqueued(t('layoutEditor.saved'), 'success'));
    } else if (outcome === 'error') {
      dispatch(notificationEnqueued(t('layoutEditor.saveFailed'), 'error'));
    }
  }, [overlay, history.doc, reset, dispatch, t]);

  // 키보드 — 도구 단축키, 삭제, Undo/Redo (ui_spec §4.2).
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      if (target && ['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName)) return;
      const mod = event.ctrlKey || event.metaKey;
      if (mod && event.key.toLowerCase() === 'z') {
        event.preventDefault();
        if (event.shiftKey) history.redo();
        else history.undo();
        return;
      }
      if (mod && event.key.toLowerCase() === 'y') {
        event.preventDefault();
        history.redo();
        return;
      }
      if (readOnly) return;
      if (event.key === 'Delete') handleDeleteZone();
      if (event.key.toLowerCase() === 'v') setTool('select');
      if (event.key.toLowerCase() === 'z' && !mod) setTool('zone');
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [history, handleDeleteZone, readOnly]);

  if (!id) return null;

  const zoneCount = history.doc.zones.length;

  return (
    <Stack sx={{ height: '100%', minHeight: 0 }}>
      {/* 헤더 밴드 — 무엇 위에서 무엇을 편집 중인가 + 저장 상태 */}
      <Stack
        direction="row"
        alignItems="center"
        spacing={1.25}
        sx={{
          flex: 'none',
          px: 2.5,
          height: 56,
          borderBottom: 1,
          borderColor: 'divider',
          bgcolor: 'background.paper',
        }}
      >
        <Typography variant="subtitle1" fontWeight={700} noWrap>
          {pin.solutionName || t('layoutEditor.untitled')}
        </Typography>
        {pin.lifecycle && (
          <Chip size="small" label={t(`solutions.lifecycle.${pin.lifecycle}`, pin.lifecycle)} />
        )}
        <Divider orientation="vertical" flexItem sx={{ my: 1.5 }} />
        <PushPinIcon sx={{ fontSize: 15, color: 'text.disabled' }} />
        <Typography variant="body2" color="text.secondary" noWrap data-testid="background-pin">
          {t('layoutEditor.backgroundPin', { name: pin.mapName, hash: pin.shortHash })}
        </Typography>
        <Chip
          size="small"
          variant="outlined"
          label={t('layoutEditor.backgroundReadOnly')}
          sx={{ height: 20, fontSize: 11 }}
        />
        <Box sx={{ flex: 1 }} />

        {readOnly ? (
          <Stack direction="row" alignItems="center" spacing={0.75}>
            <LockIcon sx={{ fontSize: 14, color: 'text.disabled' }} />
            <Typography variant="caption" color="text.disabled" noWrap>
              {lifecycleLocked
                ? t('layoutEditor.lockedByLifecycle')
                : t('layoutEditor.lockedByPermission')}
            </Typography>
          </Stack>
        ) : (
          <>
            <Typography
              variant="caption"
              fontWeight={600}
              color={history.dirty ? 'warning.main' : 'text.disabled'}
              noWrap
            >
              {history.dirty ? t('layoutEditor.unsaved') : t('layoutEditor.savedState')}
            </Typography>
            <Tooltip title={t('layoutEditor.undo')}>
              <span>
                <IconButton
                  size="small"
                  aria-label={t('layoutEditor.undo')}
                  disabled={!history.canUndo}
                  onClick={history.undo}
                >
                  <UndoIcon fontSize="small" />
                </IconButton>
              </span>
            </Tooltip>
            <Tooltip title={t('layoutEditor.redo')}>
              <span>
                <IconButton
                  size="small"
                  aria-label={t('layoutEditor.redo')}
                  disabled={!history.canRedo}
                  onClick={history.redo}
                >
                  <RedoIcon fontSize="small" />
                </IconButton>
              </span>
            </Tooltip>
            <Button
              variant="contained"
              size="small"
              disabled={!history.dirty || overlay.saving}
              onClick={() => void handleSave()}
            >
              {t('layoutEditor.save')}
            </Button>
          </>
        )}
      </Stack>

      {overlay.loadError && (
        <Alert severity="error" sx={{ borderRadius: 0 }}>
          {overlay.loadError}
        </Alert>
      )}
      {overlay.refusedReason && (
        <Alert severity="warning" sx={{ borderRadius: 0 }}>
          {overlay.refusedReason}
        </Alert>
      )}

      <Stack direction="row" sx={{ flex: 1, minHeight: 0 }}>
        {/* 도구 레일 — 9종 전부 자리를 잡되 후속 6종은 잠금 */}
        <Stack
          alignItems="center"
          spacing={1}
          sx={{
            flex: 'none',
            width: 60,
            py: 1.75,
            borderRight: 1,
            borderColor: 'divider',
            bgcolor: 'background.paper',
          }}
        >
          {EDITOR_TOOLS.map((entry) => {
            const Icon = entry.icon;
            const locked = !entry.available || readOnly;
            const active = !locked && entry.id === tool;
            return (
              <Stack key={entry.id} alignItems="center" spacing={0.25}>
                <Tooltip
                  title={
                    entry.available
                      ? t(`layoutEditor.tools.${entry.id}`)
                      : t('layoutEditor.tools.comingSoon', {
                          name: t(`layoutEditor.tools.${entry.id}`),
                        })
                  }
                >
                  <span>
                    <IconButton
                      size="small"
                      aria-label={t(`layoutEditor.tools.${entry.id}`)}
                      disabled={locked}
                      color={active ? 'primary' : 'default'}
                      onClick={() => {
                        if (entry.id === 'delete') handleDeleteZone();
                        else if (entry.id === 'select' || entry.id === 'zone') setTool(entry.id);
                      }}
                      sx={{
                        width: 40,
                        height: 40,
                        border: 1,
                        borderColor: active ? 'primary.main' : 'transparent',
                      }}
                    >
                      <Icon fontSize="small" />
                    </IconButton>
                  </span>
                </Tooltip>
                <Typography variant="caption" color="text.disabled" sx={{ fontSize: 9 }}>
                  {entry.shortcut}
                </Typography>
              </Stack>
            );
          })}
        </Stack>

        {/* 레이어 패널 — 배경(잠금) / 오버레이 */}
        <Stack
          spacing={0.25}
          sx={{
            flex: 'none',
            width: 220,
            p: 1.75,
            borderRight: 1,
            borderColor: 'divider',
            bgcolor: 'background.paper',
            overflowY: 'auto',
          }}
        >
          <Stack direction="row" alignItems="center" spacing={0.75} sx={{ mb: 0.75 }}>
            <LockIcon sx={{ fontSize: 12, color: 'text.disabled' }} />
            <Typography variant="overline" color="text.disabled">
              {t('layoutEditor.layers.background')}
            </Typography>
          </Stack>
          {['drawing', 'walls'].map((key) => (
            <Stack key={key} direction="row" alignItems="center" spacing={1} sx={{ px: 1, py: 0.75, opacity: 0.7 }}>
              <VisibilityIcon sx={{ fontSize: 15, color: 'text.disabled' }} />
              <Typography variant="body2" color="text.secondary" sx={{ flex: 1 }}>
                {t(`layoutEditor.layers.${key}`)}
              </Typography>
            </Stack>
          ))}

          <Typography variant="overline" color="text.disabled" sx={{ mt: 2 }}>
            {t('layoutEditor.layers.overlay')}
          </Typography>
          <Stack
            direction="row"
            alignItems="center"
            spacing={1}
            sx={{ px: 1, py: 0.75, borderRadius: 1, bgcolor: 'action.selected' }}
          >
            <VisibilityIcon sx={{ fontSize: 15, color: 'primary.main' }} />
            <Typography variant="body2" fontWeight={600} sx={{ flex: 1 }}>
              {t('layoutEditor.layers.zones')}
            </Typography>
            <Typography
              variant="caption"
              fontWeight={700}
              color="primary.main"
              data-testid="zone-layer-count"
            >
              {zoneCount}
            </Typography>
          </Stack>
          {FUTURE_OVERLAY_LAYERS.map((key) => (
            <Stack key={key} direction="row" alignItems="center" spacing={1} sx={{ px: 1, py: 0.75, opacity: 0.45 }}>
              <VisibilityOffIcon sx={{ fontSize: 15, color: 'text.disabled' }} />
              <Typography variant="body2" color="text.disabled" sx={{ flex: 1 }}>
                {t(`layoutEditor.layers.${key}`)}
              </Typography>
              <Typography variant="caption" color="text.disabled">
                0
              </Typography>
            </Stack>
          ))}
        </Stack>

        {/* 캔버스 */}
        <Box sx={{ flex: 1, minWidth: 0, position: 'relative' }}>
          {overlay.loading ? (
            <Stack alignItems="center" justifyContent="center" sx={{ height: '100%' }}>
              <CircularProgress size={28} />
            </Stack>
          ) : (
            <LayoutCanvas
              zones={history.doc.zones}
              selectedZoneId={selectedZoneId}
              renderKey={history.renderKey}
              tool={tool}
              readOnly={readOnly}
              onSelectZone={setSelectedZoneId}
              onDrawZone={handleDrawZone}
              onReshapeZone={handleReshapeZone}
              onPointerMove={setPointer}
              onResolutionChange={setResolution}
            />
          )}

          {overlay.conflict && (
            <Alert
              severity="warning"
              sx={{ position: 'absolute', top: 14, left: 14, right: 14, zIndex: 3 }}
              action={
                <Button color="inherit" size="small" onClick={() => void overlay.reload()}>
                  {t('layoutEditor.conflictReload')}
                </Button>
              }
            >
              {t('layoutEditor.conflictTitle')}
            </Alert>
          )}

          {!overlay.loading && !overlay.conflict && (
            <Typography
              variant="caption"
              sx={{
                position: 'absolute',
                top: 14,
                left: 14,
                zIndex: 2,
                px: 1.25,
                py: 0.5,
                borderRadius: 1,
                bgcolor: 'background.paper',
                color: 'text.disabled',
                fontWeight: 600,
              }}
            >
              {tool === 'zone'
                ? t('layoutEditor.hint.drawing')
                : t('layoutEditor.hint.idle', { name: pin.mapName })}
            </Typography>
          )}
        </Box>

        {/* 속성 패널 */}
        <Stack
          spacing={1.5}
          sx={{
            flex: 'none',
            width: 300,
            p: 2.25,
            borderLeft: 1,
            borderColor: 'divider',
            bgcolor: 'background.paper',
            overflowY: 'auto',
          }}
        >
          <Typography variant="overline" color="text.disabled">
            {t('layoutEditor.properties.title')}
          </Typography>

          {readOnly && (
            <Stack
              direction="row"
              alignItems="center"
              spacing={0.75}
              sx={{ p: 1.25, borderRadius: 1, bgcolor: 'action.hover' }}
            >
              <LockIcon sx={{ fontSize: 13, color: 'text.disabled' }} />
              <Typography variant="caption" color="text.disabled">
                {lifecycleLocked
                  ? t('layoutEditor.lockedByLifecycle')
                  : t('layoutEditor.lockedByPermission')}
              </Typography>
            </Stack>
          )}

          {selectedZone ? (
            <>
              <TextField
                size="small"
                label={t('layoutEditor.properties.name')}
                value={selectedZone.name}
                disabled={readOnly}
                onChange={(event) => handleEditZone({ name: event.target.value })}
              />
              <TextField
                select
                size="small"
                label={t('layoutEditor.properties.taxonomy')}
                value={selectedZone.taxonomy}
                disabled={readOnly}
                onChange={(event) =>
                  handleEditZone({ taxonomy: event.target.value as ZoneTaxonomy })
                }
              >
                {ZONE_TAXONOMY.map((value) => (
                  <MenuItem key={value} value={value}>
                    {t(`layoutEditor.taxonomy.${value}`)}
                  </MenuItem>
                ))}
              </TextField>
              <Stack
                direction="row"
                justifyContent="space-between"
                sx={{ px: 1.25, py: 1, borderRadius: 1, bgcolor: 'action.hover' }}
              >
                <Typography variant="caption" color="text.secondary">
                  {t('layoutEditor.properties.vertices')}
                </Typography>
                <Typography variant="body2" fontWeight={600}>
                  {selectedZone.polygon.length}
                </Typography>
              </Stack>
              <Button
                variant="outlined"
                color="error"
                size="small"
                startIcon={<DeleteOutlineIcon />}
                disabled={readOnly}
                onClick={handleDeleteZone}
              >
                {t('layoutEditor.properties.delete')}
              </Button>
            </>
          ) : (
            <Stack
              alignItems="center"
              spacing={1.25}
              sx={{ py: 4.5, px: 2, border: 1, borderStyle: 'dashed', borderColor: 'divider', borderRadius: 1 }}
            >
              <LayersIcon sx={{ color: 'text.disabled' }} />
              <Typography variant="caption" color="text.disabled" textAlign="center">
                {t('layoutEditor.properties.empty')}
              </Typography>
            </Stack>
          )}
        </Stack>
      </Stack>

      {/* 상태바 */}
      <Stack
        direction="row"
        alignItems="center"
        spacing={1.25}
        sx={{
          flex: 'none',
          height: 30,
          px: 2,
          borderTop: 1,
          borderColor: 'divider',
          bgcolor: 'action.hover',
          fontVariantNumeric: 'tabular-nums',
        }}
      >
        <Typography variant="caption" color="text.secondary" noWrap>
          {formatCoordinate(pointer)}
        </Typography>
        <Typography variant="caption" color="text.disabled">
          ·
        </Typography>
        <Typography variant="caption" color="text.secondary" noWrap>
          {t('layoutEditor.status.zoom', { scale: formatScale(resolution) })}
        </Typography>
        <Typography variant="caption" color="text.disabled">
          ·
        </Typography>
        <Typography variant="caption" color="text.secondary" noWrap>
          {selectedZone
            ? t('layoutEditor.status.selection', {
                name: selectedZone.name,
                vertices: selectedZone.polygon.length,
              })
            : t('layoutEditor.status.noSelection')}
        </Typography>
      </Stack>
    </Stack>
  );
}
