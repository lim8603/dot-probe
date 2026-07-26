import { useCallback, useMemo, useState } from 'react';
import {
  Box,
  Checkbox,
  Divider,
  IconButton,
  ListItemText,
  Menu,
  MenuItem,
  Paper,
  Stack,
  Tooltip,
} from '@mui/material';
import {
  Add as ZoomInIcon,
  CropFree as FitIcon,
  Remove as ZoomOutIcon,
  Visibility as LayersIcon,
} from '@mui/icons-material';
import { useTranslation } from 'react-i18next';

import EmptyState from '../../components/EmptyState';
import LayoutCanvas, { type MapViewApi, type RobotMarker } from '../layout/LayoutCanvas';
import { useMapBackground } from '../layout/useMapBackground';
import { useOverlayDocument } from '../layout/useOverlayDocument';
import { EMPTY_OVERLAY } from '../layout/overlayTypes';
import { OVERLAY_LAYER_KEYS, type OverlayLayerKey } from '../layout/editorTools';
import RobotPopup from './RobotPopup';
import type { Robot } from './fleetTypes';

/**
 * 관제 실시간 맵 (ui_spec §3.2.1).
 *
 * 편집기와 **같은 캔버스**를 읽기 전용으로 쓴다 — 배경 타일(ADR-028)·존·경로는
 * 이미 `LayoutCanvas` 가 그리고, 관제가 더 얹는 것은 로봇 레이어 하나다. 전용
 * 2D 렌더러를 따로 두면 좌표계·타일 피라미드·미니맵이 두 벌이 되고, ADR-023 이
 * 단일 엔진(OpenLayers)으로 정리한 결정과도 어긋난다.
 *
 * 배경·오버레이는 **선택된 라이브 솔루션**에서 온다: 솔루션이 핀한 배경의 최신
 * 발행 버전이 타일과 extent 를, 그 솔루션의 오버레이 문서가 존·경로를 준다.
 */
export interface FleetMapProps {
  /** 관제 중인 라이브 솔루션 — 없으면 빈 상태. */
  solutionId: string | null;
  /** 그 솔루션이 핀한 배경. */
  mapId: string | null;
  robots: RobotMarker[];
  selectedRobotId: string | null;
  /** 선택된 로봇의 전체 상태 — 팝업이 배터리·연결까지 보여 준다. */
  selectedRobot: Robot | null;
  onSelectRobot: (robotId: string | null) => void;
}

const ALL_VISIBLE: Record<OverlayLayerKey, boolean> = {
  zones: true,
  links: true,
  nodes: true,
  anchors: true,
  equipments: true,
};

/** 점이 폴리곤 안인지 — ray casting. 존 라벨을 붙이는 용도라 경계는 대충 봐도 된다. */
function pointInPolygon(x: number, y: number, ring: number[][]): boolean {
  let inside = false;
  for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
    const [xi, yi] = ring[i];
    const [xj, yj] = ring[j];
    const straddles = yi > y !== yj > y;
    if (straddles && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) inside = !inside;
  }
  return inside;
}

