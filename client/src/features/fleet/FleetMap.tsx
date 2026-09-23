import { useCallback, useMemo, useState, type ReactNode } from 'react';
import {
  Box,
  Button,
  Checkbox,
  Chip,
  Divider,
  IconButton,
  InputBase,
  List,
  ListItemButton,
  ListItemText,
  Menu,
  MenuItem,
  Paper,
  Popover,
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
  Search as SearchIcon,
  Visibility as LayersIcon,
} from '../../components/icons';
import { useTranslation } from 'react-i18next';
import { fs } from '../../theme/tokens';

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
  isOverridePending,
  type OverrideKind,
  overrideOf,
  useSolutionOverrides,
} from './useSolutionOverrides';
import MapObjectPopup, { type MapObjectKind } from './MapObjectPopup';
import OffObjectsBadge from './OffObjectsBadge';
import { usePermission } from '../auth/usePermission';
import { portEnabled } from '../layout/overlayTypes';
import type { EditorSelection } from '../layout/LayoutCanvas';
import { useOverlayDocument } from '../layout/useOverlayDocument';
import { EMPTY_OVERLAY } from '../layout/overlayTypes';
import { DEFAULT_SITE_EXTENT } from '../layout/mapProjection';
import { OVERLAY_LAYER_KEYS, type OverlayLayerKey } from '../layout/editorTools';
import RobotPopup from './RobotPopup';
import type { AlarmLive, Robot } from './fleetTypes';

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
  /** 선택된 로봇에 서 있는 최고 등급 활성 알람 — 팝업의 사유 한 줄. */
  selectedRobotAlarm?: AlarmLive | null;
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

/** 툴바 검색이 찾는 넷 (디자인 2026-09-20 ⓐ) — 맵 위의 대상을 이름으로 찾아 그 자리로 데려간다. */
type SearchKind = 'robot' | 'equipment' | 'node' | 'zone';

interface SearchHit {
  kind: SearchKind;
  id: string;
  name: string;
  /** 로봇 · 설비면 상태, 노드면 id, 영역이면 분류. */
  sub: string | null;
  at: [number, number] | null;
}

/** 시안 `searchMenu` 의 폭 — 표시 옵션 메뉴와 같은 조각이다. */
const SEARCH_WIDTH = 238;

