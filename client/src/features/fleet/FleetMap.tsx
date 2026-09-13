import { useCallback, useMemo, useState, type ReactNode } from 'react';
import {
  Box,
  Button,
  Checkbox,
  Divider,
  IconButton,
  ListItemText,
  Menu,
  MenuItem,
  Paper,
  Stack,
  Tooltip,
  Typography,
  alpha,
  useTheme,
} from '@mui/material';
import {
  Add as ZoomInIcon,
  CropFree as FitIcon,
  Remove as ZoomOutIcon,
  Visibility as LayersIcon,
} from '../../components/icons';
import { useTranslation } from 'react-i18next';

import EmptyState from '../../components/EmptyState';
import LayoutCanvas, {
  type EquipmentLiveState,
  type MapViewApi,
  type RobotMarker,
  type ZoneOccupancy,
} from '../layout/LayoutCanvas';
import { useMapBackground } from '../layout/useMapBackground';
import {
  effectiveEnabled,
  type OverrideKind,
  useSolutionOverrides,
} from './useSolutionOverrides';
import { useOverlayDocument } from '../layout/useOverlayDocument';
import { EMPTY_OVERLAY } from '../layout/overlayTypes';
import { DEFAULT_SITE_EXTENT } from '../layout/mapProjection';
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
  /** 그 솔루션이 핀한 배경 버전 — 관제가 까는 타일은 이 버전이다(0045). */
  mapVersionId: string | null;
  robots: RobotMarker[];
  selectedRobotId: string | null;
  /** 선택된 로봇의 전체 상태 — 팝업이 배터리·연결까지 보여 준다. */
  selectedRobot: Robot | null;
  /** 존 id → 점유 상태 (B11). 프레임에 없는 존은 빈 존으로 그대로 둔다. */
  zoneStates?: Record<string, ZoneOccupancy>;
  /** 설비 id → 실시간 상태 (B11, 충전기 중심). */
  equipmentStates?: Record<string, EquipmentLiveState>;
  onSelectRobot: (robotId: string | null) => void;
  /**
   * 초기 위치 지정 진행 중 (#113 A4-b) — 켜지면 클릭이 선택이 아니라 좌표
   * 찍기가 되고, 커서와 안내 배너로 그 사실을 알린다. 모드에 들어갔는지
   * 화면이 말해 주지 않으면 사용자는 로봇이 안 골라지는 것을 고장으로 읽는다.
   */
  seeding?: SeedingState | null;
  onSeedPoint?: (x: number, y: number) => void;
  onSeedCancel?: () => void;
  /** 팝업의 '초기 위치 지정' 액션 — 미지정이면 버튼을 숨긴다. */
  onStartSeeding?: () => void;
  onClearSeed?: () => void;
  seedBusy?: boolean;
  hasSeed?: boolean;
  /**
   * 되감기 타임라인의 이벤트 마커 표시 여부 (#119 Master 지시 — 로봇 수가
   * 많으면 마커가 타임라인을 뒤덮는다). 토글은 표시 옵션 메뉴에 함께 산다.
   */
  showEventMarks?: boolean;
  onToggleEventMarks?: () => void;
}

/** 초기 위치 지정 제스처의 두 단계 — 위치를 찍고, 이어서 방향을 찍는다. */
export interface SeedingState {
  /** 대상 로봇의 표시 이름(serial 우선). */
  label: string;
  /** `position` = 위치 클릭 대기, `heading` = 방향 클릭 대기. */
  stage: 'position' | 'heading';
}

/** 관제의 표시 옵션 = 오버레이 5종 + 경로·궤적 (B11 — 기존 토글 체계에 편입). */
type FleetLayerKey = OverlayLayerKey | 'paths';

const FLEET_LAYER_KEYS: readonly FleetLayerKey[] = [...OVERLAY_LAYER_KEYS, 'paths'];