export default function FleetMap({
  solutionId,
  mapId,
  robots,
  selectedRobotId,
  selectedRobot,
  onSelectRobot,
}: FleetMapProps) {
  const { t } = useTranslation('fleet');
  const { background } = useMapBackground(mapId);
  const { doc } = useOverlayDocument(solutionId ?? undefined);
  const [view, setView] = useState<MapViewApi | null>(null);
  const [visibility, setVisibility] = useState<Record<OverlayLayerKey, boolean>>(ALL_VISIBLE);
  const [layerMenuAt, setLayerMenuAt] = useState<HTMLElement | null>(null);

  const backgroundTiles = useMemo(
    () =>
      background && mapId
        ? { mapId, versionId: background.version.id, maxZoom: background.version.tile_max_zoom }
        : undefined,
    [background, mapId],
  );

  // 팝업은 마커와 같은 좌표에 붙는다 — 마커 목록에서 찾아야 팬/줌과 어긋나지 않는다.
  const selectedMarker = useMemo(
    () => robots.find((r) => r.robotId === selectedRobotId) ?? null,
    [robots, selectedRobotId],
  );

  const zoneLabel = useMemo(() => {
    if (!selectedMarker || !doc) return null;
    const zone = doc.zones.find((z) => pointInPolygon(selectedMarker.x, selectedMarker.y, z.polygon));
    return zone ? zone.name : null;
  }, [selectedMarker, doc]);

  const toggleLayer = useCallback(
    (key: OverlayLayerKey) => setVisibility((prev) => ({ ...prev, [key]: !prev[key] })),
    [],
  );

  if (!solutionId) {
    return (
      <Box sx={{ height: '100%', p: 2 }}>
        <EmptyState title={t('empty.liveTitle')} description={t('empty.liveDescription')} />
      </Box>
    );
  }

  return (
    // `LayoutCanvas` 는 `position: absolute; inset: 0` 이다 — **positioned 조상이
    // 없으면 뷰포트 기준으로 펼쳐져 화면 전체를 덮는다**(헤더까지 가린다).
    // 캔버스를 놓는 쪽이 반드시 자리를 잡아 줘야 한다.
    <Box sx={{ position: 'relative', width: '100%', height: '100%' }}>
      <LayoutCanvas
        doc={doc ?? EMPTY_OVERLAY}
        selection={null}
        renderKey={0}
        tool="select"
        readOnly
        visibility={visibility}
        extent={background?.extent}
        backgroundTiles={backgroundTiles}
        robots={robots}
        selectedRobotId={selectedRobotId}
        onSelectRobot={onSelectRobot}
        onViewReady={setView}
        popupAt={selectedMarker ? [selectedMarker.x, selectedMarker.y] : null}
        popup={
          selectedRobot && selectedMarker ? (
            <RobotPopup
              robot={selectedRobot}
              zoneLabel={zoneLabel}
              onClose={() => onSelectRobot(null)}
            />
          ) : null
        }
      />
      {/* 맵 툴바 (시안 `mapToolbarVert`) — 좌상단 세로. 휠/드래그로도 되지만
          터치·트랙패드에서 확대 배율을 정확히 한 계단씩 옮길 방법이 필요하고,
          "화면 맞춤"은 길을 잃었을 때 되돌아올 유일한 버튼이다. */}
      <Paper
        elevation={2}
        sx={{
          position: 'absolute',
          top: 12,
          left: 12,
          p: 0.75,
          display: 'flex',
          flexDirection: 'column',
          gap: 0.5,
          borderRadius: 2,
          border: 1,
          borderColor: 'divider',
        }}
      >
        <Tooltip title={t('map.zoomIn')} placement="right">
          <span>
            <IconButton size="small" disabled={!view} onClick={() => view?.zoomIn()} aria-label={t('map.zoomIn')}>
              <ZoomInIcon fontSize="small" />
            </IconButton>
          </span>
        </Tooltip>
        <Tooltip title={t('map.zoomOut')} placement="right">
          <span>
            <IconButton size="small" disabled={!view} onClick={() => view?.zoomOut()} aria-label={t('map.zoomOut')}>
              <ZoomOutIcon fontSize="small" />
            </IconButton>
          </span>
        </Tooltip>
        <Tooltip title={t('map.fit')} placement="right">
          <span>
            <IconButton size="small" disabled={!view} onClick={() => view?.fit()} aria-label={t('map.fit')}>
              <FitIcon fontSize="small" />
            </IconButton>
          </span>
        </Tooltip>
        <Divider flexItem />
        <Tooltip title={t('map.layers')} placement="right">
          <IconButton
            size="small"
            onClick={(e) => setLayerMenuAt(e.currentTarget)}
            aria-label={t('map.layers')}
          >
            <LayersIcon fontSize="small" />
          </IconButton>
        </Tooltip>
      </Paper>
      <Menu anchorEl={layerMenuAt} open={layerMenuAt !== null} onClose={() => setLayerMenuAt(null)}>
        {OVERLAY_LAYER_KEYS.map((key) => (
          <MenuItem key={key} dense onClick={() => toggleLayer(key)}>
            <Checkbox size="small" checked={visibility[key]} sx={{ mr: 0.5, p: 0.5 }} />
            <ListItemText primary={t(`map.layer.${key}`)} />
          </MenuItem>
        ))}
      </Menu>
      {/* 툴바가 미니맵/팝업과 겹치지 않게 캔버스 안쪽 여백은 캔버스가 잡는다. */}
      <Stack sx={{ display: 'none' }} />
    </Box>
  );
}