// 포트 개수 배지는 관제에서 로봇 라벨을 가린다 — 기본은 끄고 표시 옵션에서 켠다.
const DEFAULT_VISIBLE: Record<FleetLayerKey, boolean> = {
  zones: true,
  links: true,
  nodes: true,
  ports: false,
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
  selectedRobotAlarm = null,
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
  const [visibility, setVisibility] = useState<Record<FleetLayerKey, boolean>>(DEFAULT_VISIBLE);
  const [layerMenuAt, setLayerMenuAt] = useState<HTMLElement | null>(null);
  // 툴바 검색 (B74) — 표시 옵션 메뉴와 자리를 다툰다: 하나가 열리면 다른 쪽은 닫힌다.
  const [searchAt, setSearchAt] = useState<HTMLElement | null>(null);
  const [query, setQuery] = useState('');
  /**
   * 맵에서 고른 월드 객체 (ADR-068) — **라이브 솔루션에 묶어** 든다.
   *
   * 묶는 이유: 라이브가 바뀌면 앞 솔루션의 객체 id 가 남고, 그 팝업은 없는 객체를
   * 가리킨다. 효과로 지우면 한 프레임 동안 그 상태가 화면에 선다.
   *
   * 로봇 선택과는 **자리를 다툰다** — 팝업 앵커가 하나뿐이라 둘을 동시에 띄우면
   * 어느 것의 「사용」인지 알 수 없다. 한쪽을 고르면 다른 쪽이 풀린다.
   */
  const [objectPick, setObjectPick] = useState<{
    solution: string | null;
    sel: EditorSelection;
  } | null>(null);
  const picked = objectPick && objectPick.solution === solutionId ? objectPick.sel : null;
  const canOverride = usePermission('fleet:override');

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
   * 고른 객체를 오버레이에서 찾아, 팝업이 쓸 것을 한 자리에서 낸다.
   *
   * 좌표를 여기서 정하는 이유: 다섯 객체가 저마다 다른 기하를 들고 있고(폴리곤 ·
   * 점 · 선), 팝업은 **그 객체 위에** 서야 한다. 캔버스는 앵커를 좌표로만 받는다.
   */
  const objectCard = useMemo(() => {
    if (!picked || !doc) return null;
    const kind = picked.kind as MapObjectKind;
    const t1 = (v: string | undefined | null) => (v && v.length > 0 ? v : null);

    switch (kind) {
      case 'zone': {
        const zone = doc.zones.find((z) => z.id === picked.id);
        if (!zone) return null;
        // 폴리곤의 무게중심이 아니라 **정점 평균** — 오목한 영역에서도 대개 안쪽에
        // 떨어지고, 계산이 한 줄이라 어긋날 자리가 없다.
        const n = zone.polygon.length;
        const at: [number, number] = [
          zone.polygon.reduce((s, [x]) => s + x, 0) / n,
          zone.polygon.reduce((s, [, y]) => s + y, 0) / n,
        ];
        return {
          kind,
          id: zone.id,
          name: t1(zone.name),
          detail: t('override.zoneTaxonomy', { taxonomy: zone.taxonomy }),
          design: zone.enabled ?? true,
          at,
        };
      }
      case 'node': {
        const node = doc.nodes.find((n) => n.id === picked.id);
        if (!node) return null;
        return {
          kind,
          id: node.id,
          name: t1(node.label),
          detail: null,
          design: node.enabled ?? true,
          at: [node.position.x, node.position.y] as [number, number],
        };
      }
      case 'link': {
        const link = doc.links.find((l) => l.id === picked.id);
        if (!link) return null;
        const from = doc.nodes.find((n) => n.id === link.from);
        const to = doc.nodes.find((n) => n.id === link.to);
        if (!from || !to) return null;
        return {
          kind,
          id: link.id,
          name: t1(`${from.label ?? from.id} → ${to.label ?? to.id}`),
          detail: null,
          design: link.enabled ?? true,
          at: [
            (from.position.x + to.position.x) / 2,
            (from.position.y + to.position.y) / 2,
          ] as [number, number],
        };
      }
      case 'port': {
        const port = doc.ports.find((pt) => pt.id === picked.id);
        if (!port) return null;
        const contact = doc.nodes.find((n) => n.id === port.node_id);
        if (!contact) return null;
        return {
          kind,
          id: port.id,
          name: t1(port.label),
          // 포트만 설계값이 두 층이다(ADR-066 Amendment 3) — 배치 오버라이드가
          // 개체 설계값을 덮고, 그 실효값 위에 다시 운영 오버라이드가 얹힌다.
          detail: port.level == null ? null : t('override.portLevel', { level: port.level }),
          design: portEnabled(port),
          at: [contact.position.x, contact.position.y] as [number, number],
        };
      }
      case 'equipment': {
        const eq = doc.equipments.find((e) => e.id === picked.id);
        if (!eq) return null;
        return {
          kind,
          id: eq.id,
          name: t1(eq.label ?? eq.type_name ?? eq.equipment_type),
          detail: t1(eq.type_name ?? eq.equipment_type),
          design: eq.enabled ?? true,
          at: [eq.pose.x, eq.pose.y] as [number, number],
        };
      }
      default:
        return null;
    }
  }, [picked, doc, t]);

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
    // 객체가 고른 쪽이면 그 객체 위에 선다 — 로봇과 자리를 다투므로 둘 중 하나다.
    if (objectCard) return objectCard.at;
    if (selectedMarker) return [selectedMarker.x, selectedMarker.y];
    if (!selectedRobot) return null;
    const [minX, minY, maxX, maxY] = background?.extent ?? DEFAULT_SITE_EXTENT;
    return [(minX + maxX) / 2, (minY + maxY) / 2];
  }, [objectCard, selectedMarker, selectedRobot, background]);


  /**
   * 오버라이드 한 줄이 가리키는 것의 사람 이름 — 「지금 꺼진 것」 목록이 쓴다.
   *
   * 이 자리에 있는 이유: 목록은 `{kind, object_id}` 만 들고 오고, 이름은 오버레이에만
   * 있다. 로봇은 오버레이에 없고 **시리얼이 곧 이름**이다(ADR-068 A2 결정 11).
   * 찾지 못하면 `null` 을 내어 목록이 id 를 대신 적는다 — 승격을 건너온 고아 행이
   * 그렇게 보이고, 운영자는 그 줄을 지우면 된다(결정 9).
   */
  const overrideName = useCallback(
    (kind: OverrideKind, objectId: string): string | null => {
      if (kind === 'robot') return objectId;
      if (!doc) return null;
      switch (kind) {
        case 'zone':
          return doc.zones.find((z) => z.id === objectId)?.name ?? null;
        case 'node':
          return doc.nodes.find((n) => n.id === objectId)?.label ?? null;
        case 'link': {
          const link = doc.links.find((l) => l.id === objectId);
          if (!link) return null;
          const from = doc.nodes.find((n) => n.id === link.from);
          const to = doc.nodes.find((n) => n.id === link.to);
          return `${from?.label ?? link.from} → ${to?.label ?? link.to}`;
        }
        case 'port':
          return doc.ports.find((pt) => pt.id === objectId)?.label ?? null;
        case 'equipment': {
          const eq = doc.equipments.find((e) => e.id === objectId);
          return eq ? (eq.label ?? eq.type_name ?? eq.equipment_type) : null;
        }
        default:
          return null;
      }
    },
    [doc],
  );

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

  /** 목적지 칩의 글 — 경로의 마지막 노드 이름. 이름이 없으면 id 가 그 자리를 든다. */
  const routeDestLabel = useMemo(() => {
    if (!routeLine || !selectedRobot || !doc) return null;
    const lastId = selectedRobot.route[selectedRobot.route.length - 1];
    const node = doc.nodes.find((n) => n.id === lastId);
    return t('map.destination', { name: node?.label ?? lastId });
  }, [routeLine, selectedRobot, doc, t]);

  const trailLine = useMemo(() => {
    if (!visibility.paths || !selectedMarker || !selectedRobot) return null;
    return selectedRobot.trail.length > 1 ? selectedRobot.trail : null;
  }, [visibility.paths, selectedMarker, selectedRobot]);

  const toggleLayer = useCallback(
    (key: FleetLayerKey) => setVisibility((prev) => ({ ...prev, [key]: !prev[key] })),
    [],
  );

  /**
   * 검색 후보 — 관제가 이미 든 목록 넷 위의 걸러내기(계약 요청 없음). 비어 있으면 전부:
   * 무엇을 찾을 수 있는지가 먼저 보인다. 이름과 id 둘 다 잡는다(`R-018` · 「충전기 C1」).
   */
  const searchHits = useMemo<SearchHit[]>(() => {
    const q = query.trim().toLowerCase();
    const matches = (...texts: Array<string | null | undefined>) =>
      q === '' || texts.some((text) => text != null && text.toLowerCase().includes(q));
    const hits: SearchHit[] = [];
    for (const r of robots) {
      if (matches(r.label, r.robotId)) {
        hits.push({
          kind: 'robot',
          id: r.robotId,
          name: r.label,
          sub: r.status ? t(`status.${r.status}`) : t('status.unknown'),
          at: [r.x, r.y],
        });
      }
    }
    for (const eq of doc?.equipments ?? []) {
      const name = eq.label ?? eq.type_name ?? eq.equipment_type;
      if (matches(name, eq.id)) {
        const live = equipmentStates?.[eq.id];
        hits.push({
          kind: 'equipment',
          id: eq.id,
          name,
          sub: live ? t(`map.equipmentState.${live}`) : (eq.type_name ?? null),
          at: [eq.pose.x, eq.pose.y],
        });
      }
    }
    for (const n of doc?.nodes ?? []) {
      if (matches(n.label, n.id)) {
        hits.push({ kind: 'node', id: n.id, name: n.label ?? n.id, sub: n.label ? n.id : null, at: [n.position.x, n.position.y] });
      }
    }
    for (const z of doc?.zones ?? []) {
      if (matches(z.name, z.id)) {
        const count = z.polygon.length;
        const at: [number, number] = [
          z.polygon.reduce((s, [x]) => s + x, 0) / count,
          z.polygon.reduce((s, [, y]) => s + y, 0) / count,
        ];
        hits.push({ kind: 'zone', id: z.id, name: z.name || z.id, sub: t('override.zoneTaxonomy', { taxonomy: z.taxonomy }), at });
      }
    }
    return hits;
  }, [query, robots, doc, equipmentStates, t]);

  /**
   * 고른 뒤 = ① 맵이 그 자리로 이동 ② 선택(맵에서 직접 누른 것과 같은 상태 — 로봇은 로봇
   * 팝업, 나머지는 객체 팝업 + 캔버스 선택 강조) ③ 팝오버는 닫힌다. 시안은 노드 · 영역에
   * 강조 링만 남기지만 구현에는 이미 다섯 객체의 팝업이 있어 그 관용구를 따른다(#198 방침).
   */
  const pickHit = useCallback(
    (hit: SearchHit) => {
      setSearchAt(null);
      setQuery('');
      if (hit.at) view?.centerOn(hit.at[0], hit.at[1]);
      if (hit.kind === 'robot') {
        setObjectPick(null);
        onSelectRobot(hit.id);
        return;
      }
      onSelectRobot(null);
      setObjectPick({ solution: solutionId, sel: { kind: hit.kind, id: hit.id } });
    },
    [view, solutionId, onSelectRobot],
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
        selection={picked}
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
        routeDestLabel={routeDestLabel}
        trailLine={trailLine}
        onSelect={(sel) => {
          // 로봇과 자리를 다툰다 — 객체를 고르면 로봇 선택을 놓는다.
          setObjectPick(sel ? { solution: solutionId, sel } : null);
          if (sel) onSelectRobot(null);
        }}
        onSelectRobot={(robotId) => {
          if (robotId) setObjectPick(null);
          onSelectRobot(robotId);
        }}
        pickPoint={Boolean(seeding)}
        onPickPoint={onSeedPoint}
        onViewReady={setView}
        popupAt={popupAnchor}
        popup={
          objectCard ? (
            <MapObjectPopup
              kind={objectCard.kind}
              objectId={objectCard.id}
              name={objectCard.name}
              detail={objectCard.detail}
              enabled={effectiveEnabled(
                overrides.map,
                objectCard.kind,
                objectCard.id,
                objectCard.design,
              )}
              design={objectCard.design}
              override={overrideOf(overrides.map, objectCard.kind, objectCard.id)}
              canWrite={canOverride}
              busy={isOverridePending(overrides.pending, objectCard.kind, objectCard.id)}
              onClose={() => setObjectPick(null)}
              onToggle={(next) => void overrides.set(objectCard.kind, objectCard.id, next)}
              onSetReason={(reason) =>
                void overrides.set(
                  objectCard.kind,
                  objectCard.id,
                  effectiveEnabled(
                    overrides.map,
                    objectCard.kind,
                    objectCard.id,
                    objectCard.design,
                  ),
                  reason,
                )
              }
              onRevert={() => void overrides.clear(objectCard.kind, objectCard.id)}
            />
          ) : selectedRobot ? (
            <RobotPopup
              robot={selectedRobot}
              zoneLabel={zoneLabel}
              poseKnown={selectedMarker !== null}
              alarm={selectedRobotAlarm}
              onClose={() => onSelectRobot(null)}
              onStartSeeding={onStartSeeding}
              onClearSeed={onClearSeed}
              hasSeed={hasSeed}
              seedBusy={seedBusy}
              // 로봇을 가리키는 이름은 **시리얼**이다 (ADR-068 Amendment 2 결정 11) —
              // 관제는 선언의 인스턴스 uuid 를 버리고 시리얼로 로스터를 조인하므로,
              // uuid 로 오버라이드를 걸면 저장은 되고 아무 일도 일어나지 않는다.
              // 시리얼 없이 붙은 로봇은 **끌 이름이 없다**.
              override={
                selectedRobot.serialNumber
                  ? overrideOf(overrides.map, 'robot', selectedRobot.serialNumber)
                  : undefined
              }
              canOverride={canOverride && Boolean(selectedRobot.serialNumber)}
              overrideBlockedReason={
                selectedRobot.serialNumber ? undefined : t('override.robotNeedsSerial')
              }
              overrideBusy={
                selectedRobot.serialNumber
                  ? isOverridePending(overrides.pending, 'robot', selectedRobot.serialNumber)
                  : false
              }
              onToggleOverride={(next) => {
                const serial = selectedRobot.serialNumber;
                if (serial) void overrides.set('robot', serial, next);
              }}
              onSetOverrideReason={(reason) => {
                const serial = selectedRobot.serialNumber;
                if (serial) void overrides.set('robot', serial, selectedRobot.enabled !== false, reason);
              }}
              onRevertOverride={() => {
                const serial = selectedRobot.serialNumber;
                if (serial) void overrides.clear('robot', serial);
              }}
            />
          ) : null
        }
      />
      {/* 「지금 꺼진 것」 (ADR-068) — 되감기 줄의 라이브 배지 옆 알약 버튼(🧭 5차 · 포털).
          오버라이드는 맵의 객체와 짝지어 읽어야 하므로 상태는 여기 두고 자리만 바에 빌린다. */}
      <OffObjectsBadge
        rows={overrides.rows}
        canWrite={canOverride}
        nameOf={overrideName}
        onRevert={(kind, objectId) => void overrides.clear(kind, objectId)}
        onPick={(kind, objectId) => {
          // 로봇은 월드 객체가 아니라 제 팝업으로 간다 — 목록에서 고른 것이 맵에서
          // 열려야 짝지어 읽는다는 규칙이 성립한다.
          if (kind === 'robot') {
            const match = robots.find((r) => r.label === objectId);
            setObjectPick(null);
            onSelectRobot(match ? match.robotId : null);
            return;
          }
          onSelectRobot(null);
          setObjectPick({ solution: solutionId, sel: { kind, id: objectId } });
        }}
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
          <Button variant="outlined" color="inherit" onClick={onSeedCancel}>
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
            <IconButton disabled={!view} onClick={() => view?.zoomIn()} aria-label={t('map.zoomIn')}>
              <ZoomInIcon fontSize="small" />
            </IconButton>
          </span>
        </Tooltip>
        <Tooltip title={t('map.zoomOut')} placement="right">
          <span>
            <IconButton disabled={!view} onClick={() => view?.zoomOut()} aria-label={t('map.zoomOut')}>
              <ZoomOutIcon fontSize="small" />
            </IconButton>
          </span>
        </Tooltip>
        <Tooltip title={t('map.fit')} placement="right">
          <span>
            <IconButton disabled={!view} onClick={() => view?.fit()} aria-label={t('map.fit')}>
              <FitIcon fontSize="small" />
            </IconButton>
          </span>
        </Tooltip>
        <Divider flexItem />
        <Tooltip title={t('map.layers')} placement="right">
          <IconButton
            onClick={(e) => {
              setSearchAt(null);
              setLayerMenuAt(e.currentTarget);
            }}
            aria-label={t('map.layers')}
          >
            <LayersIcon fontSize="small" />
          </IconButton>
        </Tooltip>
        <Tooltip title={t('map.search')} placement="right">
          <IconButton
            color={searchAt ? 'primary' : 'default'}
            onClick={(e) => {
              setLayerMenuAt(null);
              setSearchAt(e.currentTarget);
            }}
            aria-label={t('map.search')}
            data-testid="map-search-button"
          >
            <SearchIcon fontSize="small" />
          </IconButton>
        </Tooltip>
      </Paper>
      {/* 툴바 검색 (B74 · 시안 `searchMenu`) — 표시 옵션과 같은 자리 · 같은 폭의 팝오버. */}
      <Popover
        open={searchAt !== null}
        anchorEl={searchAt}
        onClose={() => {
          setSearchAt(null);
          setQuery('');
        }}
        anchorOrigin={{ vertical: 'top', horizontal: 'right' }}
        transformOrigin={{ vertical: 'top', horizontal: 'left' }}
        slotProps={{ paper: { sx: { width: SEARCH_WIDTH, ml: 1, borderRadius: 2 }, 'data-testid': 'map-search-popover' } as never }}
      >
        <Box sx={{ px: 1.5, py: 1, borderBottom: 1, borderColor: 'divider' }}>
          <InputBase
            autoFocus
            fullWidth
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={t('map.searchPlaceholder')}
            inputProps={{ 'aria-label': t('map.search') }}
            sx={{ fontSize: fs.body }}
          />
        </Box>
        <List dense disablePadding sx={{ maxHeight: 280, overflowY: 'auto' }}>
          {searchHits.map((hit) => (
            <ListItemButton key={`${hit.kind}:${hit.id}`} onClick={() => pickHit(hit)} sx={{ py: 0.5, gap: 1 }} data-testid="map-search-hit">
              <ListItemText
                primary={hit.name}
                secondary={hit.sub}
                slotProps={{ primary: { noWrap: true, fontSize: fs.body }, secondary: { noWrap: true, fontSize: fs.help } }}
              />
              <Chip variant="outlined" label={t(`map.searchKind.${hit.kind}`)} sx={{ height: 18, fontSize: fs.micro }} />
            </ListItemButton>
          ))}
          {searchHits.length === 0 && (
            <Typography variant="body2" color="text.secondary" sx={{ px: 1.5, py: 1.5 }}>
              {t('map.searchEmpty')}
            </Typography>
          )}
        </List>
      </Popover>
      <Menu anchorEl={layerMenuAt} open={layerMenuAt !== null} onClose={() => setLayerMenuAt(null)}>
        {FLEET_LAYER_KEYS.map((key) => (
          <MenuItem key={key} dense onClick={() => toggleLayer(key)}>
            <Checkbox checked={visibility[key]} sx={{ mr: 0.5, p: 0.5 }} />
            <ListItemText primary={t(`map.layer.${key}`)} />
          </MenuItem>
        ))}
        {/* 되감기 타임라인 이벤트 마커 (#119) — 맵 레이어는 아니지만 "무엇을
            표시할 것인가"라는 같은 질문이라 같은 메뉴에 산다. */}
        {onToggleEventMarks && (
          <MenuItem dense onClick={onToggleEventMarks}>
            <Checkbox checked={showEventMarks} sx={{ mr: 0.5, p: 0.5 }} />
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