const ALL_VISIBLE: Record<FleetLayerKey, boolean> = {
  zones: true,
  links: true,
  nodes: true,
  ports: true,
  equipments: true,
  paths: true,
};

/**
 * 선택 로봇의 "남은" 계획 경로 (B11 시안 문법 — 로봇 현재 위치 → 남은 노드
 * 체인). 서버는 전체 체인(node id)을 주고, 좌표는 오버레이 노드에서 푼다 —
 * 경로와 라우트 그래프가 한 기하를 공유해야 "그래프 위를 지나간다"가 성립한다.
 * 지나온 노드는 로봇에서 가장 가까운 구간을 찾아 잘라낸다.
 */
function remainingRoute(
  route: string[],
  nodes: Array<{ id: string; position: { x: number; y: number } }>,
  from: { x: number; y: number },
): Array<[number, number]> | null {
  const nodeAt = new Map(nodes.map((n) => [n.id, n.position]));
  const chain = route.flatMap((id): Array<[number, number]> => {
    const p = nodeAt.get(id);
    return p ? [[p.x, p.y]] : [];
  });
  if (chain.length === 0) return null;
  if (chain.length === 1) return [[from.x, from.y], chain[0]];

  // 로봇과 가장 가까운 구간(점-선분 거리)을 찾고, 그 구간의 끝부터가 남은 길이다.
  let bestSegment = 0;
  let bestDistance = Number.POSITIVE_INFINITY;
  for (let i = 0; i < chain.length - 1; i += 1) {
    const [ax, ay] = chain[i];
    const [bx, by] = chain[i + 1];
    const abx = bx - ax;
    const aby = by - ay;
    const lengthSq = abx * abx + aby * aby;
    const t = lengthSq === 0 ? 0 : Math.max(0, Math.min(1, ((from.x - ax) * abx + (from.y - ay) * aby) / lengthSq));
    const dx = from.x - (ax + abx * t);
    const dy = from.y - (ay + aby * t);
    const distance = dx * dx + dy * dy;
    if (distance < bestDistance) {
      bestDistance = distance;
      bestSegment = i;
    }
  }
  return [[from.x, from.y], ...chain.slice(bestSegment + 1)];
}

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
  mapVersionId,
  robots,
  selectedRobotId,
  selectedRobot,
  zoneStates,
  equipmentStates,
  onSelectRobot,
  seeding = null,
  onSeedPoint,
  onSeedCancel,
  onStartSeeding,
  onClearSeed,
  seedBusy = false,
  hasSeed = false,
  showEventMarks = true,
  onToggleEventMarks,
}: FleetMapProps) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  const { background } = useMapBackground(mapId, mapVersionId);
  const { doc } = useOverlayDocument(solutionId ?? undefined);
  // 라이브 층 (ADR-068). 오버레이는 **설계 원본**이라 꺼진 것도 그릴 수 있고,
  // 무엇이 꺼졌는지는 이 목록이 말한다.
  const overrides = useSolutionOverrides(solutionId ?? undefined);
  const [view, setView] = useState<MapViewApi | null>(null);
  const [visibility, setVisibility] = useState<Record<FleetLayerKey, boolean>>(ALL_VISIBLE);
  const [layerMenuAt, setLayerMenuAt] = useState<HTMLElement | null>(null);

  /**
   * 실효 「사용」 — **오버라이드가 있으면 그것, 없으면 설계값** (ADR-068).
   *
   * 캔버스의 [`SelectionKind`] 다섯과 오버라이드 여섯 중 다섯이 같은 낱말이라 그대로
   * 넘긴다(여섯째 `robot` 은 객체가 아니라 로봇이고, 마커 쪽이 따로 읽는다).
   */
  const enabledOf = useCallback(
    (kind: string, id: string, design: boolean) =>
      effectiveEnabled(overrides.map, kind as OverrideKind, id, design),
    [overrides.map],
  );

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

  /**
   * 위치를 모르는 로봇의 팝업 앵커 (이월 A4-a).
   *
   * 측위 전 로봇은 마커가 없다 — 그릴 좌표가 없기 때문이다. 그런데 팝업이
   * 마커에만 붙어 있으면 **초기 위치 지정이 그 로봇에게만 닿지 않는다**:
   * 시드가 가장 필요한 로봇이 정확히 그 로봇이다. 앵커를 현장 중앙으로 두어
   * 팝업이 서게 하고, 팝업이 "위치 미상"이라고 직접 말한다.
   *
   * 뷰 중심이 아니라 **현장 extent 중심**을 쓴다 — 초기 뷰가 현장을 담게
   * 맞춰지므로(#110) 화면 가운데와 사실상 같은 자리이고, 팬·줌에 따라 팝업이
   * 미끄러지지 않는다.
   */
  const popupAnchor = useMemo<[number, number] | null>(() => {
    if (selectedMarker) return [selectedMarker.x, selectedMarker.y];
    if (!selectedRobot) return null;
    const [minX, minY, maxX, maxY] = background?.extent ?? DEFAULT_SITE_EXTENT;
    return [(minX + maxX) / 2, (minY + maxY) / 2];
  }, [selectedMarker, selectedRobot, background]);

  const zoneLabel = useMemo(() => {
    if (!selectedMarker || !doc) return null;
    const zone = doc.zones.find((z) => pointInPolygon(selectedMarker.x, selectedMarker.y, z.polygon));
    return zone ? zone.name : null;
  }, [selectedMarker, doc]);

  // 계획 경로·궤적 (B11) — 선택 로봇에만, 경로·궤적 토글이 켜져 있을 때만.
  const routeLine = useMemo(() => {
    if (!visibility.paths || !selectedMarker || !selectedRobot || !doc) return null;
    if (selectedRobot.route.length === 0) return null;
    return remainingRoute(selectedRobot.route, doc.nodes, selectedMarker);
  }, [visibility.paths, selectedMarker, selectedRobot, doc]);

  const trailLine = useMemo(() => {
    if (!visibility.paths || !selectedMarker || !selectedRobot) return null;
    return selectedRobot.trail.length > 1 ? selectedRobot.trail : null;
  }, [visibility.paths, selectedMarker, selectedRobot]);

  const toggleLayer = useCallback(
    (key: FleetLayerKey) => setVisibility((prev) => ({ ...prev, [key]: !prev[key] })),
    [],
  );

  // 범례 글리프 (시안 문법). 테마색을 써야 캔버스의 실제 표시와 같은 색으로
  // 읽힌다 — 정적 상수로 두면 다크 전환에서 어긋난다.
  const MAP_LEGEND = useMemo(() => {
    const primary = theme.palette.primary.main;
    const secondary = theme.palette.secondary.main;
    const success = theme.palette.success.main;
    const warn = '#F57C00';
    const graph = alpha(theme.palette.info.main, 0.5);
    const off = theme.palette.text.disabled;
    const svg = (children: ReactNode) => (
      <svg width={24} height={12} viewBox="0 0 24 12" fill="none" aria-hidden>
        {children}
      </svg>
    );
    return [
      {
        key: 'robot' as const,
        // 캔버스 마커와 **같은 도형**이라야 범례가 범례 노릇을 한다 — 원판 +
        // 시안 `navArrow` 화살촉(#121: 종전 글리프는 정삼각형이었다).
        glyph: svg(
          <>
            <circle cx={12} cy={6} r={5.4} fill={primary} stroke="#fff" strokeWidth={1.2} />
            <g transform="rotate(45 12 6) translate(12 6) scale(0.27) translate(-12 -12)">
              <path
                d="M12 3.4 19.6 20.6a.6.6 0 0 1-.83.75L12 17.9l-6.77 3.45a.6.6 0 0 1-.83-.75z"
                fill="#fff"
              />
            </g>
          </>,
        ),
      },
      {
        key: 'graph' as const,
        glyph: svg(
          <>
            <line x1={1} y1={6} x2={23} y2={6} stroke={graph} strokeWidth={2} />
            <circle cx={7} cy={6} r={2.4} fill={theme.palette.background.paper} stroke={graph} strokeWidth={1.6} />
            <circle cx={17} cy={6} r={2.4} fill={theme.palette.background.paper} stroke={graph} strokeWidth={1.6} />
          </>,
        ),
      },
      {
        key: 'trail' as const,
        glyph: svg(<line x1={1} y1={6} x2={23} y2={6} stroke={primary} strokeWidth={3.2} strokeLinecap="round" opacity={0.95} />),
      },
      {
        key: 'planned' as const,
        glyph: svg(
          <>
            <line x1={1} y1={6} x2={19} y2={6} stroke={primary} strokeWidth={2.2} strokeDasharray="5 4" strokeLinecap="round" />
            <path d="M18 3.5 21.5 6 18 8.5" stroke={primary} strokeWidth={1.8} strokeLinecap="round" fill="none" />
          </>,
        ),
      },
      {
        key: 'zoneOccupied' as const,
        glyph: svg(
          <>
            <rect x={1.2} y={1.7} width={21.6} height={8.6} rx={1.5} fill={alpha(primary, 0.18)} stroke={primary} strokeWidth={1.6} />
            <path d="M5 10 9 2M10 10 14 2M15 10 19 2" stroke={primary} strokeWidth={1} opacity={0.8} />
          </>,
        ),
      },
      {
        key: 'zoneReserved' as const,
        glyph: svg(
          <rect x={1.2} y={1.7} width={21.6} height={8.6} rx={1.5} fill="none" stroke={warn} strokeWidth={1.6} strokeDasharray="3 2.5" />,
        ),
      },
      {
        // 꺼짐 어휘 한 줄 (ADR-068) — 회색 + 점선. 도형 하나에 셋을 담았다:
        // 영역(테두리) · 링크(선) · 점 객체(원). 라벨 글자는 맵이 함께 적는다.
        key: 'disabled' as const,
        glyph: svg(
          <>
            <rect x={0.8} y={1.8} width={12} height={8.4} rx={1.5} fill={alpha(off, 0.1)} stroke={off} strokeWidth={1.6} strokeDasharray="5 4" />
            <line x1={14.4} y1={6} x2={23.2} y2={6} stroke={off} strokeWidth={2} strokeDasharray="5 4" />
            <circle cx={18.8} cy={6} r={2.4} fill={theme.palette.background.paper} stroke={off} strokeWidth={1.6} strokeDasharray="2 2" />
          </>,
        ),
      },
      {
        key: 'equipment' as const,
        glyph: svg(
          <>
            <rect x={0.8} y={2.2} width={6.4} height={7} rx={1.6} fill={secondary} stroke={secondary} strokeWidth={1.4} />
            <rect x={8.8} y={2.2} width={6.4} height={7} rx={1.6} fill="none" stroke={success} strokeWidth={1.4} />
            <rect x={16.8} y={2.2} width={6.4} height={7} rx={1.6} fill="none" stroke={warn} strokeWidth={1.4} strokeDasharray="2.4 2" />
          </>,
        ),
      },
    ];
  }, [theme]);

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
    <Box
      sx={{
        position: 'relative',
        width: '100%',
        height: '100%',
        // 모드에 들어갔다는 신호는 배너만으로 부족하다 — 사용자의 시선은 배너가
        // 아니라 지도에 있다. 커서가 바뀌어야 클릭 직전에 알아챈다.
        ...(seeding ? { cursor: 'crosshair' } : null),
      }}
    >
      <LayoutCanvas
        doc={doc ?? EMPTY_OVERLAY}
        selection={null}
        renderKey={0}
        tool="select"
        readOnly
        visibility={visibility}
        extent={background?.extent}
        backgroundTiles={backgroundTiles}
        enabledOf={enabledOf}
        offLabel={t('map.disabledTag')}
        robots={robots}
        selectedRobotId={selectedRobotId}
        subdued
        bottomClearance={88}
        zoneStates={zoneStates}
        equipmentStates={equipmentStates}
        routeLine={routeLine}
        trailLine={trailLine}
        onSelectRobot={onSelectRobot}
        pickPoint={Boolean(seeding)}
        onPickPoint={onSeedPoint}
        onViewReady={setView}
        popupAt={popupAnchor}
        popup={
          selectedRobot ? (
            <RobotPopup
              robot={selectedRobot}
              zoneLabel={zoneLabel}
              poseKnown={selectedMarker !== null}
              onClose={() => onSelectRobot(null)}
              onStartSeeding={onStartSeeding}
              onClearSeed={onClearSeed}
              hasSeed={hasSeed}
              seedBusy={seedBusy}
            />
          ) : null
        }
      />
      {/* 초기 위치 지정 안내 — 모드 중에만. 지도 위 최상단 가운데라 시선이
          지도에 있는 채로 읽힌다(좌상단 툴바·좌하단 미니맵과 겹치지 않는다). */}
      {seeding && (
        <Paper
          elevation={3}
          data-seed-banner
          sx={{
            position: 'absolute',
            top: 12,
            left: '50%',
            transform: 'translateX(-50%)',
            px: 2,
            py: 1,
            zIndex: 3,
            display: 'flex',
            alignItems: 'center',
            gap: 1.5,
            borderRadius: 2,
            border: 1,
            borderColor: 'primary.main',
          }}
        >
          <Typography variant="body2">
            {t(`seed.hint.${seeding.stage}`, { robot: seeding.label })}
          </Typography>
          <Button size="small" onClick={onSeedCancel}>
            {t('seed.cancel')}
          </Button>
        </Paper>
      )}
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
        {FLEET_LAYER_KEYS.map((key) => (
          <MenuItem key={key} dense onClick={() => toggleLayer(key)}>
            <Checkbox size="small" checked={visibility[key]} sx={{ mr: 0.5, p: 0.5 }} />
            <ListItemText primary={t(`map.layer.${key}`)} />
          </MenuItem>
        ))}
        {/* 되감기 타임라인 이벤트 마커 (#119) — 맵 레이어는 아니지만 "무엇을
            표시할 것인가"라는 같은 질문이라 같은 메뉴에 산다. */}
        {onToggleEventMarks && (
          <MenuItem dense onClick={onToggleEventMarks}>
            <Checkbox size="small" checked={showEventMarks} sx={{ mr: 0.5, p: 0.5 }} />
            <ListItemText primary={t('rewind.eventMarks')} />
          </MenuItem>
        )}
        {/* 범례 (B11 시안) — 표시 옵션과 한 자리: 켜고 끄는 것과 "이게 무슨
            표시인가"는 같은 질문의 두 면이다. */}
        <Divider sx={{ my: 0.5 }} />
        <Typography variant="caption" color="text.secondary" sx={{ px: 2, fontWeight: 700 }}>
          {t('map.legendTitle')}
        </Typography>
        {MAP_LEGEND.map((item) => (
          <Stack
            key={item.key}
            direction="row"
            spacing={1}
            alignItems="center"
            sx={{ px: 2, py: 0.4 }}
          >
            {item.glyph}
            <Typography variant="caption" color="text.secondary">
              {t(`map.legend.${item.key}`)}
            </Typography>
          </Stack>
        ))}
      </Menu>
      {/* 툴바가 미니맵/팝업과 겹치지 않게 캔버스 안쪽 여백은 캔버스가 잡는다. */}
      <Stack sx={{ display: 'none' }} />
    </Box>
  );
}
