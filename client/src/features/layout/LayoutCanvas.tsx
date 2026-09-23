/**
 * OpenLayers 캔버스 — 배경(읽기 전용) 위에 솔루션 오버레이를 렌더/편집한다.
 *
 * 좌표계는 비지리 미터(투영 변환 없음), 줌 계단은 배경 타일 피라미드와 같은
 * 해상도 배열이다 — `mapProjection.ts` 참조. 편집은 OL 내장 `Draw`/`Modify`/
 * `Snap` 을 쓴다(외부 플러그인 없음 — ADR-023 결정 요인).
 *
 * 배경은 **발행된 배경 버전의 서버 타일**(ADR-028)이다. 아직 임포트되지 않은
 * 배경에서는 종전 플레이스홀더 벡터(현장 경계 + 벽 몇 개)로 폴백한다 — 임포트
 * 전에도 편집기가 열려야 하기 때문이다.
 *
 * 피처와 문서가 두 벌이라 재생성 시점이 중요하다: 존·노드·앵커·설비 피처는
 * `renderKey` 가 바뀐 렌더에서만 다시 만든다 — 드래그 직후에는 OL 이 이미
 * 피처를 고쳐놨으므로 재생성하지 않는다(진행 중 상호작용이 끊긴다). 예외가
 * **링크**다: 링크 선은 노드 위치에서 **파생**되므로 문서가 바뀔 때마다 다시
 * 그린다 — 노드를 끌면 딸린 선이 즉시 따라와야 한다.
 */
import { useCallback, useEffect, useRef, type ReactNode } from 'react';
import type { components } from '../../api/generatedFleet';
import { Box, useTheme } from '@mui/material';
import { alpha, type Theme } from '@mui/material/styles';
import OlMap from 'ol/Map';
import View from 'ol/View';
import Feature from 'ol/Feature';
import { LineString, Point, Polygon } from 'ol/geom';
import VectorLayer from 'ol/layer/Vector';
import TileLayer from 'ol/layer/Tile';
import VectorSource from 'ol/source/Vector';
import TileImage from 'ol/source/TileImage';
import TileState from 'ol/TileState';
import type ImageTile from 'ol/ImageTile';
import Draw from 'ol/interaction/Draw';
import Modify from 'ol/interaction/Modify';
import Snap from 'ol/interaction/Snap';
import OverviewMap from 'ol/control/OverviewMap';
import Overlay from 'ol/Overlay';
import { Circle as CircleStyle, Fill, Icon, RegularShape, Stroke, Style, Text } from 'ol/style';
import type { Extent } from 'ol/extent';
import 'ol/ol.css';

import { apiClient } from '../../api/client';
import {
  DEFAULT_SITE_EXTENT,
  createMapProjection,
  createMapTileGrid,
  extentCenter,
  paddedExtent,
  pyramidResolutions,
} from './mapProjection';
import type { OverlayLayerKey } from './editorTools';
import { readMinimapCollapsed, writeMinimapCollapsed } from './minimapPreference';
import type {
  OverlayDocument,
  OverlayPose,
  Vertex,
  ZoneTaxonomy,
} from './overlayTypes';
import { type EditorSelection, type SelectionKind, selectionHas } from './editorSelection';
import { portEnabled } from './overlayTypes';
import { linkDrawing } from './linkGeometry';
import { fs } from '../../theme/tokens';

export type CanvasTool =
  | 'select'
  | 'zone'
  | 'node'
  | 'link'
  | 'port'
  | 'equipment'
  | 'measure';

/**
 * 미니맵 토글 버튼의 문구 (이월 A6).
 *
 * 화살표(`«`/`»`)는 **접근성 이름이 될 수 없다** — 낭독기가 "왼쪽 이중 꺾쇠"를
 * 읽어 봐야 무엇이 접히는지 알 수 없다. 그래서 화살표는 `aria-hidden` 장식으로
 * 두고 이름은 글로 준다.
 */
/**
 * 화면 맞춤·최대 축소가 남기는 숨 쉴 여백(px). 정확히 딱 맞추면 현장
 * 외곽선이 화면(또는 가림 영역) 경계에 닿고, extent 밖으로 몇 px 삐져나오는
 * 라벨·마커 글리프가 잘린다 (#119 Master 실측). 뷰 padding 으로 들어가므로
 * 맵 크기와 무관하게 같은 여백이 남는다.
 */
const FIT_MARGIN_PX = 28;

/** 미니맵 상자 크기 — CSS 와 조망 해상도 계산이 같은 상수를 본다. */
const MINIMAP_SIZE = { width: 168, height: 126 };
const MINIMAP_INSET = 8;

const MINIMAP_TIP_LABEL = '미니맵';
const MINIMAP_COLLAPSE_LABEL = '미니맵 접기';
const MINIMAP_EXPAND_LABEL = '미니맵 펼치기';

function minimapChevron(glyph: string): HTMLElement {
  const span = document.createElement('span');
  span.textContent = glyph;
  span.setAttribute('aria-hidden', 'true');
  return span;
}

export type { EditorSelection, SelectionKind } from './editorSelection';

export type PlaceKind = 'node' | 'equipment';

/** 어느 배경 버전의 타일을 어느 깊이까지 깔지. */
export interface BackgroundTileSource {
  mapId: string;
  versionId: string;
  /** 서버가 실제로 렌더한 최심 레벨 — 그 아래는 OL 이 확대해 쓴다. */
  maxZoom: number;
}

/**
 * 로스터 상태 — 서버 `RobotStatus` **그 자체**(판정 주체는 서버).
 *
 * 손으로 다시 적어 두었더니 TASK-166 ③ 이 서버 어휘를 5→9 로 넓혔을 때 **여기만
 * 5로 남았다**. 생성 타입을 그대로 가리키면 codegen 드리프트 가드가 이 자리까지
 * 덮는다 — 계약을 미러링하지 않는다는 `fleetTypes` 의 규칙과 같은 것이다.
 */
export type RobotMarkerStatus = components['schemas']['RobotStatus'];

/**
 * 존의 실시간 점유 표시 (B11, 시안 문법). `occupied` = 실선 테두리 + 사선 채움,
 * `reserved` = 점선 테두리 + 옅은 채움. 색만으로 가르지 않는 비색상 단서가
 * 시안의 접근성 요건이다. `label` 은 라벨 옆 점유 칩(예: "재실 SIM-01").
 */
export interface ZoneOccupancy {
  kind: 'occupied' | 'reserved';
  label: string;
}

/** 설비(충전기)의 실시간 상태 — 채움(사용 중)/외곽선(가용)/점선(예약) + 오류·오프라인. */
export type EquipmentLiveState = 'inUse' | 'available' | 'reserved' | 'fault' | 'offline';

/**
 * 실시간 로봇 마커 (관제, `ui_spec` §3.2.1).
 *
 * 편집기와 관제가 **같은 캔버스**를 쓴다: 배경 타일·존·경로는 이미 여기 있고,
 * 관제가 더 필요한 것은 그 위에 얹는 로봇 레이어 하나뿐이다. 렌더러를 따로
 * 두면 같은 좌표계·타일 피라미드·미니맵을 두 번 구현하게 된다.
 */
export interface RobotMarker {
  robotId: string;
  /** 마커에 쓸 이름 — serial 이 있으면 serial, 없으면 짧은 id. */
  label: string;
  x: number;
  y: number;
  /** 라디안 — 마커 삼각형이 향하는 방향. */
  theta: number;
  /** live=실측(불투명), seed=수동 시드(반투명 — 아직 실측이 없다는 표시). */
  source: 'live' | 'seed';
  status: RobotMarkerStatus | null;
  /**
   * 현장이 이 로봇을 사용 중으로 두었는가 (ADR-068). 기본은 사용 중이다.
   *
   * `status` 와 **다른 축이다** — 작업 중에 꺼도 들고 있는 것은 계속 나르므로
   * `Working` 이면서 비가용일 수 있다. 그래서 상태색을 갈아치우지 않고 회색 +
   * 점선 테두리로 **덧씌운다**(다섯 객체와 같은 어휘).
   */
  inService?: boolean;
}

/**
 * 이 객체를 지금 쓰는가 (ADR-068) — `design` 은 오버레이가 실어 온 설계값이다.
 *
 * 편집기는 이 prop 을 넘기지 않으므로 설계값이 곧 답이다. 관제는 라이브 층을 얹은
 * **실효값**을 돌려주는 함수를 넘긴다(`effectiveEnabled`). 캔버스가 오버라이드를
 * 직접 알지 않는 이유는, 아는 순간 순수 렌더러가 한 기능의 데이터 모델에 묶이기
 * 때문이다 — 판정만 받으면 층이 갈린 채로 남는다.
 */
export type EnabledResolver = (kind: SelectionKind, id: string, design: boolean) => boolean;

/**
 * 캔버스 props.
 *
 * **놓는 쪽의 의무**: 이 컴포넌트의 루트는 `position: absolute; inset: 0` 이다.
 * 감싸는 요소에 `position: relative` 가 없으면 뷰포트를 기준으로 펼쳐져 화면
 * 전체를 덮는다(#109 에서 관제 뷰가 헤더째 가려졌다).
 */
export interface LayoutCanvasProps {
  doc: OverlayDocument;
  selection: EditorSelection | null;
  renderKey: number;
  tool: CanvasTool;
  readOnly: boolean;
  /**
   * 놓인 노드 · 설비를 드래그로 옮기지 못하게 한다(편집기 툴바 「이동 잠금」 · TASK-178 S2).
   * 새로 놓기와 영역 꼭짓점 편집은 막지 않는다 — 잠그는 것은 이동뿐이다(C 판단 D).
   */
  moveLocked?: boolean;
  visibility: Record<OverlayLayerKey, boolean>;
  extent?: Extent;
  /**
   * 발행된 배경 버전의 타일 소스 (ADR-028). 없으면 플레이스홀더 벡터로
   * 폴백한다 — 임포트 전 배경에서도 편집기는 열려야 한다.
   */
  backgroundTiles?: BackgroundTileSource;
  /** 실시간 로봇 마커 — 관제만 넘긴다(편집기는 undefined). */
  robots?: RobotMarker[];
  /** 선택된 로봇 — 마커를 강조한다. */
  selectedRobotId?: string | null;
  /**
   * 라우트 그래프 연한 톤 (B11, 관제 전용). 관제에서 노드·링크는 편집 대상이
   * 아니라 **경로의 바닥**이다 — 편집기 톤 그대로면 로봇·경로보다 크게 읽힌다.
   */
  subdued?: boolean;
  /**
   * 미니맵을 캔버스 바닥에서 띄우는 여백(px). 관제가 하단에 되감기 바를
   * 얹으므로(B11 슬라이스 2) 미니맵이 그 위로 올라앉아야 한다 — 겹침은
   * 위치로 못 풀지만(이월 A6), 상시 존재하는 바는 예외다: 자리 자체가 없다.
   */
  bottomClearance?: number;
  /**
   * 실효 「사용」 판정 (ADR-068). 없으면 설계값이 곧 답이다 — 편집기가 그 경우다.
   *
   * 꺼진 객체는 지우지 않고 **끈다**(규칙 22): 그 자리에 그대로 남고, 회색 · 점선 ·
   * 라벨 글자 셋으로 못 쓴다는 것을 말한다. 색만으로 말하지 않는 것은 규칙 19 다.
   */
  enabledOf?: EnabledResolver;
  /**
   * 꺼진 객체 라벨에 덧붙는 낱말 — 부르는 쪽이 번역해 넘긴다(캔버스는 i18n 을 쓰지
   * 않는 순수 렌더러다). 없으면 도형만으로 말한다.
   */
  offLabel?: string;
  /** 존 id → 점유 상태 (B11, 관제 전용). 없는 존은 기존 중립 표현 유지. */
  zoneStates?: Record<string, ZoneOccupancy>;
  /** 설비 id → 실시간 상태 (B11, 관제 전용). 없는 설비는 기존 표현 유지. */
  equipmentStates?: Record<string, EquipmentLiveState>;
  /**
   * 선택 로봇의 계획 경로 폴리라인(현장 m 좌표) — 점선 + 진행 방향 표식 +
   * 목적지 링으로 그린다. `null`/빈 배열 = 미표시 (선택 해제·토글 off).
   */
  routeLine?: Array<[number, number]> | null;
  /**
   * 목적지 칸의 이름 — 링은 **어디인지**를 가리키지만 **어디 이름인지**는 말하지
   * 못하고, 그 이름을 내는 표면이 관제에 달리 없다(로봇 팝업에도 없다).
   */
  routeDestLabel?: string | null;
  /** 선택 로봇의 이동 궤적 폴리라인 — 실선, 꼬리로 갈수록 페이드. */
  trailLine?: Array<[number, number]> | null;
  /** 로봇 마커 클릭. 빈 곳 클릭이면 `null`. */
  onSelectRobot?: (robotId: string | null) => void;
  /**
   * **좌표 찍기 모드** (관제 초기 위치 지정, #113 A4-b).
   *
   * 켜지면 선택·로봇 히트테스트를 건너뛰고 클릭한 현장 좌표를 그대로 넘긴다.
   * 편집기의 `place` 도구와 달리 오버레이 문서를 건드리지 않으므로 도구
   * 목록(`CanvasTool`)에 넣지 않았다 — 관제 전용 일회성 제스처다.
   */
  pickPoint?: boolean;
  onPickPoint?: (x: number, y: number) => void;
  /**
   * 클릭한 대상(빈 곳이면 null). `additive` = Ctrl · ⌘ · Shift 를 누른 클릭 — 같은 종류를 여럿
   * 고르는 제스처이고, 합칠지는 편집기가 정한다(캔버스는 하나만 안다).
   */
  onSelect?: (selection: EditorSelection | null, options: { additive: boolean }) => void;
  onDrawZone?: (polygon: Vertex[]) => void;
  onReshapeZone?: (id: string, polygon: Vertex[]) => void;
  onPlace?: (kind: PlaceKind, pose: OverlayPose) => void;
  onMove?: (kind: PlaceKind, id: string, pose: OverlayPose) => void;
  onLink?: (from: string, to: string) => void;
  /** 포트 도구로 노드를 눌렀을 때 — 그 노드 스택에 한 단을 더한다. */
  onAddPort?: (nodeId: string) => void;
  onMeasure?: (meters: number | null) => void;
  onPointerMove?: (coordinate: number[] | undefined) => void;
  onResolutionChange?: (resolution: number | undefined) => void;
  /**
   * 지도 조작 손잡이 — 툴바를 캔버스 밖에서 그리기 위한 최소 표면.
   * 지도가 재생성되면 새 손잡이로 다시 불리고, 언마운트 시 `null` 이 온다.
   */
  onViewReady?: (api: MapViewApi | null) => void;
  /**
   * 맵 위에 띄울 팝업(선택된 로봇 정보 등). 위치는 OL `Overlay` 가 잡으므로
   * 팬/줌 중에도 React 리렌더 없이 대상에 붙어 따라간다 — 5 Hz 스트림 위에서
   * 좌표를 React 상태로 끌어오면 그 자체가 부하가 된다.
   */
  popup?: ReactNode;
  /** 팝업이 붙을 현장 좌표. `null` 이면 숨긴다. */
  popupAt?: number[] | null;
}

/** 지도 조작 손잡이 (ui_spec §3.2.1 맵 툴바). */
export interface MapViewApi {
  zoomIn: () => void;
  zoomOut: () => void;
  /** 현장 전체가 담기게 되돌린다. */
  fit: () => void;
  /** 현장 좌표 한 점을 화면 가운데로(줌은 그대로) — 툴바 검색이 고른 대상으로 데려간다(B74). */
  centerOn: (x: number, y: number) => void;
}

/** 분류별 색. 시안과 같은 매핑 — 5종은 테마 토큰, 대기존만 별도 상수. */
function taxonomyColors(theme: Theme): Record<ZoneTaxonomy, string> {
  return {
    work: theme.palette.primary.main,
    route: theme.palette.secondary.main,
    restricted: theme.palette.error.main,
    charge: theme.palette.warning.main,
    wait: theme.palette.mode === 'dark' ? '#BA68C8' : '#8E24AA',
    safety: theme.palette.success.main,
  };
}

/** OL 링은 첫 점으로 닫힌다 — 문서 모델은 닫는 점을 갖지 않는다. */
function ringToPolygon(ring: number[][]): Vertex[] {
  const points = ring.map((p) => [p[0], p[1]] as Vertex);
  if (points.length > 1) {
    const [first] = points;
    const last = points[points.length - 1];
    if (first[0] === last[0] && first[1] === last[1]) points.pop();
  }
  return points;
}

const LABEL_FONT = '700 13px Pretendard, Roboto, sans-serif';
const SMALL_LABEL_FONT = '600 11px Pretendard, Roboto, sans-serif';

/** 예약(영역·설비) 색 — 시안의 warn 오렌지. 테마 warning 은 충전 영역이 이미 쓴다. */
const ZONE_RESERVED_COLOR = '#F57C00';

/**
 * 로스터 상태 → 색. 마커·경로·궤적이 같은 매핑을 써야 한 몸으로 읽힌다.
 *
 * 운영 모드는 이 축에 없다 — 맵 마커는 모드를 말하지 않는다(시안 A4: 이번 범위
 * 밖). 목록과 팝업이 그 자리를 진다.
 */
function statusColor(theme: Theme, status: RobotMarkerStatus | null): string {
  const map: Record<RobotMarkerStatus, string> = {
    Ready: theme.palette.success.main,
    Working: theme.palette.primary.main,
    Charging: theme.palette.warning.main,
    Fault: theme.palette.error.main,
    Offline: theme.palette.text.disabled,
  };
  return status ? map[status] : theme.palette.text.disabled;
}

/**
 * 45° 사선 채움 패턴 (존 점유, 시안 문법). 색만으로 점유를 가르지 않는 비색상
 * 단서다. `CanvasPattern` 은 색 문자열당 1회 만들어 캐시한다 — 스타일 함수는
 * 프레임마다 불린다.
 */
const hatchCache = new Map<string, CanvasPattern>();
function hatchFill(color: string): CanvasPattern | string {
  const cached = hatchCache.get(color);
  if (cached) return cached;
  const tile = document.createElement('canvas');
  tile.width = 9;
  tile.height = 9;
  const ctx = tile.getContext('2d');
  if (!ctx) return color;
  ctx.strokeStyle = color;
  ctx.lineWidth = 4;
  for (const offset of [-9, 0, 9]) {
    ctx.beginPath();
    ctx.moveTo(offset - 4.5, 13.5);
    ctx.lineTo(offset + 13.5, -4.5);
    ctx.stroke();
  }
  const pattern = ctx.createPattern(tile, 'repeat');
  if (!pattern) return color;
  hatchCache.set(color, pattern);
  return pattern;
}

/** 점 라벨 — 마커 아래에 붙는다. */
/**
 * 꺼진 객체의 도형 어휘 (ADR-068 · 시안 회신 B) — **회색 + 점선 + 라벨 글자**.
 *
 * 편집기 설계값 꺼짐과 관제 임시 꺼짐이 **같은 도형**인 이유: 현장에서 읽어야 하는
 * 것은 「지금 이 링크를 쓰는가」이고, 같은 뜻에 두 도형을 두면 둘 다 못 읽힌다.
 * 임시임은 **자리가 말한다** — 팝업의 「설계값으로 되돌리기」, 「지금 꺼진 것」 목록의
 * 누가 · 언제.
 *
 * 실시간 상태색과 겹칠 걱정이 없는 이유: 꺼진 객체는 실시간 상태를 가질 수 없다.
 * 규칙이 빠진 영역은 점유될 수 없고, 포트가 빠진 설비는 사용 중일 수 없다. 그래서
 * 꺼짐이 실시간 갈래보다 **앞선다**.
 */
const OFF_DASH = [5, 4];

/** 꺼진 객체의 라벨 — 이름 뒤에 낱말을 붙인다(색만으로 말하지 않기, 규칙 19). */
function offText(name: string | undefined, offLabel: string | undefined): string | undefined {
  if (!offLabel) return name;
  return name ? `${name} (${offLabel})` : `(${offLabel})`;
}

function pointLabel(text: string | undefined, color: string, offsetY = 16): Text | undefined {
  return text
    ? new Text({ text, font: SMALL_LABEL_FONT, fill: new Fill({ color }), offsetY })
    : undefined;
}

/**
 * 로봇 마커 = 상태색 원판 + 헤딩 화살촉 (시안 `AppShell.dc.html` `navArrow` 원문).
 *
 * SVG `Icon` 인 이유: `RegularShape` 로는 오목 다각형을 못 만든다. 캔버스가 아니라
 * data URI 인 이유: OL `IconImage` 캐시가 `src` 문자열로 키를 잡아서, 캔버스를
 * 넘기면 로봇마다 프레임마다 이미지가 새로 생긴다. width/height 를 명시하는
 * 이유: 고유 크기가 없으면 브라우저가 300×150 으로 래스터화한다.
 */
const ROBOT_ARROW_PATH =
  'M12 3.4 19.6 20.6a.6.6 0 0 1-.83.75L12 17.9l-6.77 3.45a.6.6 0 0 1-.83-.75z';
const ROBOT_ARROW_INTRINSIC = 48;
const ROBOT_ARROW_SRC = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(
  `<svg xmlns="http://www.w3.org/2000/svg" width="${ROBOT_ARROW_INTRINSIC}" height="${ROBOT_ARROW_INTRINSIC}" ` +
    `viewBox="0 0 24 24"><path d="${ROBOT_ARROW_PATH}" fill="#fff"/></svg>`,
)}`;

/**
 * 원판 아이콘 — 상태색 채움 + 흰 테두리 + 그림자, 선택 시 바깥 후광 링.
 * 그림자·링은 `CircleStyle` 로 못 그려(CSS box-shadow 문법) SVG 로 그린다.
 * 격자는 44 로 고정하고 반지름만 바꾼다 — 배율이 하나여야 앵커가 안 어긋난다.
 */
const ROBOT_DISC_GRID = 44;
const discSrcCache = new Map<string, string>();
function robotDiscSrc(
  fill: string,
  edge: string,
  ring: string | null,
  radius: number,
  /** 꺼진 로봇의 점선 테두리 (ADR-068) — 색 말고도 가르는 단서(규칙 19). */
  dashed = false,
): string {
  const key = `${fill}|${edge}|${ring ?? ''}|${radius}|${dashed ? 'd' : ''}`;
  const cached = discSrcCache.get(key);
  if (cached) return cached;
  const c = ROBOT_DISC_GRID / 2;
  const halo = ring
    ? `<circle cx="${c}" cy="${c}" r="${radius + 2.5}" fill="none" stroke="${ring}" stroke-width="3"/>`
    : '';
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" width="${ROBOT_DISC_GRID * 2}" height="${ROBOT_DISC_GRID * 2}" ` +
    `viewBox="0 0 ${ROBOT_DISC_GRID} ${ROBOT_DISC_GRID}">` +
    `<defs><filter id="d" x="-50%" y="-50%" width="200%" height="200%">` +
    `<feDropShadow dx="0" dy="1" stdDeviation="2" flood-color="#000" flood-opacity="0.28"/>` +
    `</filter></defs>${halo}` +
    `<circle cx="${c}" cy="${c}" r="${radius}" fill="${fill}" stroke="${edge}" stroke-width="2"` +
    `${dashed ? ' stroke-dasharray="3 2.5"' : ''} filter="url(#d)"/>` +
    `</svg>`;
  const src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
  discSrcCache.set(key, src);
  return src;
}

export default function LayoutCanvas({
  doc,
  selection,
  renderKey,
  tool,
  readOnly,
  moveLocked = false,
  visibility,
  extent = DEFAULT_SITE_EXTENT,
  backgroundTiles,
  robots,
  selectedRobotId = null,
  subdued = false,
  bottomClearance = 0,
  enabledOf,
  offLabel,
  zoneStates,
  equipmentStates,
  routeLine = null,
  routeDestLabel = null,
  trailLine = null,
  onSelectRobot,
  pickPoint = false,
  onPickPoint,
  onSelect,
  onDrawZone,
  onReshapeZone,
  onPlace,
  onMove,
  onLink,
  onAddPort,
  onMeasure,
  onPointerMove,
  onResolutionChange,
  onViewReady,
  popup,
  popupAt,
}: LayoutCanvasProps) {
  const theme = useTheme();
  const containerRef = useRef<HTMLDivElement | null>(null);
  const mapRef = useRef<OlMap | null>(null);
  // 레이어 순서 = 배열 순서: 배경 → 존 → 링크 → 노드 → 앵커 → 설비 → 로봇 → 핸들 → 측정.
  const sourcesRef = useRef<{
    background: VectorSource;
    zones: VectorSource;
    links: VectorSource;
    nodes: VectorSource;
    ports: VectorSource;
    equipments: VectorSource;
    robots: VectorSource;
    route: VectorSource;
    handles: VectorSource;
    measure: VectorSource;
  } | null>(null);
  const layersRef = useRef<Record<OverlayLayerKey, VectorLayer<VectorSource>> | null>(null);
  const tileLayerRef = useRef<TileLayer<TileImage> | null>(null);
  const placeholderLayerRef = useRef<VectorLayer<VectorSource> | null>(null);
  const robotLayerRef = useRef<VectorLayer<VectorSource> | null>(null);
  const handlesLayerRef = useRef<VectorLayer<VectorSource> | null>(null);
  const overviewTileLayerRef = useRef<TileLayer<TileImage> | null>(null);
  const popupRef = useRef<HTMLDivElement | null>(null);
  const popupOverlayRef = useRef<Overlay | null>(null);
  // 로봇 마커는 5 Hz 로 갱신된다 — 매 틱 clear/add 하면 OL 이 피처를 통째로
  // 다시 만든다. id 로 붙잡아 두고 좌표만 옮긴다.
  const robotFeaturesRef = useRef<Map<string, Feature>>(new Map());
  // 캐시가 어느 소스에 딸린 것인지 — 지도가 재생성되면 소스가 바뀐다.
  const robotSourceRef = useRef<VectorSource | null>(null);
  // 존 점유·설비 상태도 5 Hz 다 — 스타일 함수가 ref 로 읽고, 바뀌면 다시
  // 칠하라고만 알린다(로봇 마커와 같은 이유).
  const zoneStatesRef = useRef<Record<string, ZoneOccupancy> | undefined>(zoneStates);
  const enabledOfRef = useRef<EnabledResolver | undefined>(enabledOf);
  const equipmentStatesRef = useRef<Record<string, EquipmentLiveState> | undefined>(
    equipmentStates,
  );

  // 링크 도구의 진행 상태(시작 노드). React 상태가 아니라 ref 다 — 렌더에
  // 영향을 주는 건 노드 스타일뿐이라, 바뀔 때 노드 레이어만 다시 칠하게 한다.
  const pendingLinkRef = useRef<string | null>(null);
  const setPendingLink = useCallback((id: string | null) => {
    if (pendingLinkRef.current === id) return;
    pendingLinkRef.current = id;
    layersRef.current?.nodes.changed();
  }, []);

  // 지도는 마운트당 1회 만들고, 이후 변화는 ref 를 통해 읽는다. 렌더 중 ref
  // 쓰기는 concurrent 렌더에서 찢어지므로 대입은 전부 커밋 후 effect 에서 한다.
  const docRef = useRef(doc);
  const selectedRef = useRef(selection);
  const toolRef = useRef(tool);
  const pickPointRef = useRef(pickPoint);
  const handlersRef = useRef({ onSelect, onSelectRobot, onPickPoint, onDrawZone, onReshapeZone, onPlace, onMove, onLink, onAddPort, onMeasure, onPointerMove, onResolutionChange, onViewReady });
  useEffect(() => {
    docRef.current = doc;
    selectedRef.current = selection;
    toolRef.current = tool;
    pickPointRef.current = pickPoint;
    handlersRef.current = {
      onSelect,
      onSelectRobot,
      onPickPoint,
      onDrawZone,
      onReshapeZone,
      onPlace,
      onMove,
      onLink,
      onAddPort,
      onMeasure,
      onPointerMove,
      onResolutionChange,
      onViewReady,
    };
  }, [
    doc,
    selection,
    tool,
    pickPoint,

    onSelect,
    onSelectRobot,
    onPickPoint,
    onDrawZone,
    onReshapeZone,
    onPlace,
    onMove,
    onLink,
    onAddPort,
    onMeasure,
    onPointerMove,
    onResolutionChange,
    onViewReady,
  ]);

  useEffect(() => {
    const container = containerRef.current;
    if (!container) return undefined;

    const projection = createMapProjection(extent);
    const sources = {
      background: new VectorSource(),
      zones: new VectorSource(),
      links: new VectorSource(),
      nodes: new VectorSource(),
      ports: new VectorSource(),
      equipments: new VectorSource(),
      robots: new VectorSource(),
      route: new VectorSource(),
      handles: new VectorSource(),
      measure: new VectorSource(),
    };
    sourcesRef.current = sources;

    const overlayLayers: Record<OverlayLayerKey, VectorLayer<VectorSource>> = {
      zones: new VectorLayer({ source: sources.zones }),
      links: new VectorLayer({ source: sources.links }),
      nodes: new VectorLayer({ source: sources.nodes }),
      ports: new VectorLayer({ source: sources.ports }),
      equipments: new VectorLayer({ source: sources.equipments }),
    };
    layersRef.current = overlayLayers;

    const resolutions = pyramidResolutions(extent);
    // 해상도 계단·타일 그리드는 **진짜 현장 범위**에 붙어 있어야 배경과 어긋나지
    // 않는다. 여백은 뷰 제약에만 준다.
    const viewExtent = paddedExtent(extent);
    // 배경 타일은 항상 최하단에 둔다. 소스는 발행된 버전이 있을 때만 채운다.
    const tileLayer = new TileLayer<TileImage>({ className: 'probe-background-tiles' });
    tileLayerRef.current = tileLayer;
    const overviewTileLayer = new TileLayer<TileImage>();
    overviewTileLayerRef.current = overviewTileLayer;
    const placeholderLayer = new VectorLayer({ source: sources.background });
    placeholderLayerRef.current = placeholderLayer;
    // 로봇은 오버레이 위, 편집 핸들 아래 — 편집 중 핸들을 가리지 않는다.
    const robotLayer = new VectorLayer({ source: sources.robots });
    robotLayerRef.current = robotLayer;
    // 계획 경로·궤적 (B11) — 설비 위, 로봇 아래: 경로는 마커의 배경 문맥이다.
    const routeLayer = new VectorLayer({ source: sources.route });

    // 미니맵 (ui_spec §4.1) — 좌하단, 뷰포트 사각형 드래그로 이동.
    //
    // 접기/펼치기 토글을 둔다 (이월 A6): 좌하단 고정이라 원점 부근의 로봇·팝업과
    // 겹치는데, 겹침을 위치로 피하려 하면 어느 자리로 옮겨도 다른 대상과 겹친다.
    // 지도 도구의 표준 관용구대로 **사용자가 치울 수 있게** 하고 그 선택을
    // 기억한다.
    // 미니맵은 항상 현장 전체를 본다. OL 기본은 조망 뷰를 본 지도 줌의 약 2.6배로
    // 계속 다시 맞춰(`validateExtent_`/`resetExtent_`) 확대할수록 같이 확대된다.
    // 사설 메서드를 덮는 대신 허용 해상도를 값 하나로 제약해 고정한다.
    const minimapFitResolution = Math.max(
      (viewExtent[2] - viewExtent[0]) / (MINIMAP_SIZE.width - MINIMAP_INSET * 2),
      (viewExtent[3] - viewExtent[1]) / (MINIMAP_SIZE.height - MINIMAP_INSET * 2),
    );
    const minimap = new OverviewMap({
      collapsed: readMinimapCollapsed(),
      collapsible: true,
      // 화살표는 장식이다 — 버튼의 접근성 이름은 아래에서 `aria-label` 로 준다.
      label: minimapChevron('»'),
      collapseLabel: minimapChevron('«'),
      tipLabel: MINIMAP_TIP_LABEL,
      // 미니맵도 배경을 깔아야 "현장의 어디를 보고 있는지"가 읽힌다 —
      // 존만 있으면 도면이 없는 현장에서는 빈 흰 상자가 된다.
      layers: [
        overviewTileLayer,
        new VectorLayer({ source: sources.background }),
        new VectorLayer({ source: sources.zones }),
      ],
      view: new View({
        projection,
        resolutions: [minimapFitResolution],
        extent: viewExtent,
        showFullExtent: true,
      }),
    });

    const handlesLayer = new VectorLayer({ source: sources.handles });
    handlesLayerRef.current = handlesLayer;
    const map = new OlMap({
      target: container,
      controls: [minimap],
      layers: [
        tileLayer,
        placeholderLayer,
        overlayLayers.zones,
        overlayLayers.links,
        overlayLayers.nodes,
        overlayLayers.ports,
        overlayLayers.equipments,
        routeLayer,
        robotLayer,
        handlesLayer,
        new VectorLayer({ source: sources.measure }),
      ],
      view: new View({
        projection,
        extent: viewExtent,
        // `extent` 만 주면 OL 은 **뷰포트가 항상 현장으로 꽉 차야 한다**고 보고
        // 해상도 상한을 짧은 변에 맞춰 잘라 버린다(10×6 m 현장에서 상한이
        // 6/높이가 됐다). 그러면 긴 변의 양 끝은 어떤 줌에서도 볼 수 없고,
        // 원점에 선 로봇이 영영 화면 밖에 남는다. 전체 조망을 허용한다.
        showFullExtent: true,
        // extent 제약을 **중심에만** 건다 (#119). 기본 제약의 최대 축소는
        // "extent 가 뷰포트에 정확히 참"인데 그 계산이 padding(아래 참조)을
        // 모른다 — fit 이 무엇을 설정하든 그 클램프가 덮어써서, 하단
        // 오버레이(되감기 바)가 덮는 88px 뒤까지 '화면'으로 치고 현장 남쪽을
        // 바 밑에 깔았다. 중심만 묶으면 해상도는 fit(계단 선택)이 정한다.
        constrainOnlyCenter: true,
        // 가림·여백의 중심 보정 — setCenter/제약이 좌표를 **가려지지 않은
        // 영역의 가운데**에 세운다.
        padding: [
          FIT_MARGIN_PX,
          FIT_MARGIN_PX,
          FIT_MARGIN_PX + bottomClearance,
          FIT_MARGIN_PX,
        ],
        resolutions,
        center: extentCenter(extent),
        zoom: 2,
      }),
    });
    mapRef.current = map;

    // E2E 전용 훅(vite dev 에서만 존재, 프로덕션 빌드에는 없다) — 브라우저
    // 테스트가 월드→화면 변환과 오버레이 기하를 읽을 길이 없으면 "읽기 전용에서
    // 캔버스 Modify 가 붙지 않는다"를 검증할 수 없다(#105 이월).
    if (import.meta.env.DEV) {
      (window as unknown as { __probeLayoutTest?: unknown }).__probeLayoutTest = {
        map,
        zones: sources.zones,
        // B11 — 관제 E2E 가 캔버스에 실제로 얹힌 경로/로봇 피처를 셀 수 있게.
        route: sources.route,
        robots: sources.robots,
      };
    }

    // 미니맵 토글의 지속 + 접근성. OL 은 접힘 상태를 **이벤트로 알리지 않으므로**
    // (`handleToggle_` 은 사설 필드만 뒤집는다) 버튼 클릭을 직접 듣는다. OL 자신의
    // 클릭 리스너는 생성자에서 먼저 등록됐고 같은 대상·같은 단계라 우리 것보다
    // 앞서 돈다 — 여기 도달했을 때 `getCollapsed()` 는 이미 새 상태다.
    // 버튼은 컨트롤 요소의 **직계 자식**이다(OverviewMap 생성자). `control.element`
    // 는 OL 타입에서 protected 라 DOM 으로 찾는다.
    const minimapButton = container.querySelector<HTMLButtonElement>(
      '.ol-overviewmap > button',
    );
    const syncMinimapButton = () => {
      if (!minimapButton) return;
      const collapsed = minimap.getCollapsed();
      minimapButton.setAttribute('aria-expanded', String(!collapsed));
      minimapButton.setAttribute(
        'aria-label',
        collapsed ? MINIMAP_EXPAND_LABEL : MINIMAP_COLLAPSE_LABEL,
      );
    };
    const onMinimapToggle = () => {
      writeMinimapCollapsed(minimap.getCollapsed());
      syncMinimapButton();
    };
    minimapButton?.addEventListener('click', onMinimapToggle);
    syncMinimapButton();

    // 빈 곳 클릭 → 그 지점으로 이동. OL 기본은 뷰포트 상자 드래그뿐이다.
    const minimapCanvasArea = container.querySelector<HTMLElement>(
      '.ol-overviewmap .ol-overviewmap-map',
    );
    const onMinimapJump = (event: PointerEvent) => {
      // 상자 위 클릭은 OL 드래그 경로에 맡긴다 — 가로채면 드래그가 점프가 된다.
      if (!(event.target instanceof Element) || event.target.closest('.ol-overviewmap-box')) {
        return;
      }
      const ovmap = minimap.getOverviewMap();
      const rect = ovmap.getTargetElement()?.getBoundingClientRect();
      if (!rect) return;
      const coordinate = ovmap.getCoordinateFromPixel([
        event.clientX - rect.left,
        event.clientY - rect.top,
      ]);
      if (coordinate) map.getView().animate({ center: coordinate, duration: 250 });
    };
    minimapCanvasArea?.addEventListener('pointerdown', onMinimapJump);

    // 팝업은 OL Overlay 가 위치를 잡는다 — 팬/줌/로봇 이동에 React 를 끌어들이지
    // 않고 대상에 붙어 있다. `stopEvent` 로 팝업 안 클릭이 지도 클릭(=선택 해제)
    // 으로 새지 않게 한다.
    if (popupRef.current) {
      const overlay = new Overlay({
        element: popupRef.current,
        positioning: 'bottom-left',
        offset: [14, -14],
        stopEvent: true,
      });
      popupOverlayRef.current = overlay;
      map.addOverlay(overlay);
    }

    map.on('pointermove', (event) => handlersRef.current.onPointerMove?.(event.coordinate));
    const leave = () => handlersRef.current.onPointerMove?.(undefined);
    container.addEventListener('mouseleave', leave);

    // `click` 이 아니라 `singleclick` 이다: 그리기를 끝내는 더블클릭도 뒤에
    // click 을 하나 남기는데, 그 시점엔 새 피처가 아직 없어 "빈 곳 클릭"으로
    // 읽히고 방금 선택한 것을 도로 해제해 버린다. `singleclick` 은 더블클릭이
    // 뒤따르면 발화하지 않으므로 타이머 없이 이 경합이 사라진다.
    map.on('singleclick', (event) => {
      // 좌표 찍기가 켜져 있으면 그것이 최우선이다 (#113 A4-b). 아래의 로봇
      // 히트테스트보다 먼저 가로채야 한다 — 초기 위치를 찍으려는 지점에
      // 마침 (0,0) 에 몰려 있는 로봇이 겹쳐 있으면, 위치를 찍는 대신 그
      // 로봇이 선택되어 제스처가 조용히 취소된다.
      if (pickPointRef.current) {
        const [x, y] = event.coordinate;
        handlersRef.current.onPickPoint?.(x, y);
        return;
      }
      const activeTool = toolRef.current;
      if (activeTool === 'port') {
        // 포트는 좌표가 아니라 **접점 노드**에 붙는다 — 노드를 눌러 그 스택에
        // 한 단을 더한다. 빈 곳 클릭은 아무 일도 하지 않는다(좌표만 있는 포트를
        // 만들면 라우터가 닿을 수 없는 자리가 생긴다).
        const hit = map.forEachFeatureAtPixel(
          event.pixel,
          (feature) =>
            feature.get('featureKind') === 'node' ? (feature.get('featureId') as string) : undefined,
          { hitTolerance: 6 },
        );
        if (hit) handlersRef.current.onAddPort?.(hit);
        return;
      }
      if (activeTool === 'link') {
        // 노드 → 노드 클릭으로 연결. 노드 밖 클릭은 진행 상태 취소.
        const hit = map.forEachFeatureAtPixel(
          event.pixel,
          (feature) => (feature.get('featureKind') === 'node' ? (feature.get('featureId') as string) : undefined),
          { hitTolerance: 6 },
        );
        const from = pendingLinkRef.current;
        if (!hit) setPendingLink(null);
        else if (!from) setPendingLink(hit);
        else if (from !== hit) {
          handlersRef.current.onLink?.(from, hit);
          setPendingLink(null);
        }
        return;
      }
      if (activeTool !== 'select') return;
      // 로봇을 먼저 본다 — 존 위에 서 있는 로봇을 클릭하면 존이 아니라 로봇이
      // 잡혀야 한다(관제에서 클릭 대상은 거의 항상 로봇이다).
      const robotHit = map.forEachFeatureAtPixel(
        event.pixel,
        (feature) =>
          feature.get('featureKind') === 'robot'
            ? (feature.get('featureId') as string)
            : undefined,
        { hitTolerance: 6 },
      );
      if (robotHit) {
        handlersRef.current.onSelectRobot?.(robotHit);
        return;
      }
      const hit = map.forEachFeatureAtPixel(
        event.pixel,
        (feature) => {
          const kind = feature.get('featureKind') as SelectionKind | undefined;
          const id = feature.get('featureId') as string | undefined;
          return kind && id ? { kind, id } : undefined;
        },
        { hitTolerance: 5 },
      );
      const pointer = event.originalEvent as MouseEvent | PointerEvent;
      const additive = !!(pointer.ctrlKey || pointer.metaKey || pointer.shiftKey);
      handlersRef.current.onSelect?.(hit ?? null, { additive });
      if (!hit) handlersRef.current.onSelectRobot?.(null);
    });

    // 컨테이너 크기가 바뀌면 OL 에 알려야 한다. 안 알리면 캔버스가 옛 크기를
    // 유지한 채 늘어나고, **화면 좌표와 현장 좌표의 대응이 어긋난다** — 보이는
    // 자리를 클릭해도 다른 곳이 잡힌다(관제에서 접이식 패널을 펼치면 맵 높이가
    // 바뀌는데, 그 뒤로 로봇 클릭이 먹지 않았다).
    //
    // 첫 크기를 아는 순간 현장 전체가 담기게 맞춘다. 초기 줌을 상수로 두면
    // 현장 규모와 창 크기에 따라 아무 데나 걸리고, 실제로 10 m 현장이 7.4 m 만
    // 보여 원점의 로봇이 화면 밖이었다(#110).
    let fitted = false;
    const fitToExtent = () => {
      const size = map.getSize();
      if (!size || size[0] === 0 || size[1] === 0) return false;
      const view = map.getView();
      // 가림(되감기 바)·여백을 뺀 영역에 **정확히** 맞춘다. 계단(fitResolution)
      // 을 쓰지 않는 이유: 피라미드는 반씩 건너뛰어서, 다음 계단이 걸리면 현장이
      // 화면의 절반만 쓴다 — 종전에도 표시 해상도는 extent 클램프가 정한 임의
      // 값이었으므로 타일 선명도 손실은 새로 생기는 것이 아니다. 중심 보정은
      // padding 이 한다(setCenter 는 가려지지 않은 영역의 가운데에 세운다).
      const usable: [number, number] = [
        Math.max(1, size[0] - FIT_MARGIN_PX * 2),
        Math.max(1, size[1] - bottomClearance - FIT_MARGIN_PX * 2),
      ];
      const fitExact = Math.max(
        (viewExtent[2] - viewExtent[0]) / usable[0],
        (viewExtent[3] - viewExtent[1]) / usable[1],
      );
      view.setResolution(fitExact);
      view.setCenter(extentCenter(extent));
      return true;
    };
    const resizeObserver = new ResizeObserver(() => {
      map.updateSize();
      if (!fitted) fitted = fitToExtent();
    });
    resizeObserver.observe(container);
    fitted = fitToExtent();

    // 줌 단계는 피라미드 계단이라 배율이 아니라 **레벨**로 움직인다. 현재 줌이
    // 계단 사이(제약으로 끼인 값)일 수 있어 반올림 후 한 칸 옮긴다.
    const stepZoom = (delta: number) => {
      const view = map.getView();
      const zoom = view.getZoom();
      if (zoom === undefined) return;
      view.setZoom(Math.round(zoom) + delta);
    };
    handlersRef.current.onViewReady?.({
      zoomIn: () => stepZoom(1),
      zoomOut: () => stepZoom(-1),
      fit: () => {
        fitToExtent();
      },
      centerOn: (x, y) => {
        map.getView().animate({ center: [x, y], duration: 250 });
      },
    });

    const view = map.getView();
    const emitResolution = () => handlersRef.current.onResolutionChange?.(view.getResolution());
    view.on('change:resolution', emitResolution);
    emitResolution();

    return () => {
      handlersRef.current.onViewReady?.(null);
      // Overlay 를 떼어 두지 않으면 map.dispose() 가 팝업 DOM 을 들고 가고,
      // React 가 나중에 같은 노드를 언마운트하려다 터진다.
      if (popupOverlayRef.current) {
        map.removeOverlay(popupOverlayRef.current);
        popupOverlayRef.current = null;
      }
      resizeObserver.disconnect();
      minimapButton?.removeEventListener('click', onMinimapToggle);
      minimapCanvasArea?.removeEventListener('pointerdown', onMinimapJump);
      container.removeEventListener('mouseleave', leave);
      map.setTarget(undefined);
      map.dispose();
      mapRef.current = null;
      sourcesRef.current = null;
      layersRef.current = null;
      if (import.meta.env.DEV) {
        delete (window as unknown as { __probeLayoutTest?: unknown }).__probeLayoutTest;
      }
    };
    // bottomClearance 는 뷰별 상수(관제 88, 편집기 0)라 변경으로 지도를
    // 재생성할 일이 없다 — 의존성에 넣으면 값 하나에 지도가 통째로 리셋된다.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [extent, setPendingLink]);

  // 발행된 배경 버전의 타일 (ADR-028).
  useEffect(() => {
    const layer = tileLayerRef.current;
    const overview = overviewTileLayerRef.current;
    if (!layer) return undefined;
    if (!backgroundTiles) {
      layer.setSource(null);
      overview?.setSource(null);
      return undefined;
    }

    const { mapId, versionId, maxZoom } = backgroundTiles;
    // 그리드 깊이는 **서버가 실제로 렌더한 레벨**까지다 — 그보다 깊은 줌에서는
    // OL 이 마지막 레벨을 확대해 쓰고, 존재하지 않는 레벨을 요청하지 않는다
    // (서버는 그런 요청에도 투명 타일을 주지만 왕복이 낭비다).
    const source = new TileImage({
      projection: createMapProjection(extent),
      tileGrid: createMapTileGrid(extent, maxZoom),
      tileUrlFunction: ([z, x, y]) =>
        `/maps/${mapId}/versions/${versionId}/tiles/${z}/${x}/${y}`,
      // 타일은 인증 뒤에 있다 — `<img src>` 로는 Bearer 를 못 싣는다. 직접
      // fetch 해서 objectURL 로 넘기고, 로드가 끝나면 즉시 회수한다.
      tileLoadFunction: (tile, src) => {
        const image = (tile as ImageTile).getImage() as HTMLImageElement;
        void apiClient
          .getBlob(src)
          .then((blob) => {
            const objectUrl = URL.createObjectURL(blob);
            image.onload = () => URL.revokeObjectURL(objectUrl);
            image.onerror = () => URL.revokeObjectURL(objectUrl);
            image.src = objectUrl;
          })
          .catch(() => tile.setState(TileState.ERROR));
      },
    });
    layer.setSource(source);
    // 같은 소스를 공유한다 — 타일 캐시와 요청이 한 벌로 유지된다.
    overview?.setSource(source);
    return () => {
      layer.setSource(null);
      overview?.setSource(null);
      source.dispose();
    };
  }, [backgroundTiles, extent]);

  // 배경 플레이스홀더 — 아직 임포트되지 않은 배경에서만 보인다.
  useEffect(() => {
    const map = mapRef.current;
    const source = sourcesRef.current?.background;
    const layer = placeholderLayerRef.current;
    if (!map || !source || !layer) return;
    layer.setVisible(!backgroundTiles);
    if (backgroundTiles) {
      source.clear();
      return;
    }

    const [minX, minY, maxX, maxY] = extent;
    const inset = 40;
    const midX = (minX + maxX) / 2;
    const midY = (minY + maxY) / 2;
    source.clear();
    source.addFeatures([
      new Feature(
        new Polygon([
          [
            [minX + inset, minY + inset],
            [maxX - inset, minY + inset],
            [maxX - inset, maxY - inset],
            [minX + inset, maxY - inset],
            [minX + inset, minY + inset],
          ],
        ]),
      ),
      new Feature(
        new LineString([
          [midX, maxY - inset],
          [midX, midY],
        ]),
      ),
      new Feature(
        new LineString([
          [minX + inset * 3, midY],
          [maxX - inset, midY],
        ]),
      ),
    ]);
    layer.setStyle(
      new Style({
        stroke: new Stroke({
          color: theme.palette.mode === 'dark' ? '#555' : '#9aa5af',
          width: 2,
        }),
      }),
    );
  }, [backgroundTiles, extent, theme.palette.mode]);

  // 실시간 로봇 마커 — 5 Hz 갱신이라 피처를 재사용하고 좌표만 옮긴다.
  useEffect(() => {
    const source = sourcesRef.current?.robots;
    const layer = robotLayerRef.current;
    if (!source || !layer) return;
    const features = robotFeaturesRef.current;

    // 배경이 도착하면 extent 가 바뀌고 지도가 통째로 재생성된다 — 그때 소스도
    // 새 것이 된다. 캐시를 그대로 두면 재사용 분기가 **옛 소스에 딸린 피처**를
    // 고쳐 새 지도에는 아무것도 추가되지 않는다(마커가 전부 사라진다).
    if (robotSourceRef.current !== source) {
      robotSourceRef.current = source;
      features.clear();
    }

    if (!robots) {
      source.clear();
      features.clear();
      layer.setVisible(false);
      return;
    }
    layer.setVisible(true);

    const seen = new Set<string>();
    for (const robot of robots) {
      seen.add(robot.robotId);
      const existing = features.get(robot.robotId);
      if (existing) {
        (existing.getGeometry() as Point).setCoordinates([robot.x, robot.y]);
        existing.set('marker', robot, /* silent */ true);
        existing.changed();
        continue;
      }
      const feature = new Feature(new Point([robot.x, robot.y]));
      feature.set('featureKind', 'robot');
      feature.set('featureId', robot.robotId);
      feature.set('marker', robot);
      features.set(robot.robotId, feature);
      source.addFeature(feature);
    }
    // 사라진 로봇은 걷어낸다 — 남겨두면 마지막 위치에 유령이 선다.
    for (const [robotId, feature] of features) {
      if (seen.has(robotId)) continue;
      source.removeFeature(feature);
      features.delete(robotId);
    }
  // extent 는 지도 재생성 트리거다 — WS 프레임이 없어도(시드만 있는 로봇) 재생성
  // 직후 한 번은 다시 얹어야 한다.
  }, [robots, extent]);

  // 로봇 마커 스타일 — 상태별 색 + 방향 삼각형. 선택은 링으로 표시한다.
  //
  // `extent` 가 deps 에 있는 이유: 배경이 도착해 extent 가 바뀌면 지도가 통째로
  // 재생성되고 **레이어도 새 객체가 된다**. 스타일은 옛 레이어에 붙어 있으므로
  // 다시 걸어 주지 않으면 새 레이어는 스타일이 없는 채로 남고, OL 기본 스타일
  // (파란 점)이 대신 그려진다 — 상태색·방향·라벨·선택 링이 전부 사라진다.
  // 아래 가시성/오버레이 스타일 효과도 같은 이유로 extent 를 문다.
  useEffect(() => {
    const layer = robotLayerRef.current;
    if (!layer) return;
    layer.setStyle((feature) => {
      const marker = feature.get('marker') as RobotMarker | undefined;
      if (!marker) return undefined;
      // 꺼 둔 로봇은 회색으로 덮는다 (ADR-068) — 상태를 **지우지 않고**(로스터는
      // 여전히 Working 이라고 말한다) 맵에서만 「지금 새 작업을 받지 않는다」를
      // 앞세운다. 그 판단은 맵에서 해야 하는 판단이기 때문이다.
      const offDuty = marker.inService === false;
      const base = offDuty ? theme.palette.text.disabled : statusColor(theme, marker.status);
      // 시드 pose 는 "아직 실측이 없다"는 뜻이라 반투명으로 낮춰 그린다.
      const color = marker.source === 'seed' ? alpha(base, 0.45) : base;
      const selected = selectedRobotId === marker.robotId;
      const dark = theme.palette.mode === 'dark';
      // 치수·색 전부 시안 원문.
      const discSize = selected ? 26 : 21;
      const arrowSize = selected ? 15 : 12;
      const discSrc = robotDiscSrc(
        color,
        dark ? 'rgba(255,255,255,.92)' : '#fff',
        selected ? alpha(theme.palette.primary.main, dark ? 0.35 : 0.22) : null,
        discSize / 2,
        offDuty,
      );
      return [
        new Style({
          // 격자를 2배로 래스터화했으므로 1 격자단위 = 1 CSS px.
          image: new Icon({ src: discSrc, scale: 0.5, declutterMode: 'obstacle' }),
          text: pointLabel(
            offDuty ? offText(marker.label, offLabel) : marker.label,
            color,
            selected ? 20 : 18,
          ),
        }),
        new Style({
          image: new Icon({
            src: ROBOT_ARROW_SRC,
            scale: arrowSize / ROBOT_ARROW_INTRINSIC,
            // theta 는 수학 CCW, Icon rotation 은 시계방향 + 도형이 북향.
            rotation: Math.PI / 2 - marker.theta,
            rotateWithView: true,
            declutterMode: 'none',
          }),
        }),
      ];
    });
    layer.changed();
    // offLabel — 로케일이 바뀌면 꺼진 로봇의 라벨 글자를 다시 그려야 한다.
  }, [selectedRobotId, theme, extent, offLabel]);

  // 관제는 점 라벨(노드 · 설비 · 로봇)끼리 겹치면 비켜 그린다 — 기호는 늘 그리고 라벨만 빠진다. 로봇 원판은
  // 장애물이라 그 위에 다른 라벨이 앉지 않는다. 영역 이름은 늘 선다. 편집기는 전부 보여야 하므로 끈다.
  useEffect(() => {
    const layers = layersRef.current;
    const robotLayer = robotLayerRef.current;
    if (!layers || !robotLayer) return;
    const group = subdued ? 'fleet-labels' : false;
    for (const layer of [layers.nodes, layers.equipments, robotLayer]) layer.setDeclutter(group);
  }, [subdued, extent]);

  // 계획 경로(점선 + 방향 표식 + 목적지 링) · 이동 궤적(실선, 꼬리 페이드) —
  // 선택 로봇에만 (B11). 색은 마커와 같은 상태색 — 한 몸으로 읽혀야 한다.
  useEffect(() => {
    const source = sourcesRef.current?.route;
    if (!source) return;
    source.clear();
    const marker = robots?.find((r) => r.robotId === selectedRobotId);
    const color = statusColor(theme, marker?.status ?? null);

    if (trailLine && trailLine.length > 1) {
      // OL 스트로크는 그라데이션이 없다 — 세그먼트별 투명도로 페이드를 근사한다.
      // 배열은 과거→현재 순서라 뒤로 갈수록 진해진다.
      const feature = new Feature(new LineString(trailLine));
      const segments = trailLine.length - 1;
      feature.setStyle(
        trailLine.slice(0, -1).map(
          (p, i) =>
            new Style({
              geometry: new LineString([p, trailLine[i + 1]]),
              stroke: new Stroke({
                color: alpha(color, 0.08 + 0.82 * ((i + 1) / segments)),
                width: 4,
                lineCap: 'round',
              }),
            }),
        ),
      );
      source.addFeature(feature);
    }

    if (routeLine && routeLine.length > 1) {
      const feature = new Feature(new LineString(routeLine));
      const styles: Style[] = [
        new Style({
          stroke: new Stroke({
            color,
            width: 2.5,
            lineDash: [6, 5],
            lineCap: 'round',
            lineJoin: 'round',
          }),
        }),
      ];
      // 진행 방향 표식 — 각 구간 55% 지점, 밝은 원판 위 화살촉(시안 문법).
      routeLine.slice(0, -1).forEach((p, i) => {
        const q = routeLine[i + 1];
        const at: [number, number] = [p[0] + (q[0] - p[0]) * 0.55, p[1] + (q[1] - p[1]) * 0.55];
        const angle = Math.atan2(q[1] - p[1], q[0] - p[0]);
        styles.push(
          new Style({
            geometry: new Point(at),
            image: new CircleStyle({
              radius: 7,
              fill: new Fill({ color: alpha(theme.palette.background.paper, 0.9) }),
            }),
          }),
          new Style({
            geometry: new Point(at),
            image: new RegularShape({
              points: 3,
              radius: 4.5,
              rotation: Math.PI / 2 - angle,
              fill: new Fill({ color }),
            }),
          }),
        );
      });
      // 목적지 링 — 점선 원. 경로의 끝이 어디인지가 이 레이어의 결론이다.
      styles.push(
        new Style({
          geometry: new Point(routeLine[routeLine.length - 1]),
          image: new CircleStyle({
            radius: 11,
            stroke: new Stroke({ color, width: 2, lineDash: [4, 3] }),
          }),
        }),
      );
      // 그 링의 이름표(시안 `destChip`). 도면 위라 글씨만 두면 안 읽혀 배경을 깐다 —
      // 경로와 같은 색이라 어느 경로의 끝인지가 색으로도 이어진다.
      if (routeDestLabel) {
        styles.push(
          new Style({
            geometry: new Point(routeLine[routeLine.length - 1]),
            text: new Text({
              text: routeDestLabel,
              font: SMALL_LABEL_FONT,
              offsetY: 24,
              fill: new Fill({ color: theme.palette.common.white }),
              backgroundFill: new Fill({ color }),
              padding: [2, 5, 2, 5],
            }),
          }),
        );
      }
      feature.setStyle(styles);
      source.addFeature(feature);
    }
  }, [routeLine, routeDestLabel, trailLine, robots, selectedRobotId, theme, extent]);

  // 존 점유·설비 상태는 5 Hz — ref 에 담고 다시 칠하라고만 알린다.
  useEffect(() => {
    zoneStatesRef.current = zoneStates;
    equipmentStatesRef.current = equipmentStates;
    layersRef.current?.zones.changed();
    layersRef.current?.equipments.changed();
  }, [zoneStates, equipmentStates, extent]);

  // 실효 「사용」 판정도 ref 로 든다 (ADR-068). 부르는 쪽이 렌더마다 새 클로저를
  // 넘기므로 스타일 효과의 의존 배열에 그대로 넣으면 5 Hz 프레임마다 다섯 레이어를
  // 다시 칠한다. 대신 **판정이 바뀌었을 때만** 다시 칠하라고 알린다.
  useEffect(() => {
    enabledOfRef.current = enabledOf;
    if (!layersRef.current) return;
    (Object.values(layersRef.current) as VectorLayer<VectorSource>[]).forEach((l) => l.changed());
  }, [enabledOf]);

  // 팝업 위치 — 좌표가 없으면 Overlay 자체가 숨는다(내용은 그대로 둔다).
  //
  // 붙는 방향은 대상이 화면 어디에 있느냐로 뒤집는다(시안 `popupLeft/popupTop`).
  // 한 방향으로 고정하면 가장자리의 대상에서 팝업이 캔버스 밖으로 잘려 나가고,
  // 하필 가장자리(원점·벽면 도킹)가 자주 들여다보는 자리다.
  useEffect(() => {
    const overlay = popupOverlayRef.current;
    const map = mapRef.current;
    if (!overlay) return;
    if (!popupAt) {
      overlay.setPosition(undefined);
      return;
    }
    const pixel = map?.getPixelFromCoordinate(popupAt);
    const size = map?.getSize();
    if (pixel && size) {
      const right = pixel[0] > size[0] * 0.6;
      const bottom = pixel[1] > size[1] * 0.5;
      overlay.setPositioning(
        bottom
          ? right
            ? 'bottom-right'
            : 'bottom-left'
          : right
            ? 'top-right'
            : 'top-left',
      );
      overlay.setOffset([right ? -14 : 14, bottom ? -14 : 14]);
    }
    overlay.setPosition(popupAt);
  }, [popupAt, extent]);

  // 레이어 가시성 — 패널 토글을 그대로 반영한다.
  useEffect(() => {
    const layers = layersRef.current;
    if (!layers) return;
    (Object.keys(layers) as OverlayLayerKey[]).forEach((key) =>
      layers[key].setVisible(visibility[key]),
    );
  }, [visibility, extent]);

  // 스타일 — 문서/선택을 ref 로 읽으므로 바뀌면 다시 칠하라고만 알린다.
  useEffect(() => {
    const layers = layersRef.current;
    if (!layers) return;
    const colors = taxonomyColors(theme);
    const selectedColor = theme.palette.primary.main;
    const isSelected = (kind: SelectionKind, id: string) => selectionHas(selectedRef.current, kind, id);

    /** 이 객체를 지금 쓰는가 — 판정이 없으면 설계값 그대로. */
    const inUse = (kind: SelectionKind, id: string, design: boolean | undefined) => {
      const designed = design ?? true;
      return enabledOfRef.current?.(kind, id, designed) ?? designed;
    };
    const offColor = theme.palette.text.disabled;

    layers.zones.setStyle((feature) => {
      const zone = docRef.current.zones.find((z) => z.id === feature.get('featureId'));
      if (!zone) return undefined;
      const color = colors[zone.taxonomy];
      const selected = isSelected('zone', zone.id);

      // 꺼진 영역은 **영역은 남고 규칙만 빠진다**(ADR-068 결정 4) — 그래서 지우지
      // 않고 회색 점선으로 남긴다. 점유·예약보다 앞서는 이유는 규칙이 빠진 영역이
      // 점유될 수 없기 때문이다.
      if (!inUse('zone', zone.id, zone.enabled)) {
        return new Style({
          fill: new Fill({ color: alpha(offColor, 0.08) }),
          stroke: new Stroke({
            color: selected ? selectedColor : offColor,
            width: selected ? 3.5 : 2,
            lineDash: OFF_DASH,
          }),
          text: (() => {
            const label = offText(zone.name, offLabel);
            return label
              ? new Text({
                  text: label,
                  font: LABEL_FONT,
                  fill: new Fill({ color: offColor }),
                  overflow: true,
                })
              : undefined;
          })(),
        });
      }

      // 실시간 점유 (B11, 관제) — 색 + 비색상 단서(사선 / 점선 테두리 / 칩).
      const live = zoneStatesRef.current?.[zone.id];
      if (live && !selected) {
        const occupied = live.kind === 'occupied';
        const liveColor = occupied ? theme.palette.primary.main : ZONE_RESERVED_COLOR;
        const styles = [
          new Style({
            fill: new Fill({
              color: occupied
                ? hatchFill(alpha(liveColor, theme.palette.mode === 'dark' ? 0.26 : 0.16))
                : alpha(liveColor, 0.07),
            }),
            stroke: new Stroke({
              color: liveColor,
              width: 2.5,
              ...(occupied ? {} : { lineDash: [6, 4] }),
            }),
            text: zone.name
              ? new Text({
                  text: zone.name,
                  font: LABEL_FONT,
                  fill: new Fill({ color: liveColor }),
                  overflow: true,
                  offsetY: -9,
                })
              : undefined,
          }),
        ];
        if (live.label) {
          styles.push(
            new Style({
              text: new Text({
                text: live.label,
                font: SMALL_LABEL_FONT,
                fill: new Fill({ color: theme.palette.common.white }),
                backgroundFill: new Fill({ color: liveColor }),
                padding: [2, 5, 1, 5],
                offsetY: 10,
                overflow: true,
              }),
            }),
          );
        }
        return styles;
      }

      return new Style({
        fill: new Fill({ color: alpha(color, theme.palette.mode === 'dark' ? 0.16 : 0.12) }),
        stroke: new Stroke({ color: selected ? selectedColor : color, width: selected ? 3.5 : 2.5 }),
        text: zone.name
          ? new Text({ text: zone.name, font: LABEL_FONT, fill: new Fill({ color }), overflow: true })
          : undefined,
      });
    });

    // 링크 — 선 + 방향 화살촉(도착 끝 가까이). 링크 하나 = 방향 하나(ADR-072) — 반대 방향 짝이
    // 있으면 두 선이 진행 방향 오른쪽으로 비켜 선다(디자인 4차 질문 B · `linkDrawing`). 비킨 선이
    // 곧 고르는 선이다 — OL 의 hit 검사는 스타일 기하를 그대로 쓰므로 짝의 둘이 따로 골라진다.
    layers.links.setStyle((feature, resolution) => {
      const link = docRef.current.links.find((l) => l.id === feature.get('featureId'));
      if (!link) return undefined;
      const selected = isSelected('link', link.id);
      const geometry = feature.getGeometry() as LineString;
      const paired = docRef.current.links.some((l) => l.from === link.to && l.to === link.from);
      const drawing = linkDrawing(
        geometry.getFirstCoordinate() as [number, number],
        geometry.getLastCoordinate() as [number, number],
        paired,
        resolution,
      );
      const line = new LineString(drawing.line);

      // 꺼진 링크는 통행만 막고 양 끝 노드는 남는다(ADR-068 결정 4). **화살표를
      // 그리지 않는다** — 지나갈 수 없는 길에 진행 방향은 뜻이 없고, 그리면 갈 수
      // 있다고 읽힌다.
      if (!inUse('link', link.id, link.enabled)) {
        return new Style({
          geometry: line,
          stroke: new Stroke({
            color: selected ? selectedColor : offColor,
            width: selected ? 4 : 2.5,
            lineDash: OFF_DASH,
          }),
        });
      }

      // 관제(subdued)에서 그래프는 경로의 바닥 — 로봇·경로보다 옅어야 한다.
      const base = subdued ? alpha(theme.palette.info.main, 0.3) : theme.palette.info.main;
      const color = selected ? selectedColor : base;
      return [
        new Style({ geometry: line, stroke: new Stroke({ color, width: selected ? 4 : 2.5 }) }),
        new Style({
          geometry: new Point(drawing.arrow),
          image: new RegularShape({
            points: 3,
            radius: 7,
            // RegularShape 의 rotation 은 시계방향, 좌표 각도는 반시계 —
            // 삼각형 꼭짓점이 위(+90°)를 보므로 둘을 함께 보정한다.
            rotation: Math.PI / 2 - drawing.angle,
            fill: new Fill({ color }),
          }),
        }),
      ];
    });

    layers.nodes.setStyle((feature) => {
      const node = docRef.current.nodes.find((n) => n.id === feature.get('featureId'));
      if (!node) return undefined;
      const selected = isSelected('node', node.id);
      const pending = pendingLinkRef.current === node.id;

      // 꺼진 노드는 아무도 설 수 없는 자리다 — 제 링크와 제 포트를 함께 데려간다
      // (ADR-068 결정 4). 맵에서는 그 노드만 회색 점선으로 서고, 링크·포트는 저마다
      // 같은 판정을 받는다.
      if (!inUse('node', node.id, node.enabled)) {
        const color = selected || pending ? selectedColor : offColor;
        return new Style({
          image: new CircleStyle({
            declutterMode: 'none',
            radius: selected || pending ? 8 : subdued ? 5 : 6,
            fill: new Fill({ color: theme.palette.background.paper }),
            stroke: new Stroke({ color, width: 2, lineDash: [2, 2] }),
          }),
          text: pointLabel(offText(node.label, offLabel), offColor),
        });
      }

      const base = subdued ? alpha(theme.palette.info.main, 0.5) : theme.palette.info.main;
      const color = selected || pending ? selectedColor : base;
      return new Style({
        image: new CircleStyle({
          declutterMode: 'none',
          radius: selected || pending ? 8 : subdued ? 5 : 6,
          // 관제 톤: 캔버스색 채움 + 옅은 테두리(시안 문법 — 링 위의 작은 원).
          fill: new Fill({
            color: subdued ? theme.palette.background.paper : alpha(color, 0.25),
          }),
          stroke: new Stroke({ color, width: pending ? 3 : 2 }),
        }),
        text: pointLabel(node.label, color),
      });
    });

    // 포트는 **자기 좌표로 그리지 않는다.** 다단 적재 랙의 1층·2층은 x·y 가 같아
    // 따로 찍으면 겹치고, 흩어 놓으면 있지도 않은 자리에 그리게 된다. 그래서
    // 지도는 접점 노드에 **개수 배지**만 얹고, 어느 단인지는 속성 패널이 말한다
    // (Master #132).
    layers.ports.setStyle((feature) => {
      const count = feature.get('portCount') as number | undefined;
      if (!count) return undefined;
      const nodeId = feature.get('featureId') as string;
      const selected = docRef.current.ports.some(
        (p) => p.node_id === nodeId && isSelected('port', p.id),
      );

      // 배지 하나가 이 노드의 포트 여럿을 센다. **하나라도 쓸 수 있으면 배지는
      // 살아 있다** — 전부 꺼졌을 때만 배지가 꺼진다. 어느 단이 꺼졌는지는 팝업과
      // 속성 패널이 말한다(맵은 단을 구분해 그리지 않는다 — 아래 주석).
      const stack = docRef.current.ports.filter((p) => p.node_id === nodeId);
      // 접점 노드가 꺼지면 그 위의 포트는 전부 못 쓴다 — 설 자리가 없다.
      const contact = docRef.current.nodes.find((n) => n.id === nodeId);
      const anyUsable =
        inUse('node', nodeId, contact?.enabled) &&
        stack.some((p) => inUse('port', p.id, portEnabled(p)));
      if (stack.length > 0 && !anyUsable) {
        return new Style({
          image: new CircleStyle({
            declutterMode: 'none',
            radius: 7,
            fill: new Fill({ color: alpha(offColor, 0.75) }),
            stroke: new Stroke({ color: theme.palette.background.paper, width: 1.5, lineDash: [2, 2] }),
            displacement: [10, 10],
          }),
          text: new Text({
            text: String(count),
            offsetX: 10,
            offsetY: -10,
            font: '600 10px sans-serif',
            fill: new Fill({ color: theme.palette.getContrastText(offColor) }),
          }),
        });
      }

      // 개수 배지는 알람이 아니다 — 편집기는 primary, 관제는 회색으로 가라앉힌다.
      const color = selected ? selectedColor : subdued ? theme.palette.grey[500] : theme.palette.primary.main;
      // 소유 설비 없는 포트가 하나라도 있으면 배지에 붉은 링 — 그 포트는 작업양식이
      // 가리킬 수 없다(시안 #179 §2, ADR-060 Slice 2). 편집기에서만 — 관제에서 고칠 일이 아니다.
      const unowned = subdued ? 0 : (feature.get('unownedPorts') as number | undefined);
      return new Style({
        image: new CircleStyle({
          declutterMode: 'none',
          radius: 7,
          fill: new Fill({ color: alpha(color, 0.85) }),
          stroke: new Stroke({
            color: unowned ? theme.palette.error.main : theme.palette.background.paper,
            width: unowned ? 2.5 : 1.5,
          }),
          displacement: [10, 10],
        }),
        text: new Text({
          text: String(count),
          offsetX: 10,
          offsetY: -10,
          font: '600 10px sans-serif',
          fill: new Fill({ color: theme.palette.getContrastText(color) }),
        }),
      });
    });

    layers.equipments.setStyle((feature) => {
      const equipment = docRef.current.equipments.find((e) => e.id === feature.get('featureId'));
      if (!equipment) return undefined;
      const selected = isSelected('equipment', equipment.id);

      // 꺼진 설비는 **제 포트를 전부 데려간다**(ADR-068 결정 4). 실시간 상태보다
      // 앞서는 이유는 포트가 빠진 설비가 「사용 중」일 수 없기 때문이다.
      if (!inUse('equipment', equipment.id, equipment.enabled)) {
        return new Style({
          image: new RegularShape({
            declutterMode: 'none',
            points: 4,
            radius: selected ? 10 : 8,
            angle: Math.PI / 4,
            rotation: -equipment.pose.theta,
            fill: new Fill({ color: alpha(offColor, 0.14) }),
            stroke: new Stroke({
              color: selected ? selectedColor : offColor,
              width: 2,
              lineDash: OFF_DASH,
            }),
          }),
          text: pointLabel(
            offText(equipment.label ?? equipment.equipment_type, offLabel),
            offColor,
          ),
        });
      }

      // 실시간 설비 상태 (B11, 관제): 채움(사용 중) / 외곽선(가용) / 점선(예약).
      const live = equipmentStatesRef.current?.[equipment.id];
      if (live && !selected) {
        const liveColor = {
          inUse: theme.palette.secondary.main,
          available: theme.palette.success.main,
          reserved: ZONE_RESERVED_COLOR,
          fault: theme.palette.error.main,
          offline: theme.palette.text.disabled,
        }[live];
        const filled = live === 'inUse';
        return new Style({
          image: new RegularShape({
            declutterMode: 'none',
            points: 4,
            radius: 9,
            angle: Math.PI / 4,
            rotation: -equipment.pose.theta,
            fill: new Fill({
              color: filled ? liveColor : alpha(theme.palette.background.paper, 0.94),
            }),
            stroke: new Stroke({
              color: liveColor,
              width: 2,
              ...(live === 'reserved' ? { lineDash: [3, 3] } : {}),
            }),
          }),
          text: pointLabel(equipment.label ?? equipment.equipment_type, liveColor),
        });
      }

      const color = selected ? selectedColor : theme.palette.secondary.main;
      return new Style({
        image: new RegularShape({
          declutterMode: 'none',
          points: 4,
          radius: selected ? 10 : 8,
          angle: Math.PI / 4,
          rotation: -equipment.pose.theta,
          fill: new Fill({ color: alpha(color, 0.3) }),
          stroke: new Stroke({ color, width: 2 }),
        }),
        text: pointLabel(equipment.label ?? equipment.equipment_type, color),
      });
    });

    (Object.values(layers) as VectorLayer<VectorSource>[]).forEach((layer) => layer.changed());
    // extent — 위 로봇 스타일 효과와 같은 이유(지도 재생성 = 새 레이어).
  }, [theme, doc, selection, extent, subdued, offLabel]);

  // 존·노드·앵커·설비 피처 재생성 — renderKey 가 바뀐 렌더에서만.
  useEffect(() => {
    const sources = sourcesRef.current;
    if (!sources) return;
    const current = docRef.current;

    const tag = (feature: Feature, kind: SelectionKind, id: string) => {
      feature.setId(id);
      feature.set('featureKind', kind);
      feature.set('featureId', id);
      return feature;
    };

    sources.zones.clear();
    sources.zones.addFeatures(
      current.zones.map((zone) =>
        tag(new Feature(new Polygon([[...zone.polygon, zone.polygon[0]]])), 'zone', zone.id),
      ),
    );
    sources.nodes.clear();
    sources.nodes.addFeatures(
      current.nodes.map((node) =>
        tag(new Feature(new Point([node.position.x, node.position.y])), 'node', node.id),
      ),
    );
    // 포트 배지 — 포트 하나당 하나가 아니라 **포트를 가진 노드 하나당 하나**다.
    sources.ports.clear();
    sources.ports.addFeatures(
      current.nodes.flatMap((node) => {
        const onNode = current.ports.filter((p) => p.node_id === node.id);
        if (onNode.length === 0) return [];
        const feature = tag(
          new Feature(new Point([node.position.x, node.position.y])),
          'port',
          node.id,
        );
        feature.set('portCount', onNode.length);
        feature.set('unownedPorts', onNode.filter((p) => !p.equip_id).length);
        return [feature];
      }),
    );
    sources.equipments.clear();
    sources.equipments.addFeatures(
      current.equipments.map((equipment) =>
        tag(new Feature(new Point([equipment.pose.x, equipment.pose.y])), 'equipment', equipment.id),
      ),
    );
  // extent — 지도 재생성 시 소스가 새 것이 되므로 피처를 다시 얹어야 한다.
  }, [renderKey, extent]);

  // 링크 선은 노드 위치의 **파생물** — 문서가 바뀔 때마다 다시 긋는다. 노드를
  // 끌었을 때(renderKey 미변) 딸린 선이 따라오는 것이 이 effect 다.
  useEffect(() => {
    const sources = sourcesRef.current;
    if (!sources) return;
    const nodeAt = new Map(doc.nodes.map((n) => [n.id, n.position]));
    sources.links.clear();
    sources.links.addFeatures(
      doc.links.flatMap((link) => {
        const from = nodeAt.get(link.from);
        const to = nodeAt.get(link.to);
        if (!from || !to) return [];
        const feature = new Feature(new LineString([[from.x, from.y], [to.x, to.y]]));
        feature.setId(link.id);
        feature.set('featureKind', 'link');
        feature.set('featureId', link.id);
        return [feature];
      }),
    );
  }, [doc.nodes, doc.links, extent]);

  // 선택된 존의 정점 핸들 (시안 문법 — Modify 의 hover 핸들과 별개로 상시 표시).
  useEffect(() => {
    const sources = sourcesRef.current;
    const map = mapRef.current;
    if (!sources || !map) return;
    const zone =
      selection?.kind === 'zone' ? doc.zones.find((z) => z.id === selection.id) : undefined;
    sources.handles.clear();
    if (!zone) return;
    sources.handles.addFeatures(zone.polygon.map((v) => new Feature(new Point(v))));
    // ref 로 잡는다 — 이전의 위치 인덱스(`getLayers().item(n)`)는 레이어를
    // 하나 끼워 넣는 순간 **엉뚱한 레이어를 스타일**한다(실제로 설비 레이어를
    // 가리키고 있었다 — B11 경로 레이어 삽입 시 실사로 드러난 잠복 결함).
    const layer = handlesLayerRef.current;
    if (!layer) return;
    layer.setStyle(
      new Style({
        image: new RegularShape({
          points: 4,
          radius: 5,
          angle: Math.PI / 4,
          fill: new Fill({ color: theme.palette.background.paper }),
          stroke: new Stroke({ color: theme.palette.primary.main, width: 1.5 }),
        }),
      }),
    );
  }, [doc.zones, selection, renderKey, extent, theme.palette.background.paper, theme.palette.primary.main]);

  // 도구를 떠나면 링크 진행 상태·측정 결과를 정리한다.
  useEffect(() => {
    if (tool !== 'link') setPendingLink(null);
    if (tool !== 'measure') {
      sourcesRef.current?.measure.clear();
      handlersRef.current.onMeasure?.(null);
    }
  }, [tool, setPendingLink]);

  // 편집 상호작용 — 도구/권한에 따라 붙였다 뗀다. Snap 은 항상 마지막에.
  useEffect(() => {
    const map = mapRef.current;
    const sources = sourcesRef.current;
    if (!map || !sources) return undefined;

    const interactions: (Draw | Modify | Snap)[] = [];
    const measureStyle = new Style({
      stroke: new Stroke({ color: theme.palette.text.secondary, width: 2, lineDash: [6, 6] }),
      text: new Text({
        font: SMALL_LABEL_FONT,
        fill: new Fill({ color: theme.palette.text.primary }),
        backgroundFill: new Fill({ color: alpha(theme.palette.background.paper, 0.85) }),
        padding: [2, 4, 2, 4],
        placement: 'line',
      }),
    });

    // 측정은 읽기 전용에서도 허용한다 — 문서를 바꾸지 않는 조회 도구다.
    if (tool === 'measure') {
      const draw = new Draw({ type: 'LineString', maxPoints: 2 });
      draw.on('drawend', (event) => {
        const geometry = event.feature.getGeometry() as LineString;
        const meters = geometry.getLength();
        sources.measure.clear();
        const feature = new Feature(geometry);
        const style = measureStyle.clone();
        style.getText()?.setText(`${meters.toFixed(2)} m`);
        feature.setStyle(style);
        sources.measure.addFeature(feature);
        handlersRef.current.onMeasure?.(meters);
      });
      interactions.push(draw);
    } else if (!readOnly) {
      if (tool === 'zone') {
        // source 를 주지 않는다 — 완성된 피처는 문서를 거쳐 다시 그려진다.
        const draw = new Draw({ type: 'Polygon' });
        draw.on('drawend', (event) => {
          const geometry = event.feature.getGeometry() as Polygon;
          const polygon = ringToPolygon(geometry.getCoordinates()[0]);
          if (polygon.length >= 3) handlersRef.current.onDrawZone?.(polygon);
        });
        interactions.push(draw);
      } else if (tool === 'node' || tool === 'equipment') {
        const kind = tool;
        const draw = new Draw({ type: 'Point' });
        draw.on('drawend', (event) => {
          const [x, y] = (event.feature.getGeometry() as Point).getCoordinates();
          handlersRef.current.onPlace?.(kind, { x, y, theta: 0 });
        });
        interactions.push(draw);
      } else if (tool === 'select') {
        const modifyZones = new Modify({ source: sources.zones });
        modifyZones.on('modifyend', (event) => {
          event.features.forEach((feature) => {
            const id = feature.get('featureId') as string | undefined;
            const geometry = feature.getGeometry();
            if (!id || !(geometry instanceof Polygon)) return;
            handlersRef.current.onReshapeZone?.(id, ringToPolygon(geometry.getCoordinates()[0]));
          });
        });
        interactions.push(modifyZones);

        // 점 이동 — 노드·설비. theta 는 유지한 채 위치만 바꾼다. (포트는 접점
        // 노드가 자리를 정하므로 여기 없다.) 이동 잠금이면 아예 붙이지 않는다.
        for (const kind of moveLocked ? [] : (['node', 'equipment'] as const)) {
          const source = sources[`${kind}s`];
          const modify = new Modify({ source });
          modify.on('modifyend', (event) => {
            event.features.forEach((feature) => {
              const id = feature.get('featureId') as string | undefined;
              const geometry = feature.getGeometry();
              if (!id || !(geometry instanceof Point)) return;
              const [x, y] = geometry.getCoordinates();
              const current = docRef.current;
              const theta =
                kind === 'node'
                  ? current.nodes.find((n) => n.id === id)?.position.theta
                  : current.equipments.find((e) => e.id === id)?.pose.theta;
              handlersRef.current.onMove?.(kind, id, { x, y, theta: theta ?? 0 });
            });
          });
          interactions.push(modify);
        }
      }
      // 'link' 와 'port' 는 Draw/Modify 없이 singleclick 만 쓴다.

      // 정점·모서리 스냅 — 배경 벽·기존 오버레이 양쪽에 붙어야 도면에 맞춰
      // 그릴 수 있다. **스냅은 그리는 도구의 짝이다** — Draw/Modify 없이 홀로
      // 붙이면 클릭을 먹어 `singleclick` 이 아예 발화하지 않는다(#132 실측:
      // 포트 도구가 노드를 눌러도 조용했다). 기존 것을 지목하기만 하는 도구
      // (링크·포트)는 스냅할 기하가 없으므로 빼는 것이 맞다.
      if (tool !== 'link' && tool !== 'port') {
        interactions.push(new Snap({ source: sources.zones }));
        interactions.push(new Snap({ source: sources.nodes }));
        interactions.push(new Snap({ source: sources.background }));
      }
    }

    interactions.forEach((interaction) => map.addInteraction(interaction));

    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return;
      const draw = interactions.find((i): i is Draw => i instanceof Draw);
      draw?.abortDrawing();
      setPendingLink(null);
    };
    window.addEventListener('keydown', onKeyDown);

    return () => {
      window.removeEventListener('keydown', onKeyDown);
      interactions.forEach((interaction) => map.removeInteraction(interaction));
    };
  }, [tool, readOnly, moveLocked, theme, setPendingLink]);

  const crosshair =
    tool === 'measure' || (!readOnly && tool !== 'select');

  return (
    <Box
      ref={containerRef}
      data-testid="layout-canvas"
      sx={{
        position: 'absolute',
        inset: 0,
        cursor: crosshair ? 'crosshair' : 'default',
        bgcolor: theme.palette.mode === 'dark' ? '#181c1f' : '#eef1f4',
        // 미니맵(OverviewMap) — 좌하단 고정, 시안 문법. 경계는 라운드+그림자만.
        '& .ol-overviewmap': {
          left: 12,
          bottom: `${12 + bottomClearance}px`,
          borderRadius: 1.5,
          overflow: 'hidden',
          bgcolor: 'background.paper',
          boxShadow: 3,
        },
        '& .ol-overviewmap .ol-overviewmap-map': {
          width: MINIMAP_SIZE.width,
          height: MINIMAP_SIZE.height,
          // ol.css 가 여기에 1px 테두리를 준다 — 지우지 않으면 라운드 컨테이너
          // 안에서 모서리만 잘린 사각 테두리가 남는다.
          border: 0,
          cursor: 'pointer',
        },
        // 접기 토글 (이월 A6) — 펼침일 때는 미니맵 좌하단 모서리에 겹쳐 앉고
        // (ol.css 가 `position: absolute` 를 준다), 접히면 이 버튼만 남는다.
        // 모서리에 붙이면 둥근 모서리를 잘라먹어 프레임이 끊겨 보인다 — 안쪽으로
        // 물리고 자기 그림자를 준다.
        '& .ol-overviewmap button': {
          display: 'block',
          width: 22,
          height: 22,
          m: '6px',
          p: 0,
          border: 0,
          borderRadius: 1,
          cursor: 'pointer',
          font: 'inherit',
          fontSize: fs.body,
          lineHeight: '22px',
          color: 'text.secondary',
          bgcolor: alpha(theme.palette.background.paper, 0.92),
          boxShadow: 1,
          '&:hover': { bgcolor: 'action.hover', color: 'text.primary' },
          '&:focus-visible': {
            outline: `2px solid ${theme.palette.primary.main}`,
            outlineOffset: 1,
          },
        },
        // 접히면 미니맵 상자는 사라지고 버튼만 남는다 — 테두리·그림자는 남은
        // 쪽이 진다. 상자 장식을 그대로 두면 22 px 버튼 둘레에 빈 액자가 뜬다.
        '& .ol-overviewmap.ol-collapsed': {
          border: 0,
          boxShadow: 'none',
          bgcolor: 'transparent',
        },
        '& .ol-overviewmap.ol-collapsed button': {
          m: 0,
          bgcolor: 'background.paper',
          boxShadow: 2,
        },
        // 팝업은 미니맵·툴바 위다 — 좌하단 대상(원점의 로봇)을 고르면 팝업 아래
        // 절반이 미니맵에 덮여 "연결" 행이 사라졌다.
        '& .ol-overlay-container': { zIndex: 3 },
        // 뷰포트 상자 — 바깥 흰 링이 있어야 어두운 도면선 위에서 경계가 산다.
        '& .ol-overviewmap-box': {
          borderRadius: '4px',
          border: `1px solid ${alpha(theme.palette.primary.main, 0.9)}`,
          backgroundColor: alpha(theme.palette.primary.main, 0.12),
          boxShadow: `0 0 0 1px ${alpha(theme.palette.background.paper, 0.75)}, 0 2px 6px ${alpha('#000', 0.3)}`,
          cursor: 'move',
          // 깊게 확대하면 몇 px 로 줄어 사라진다 (min-* 가 OL 인라인 크기를 이긴다)
          minWidth: 14,
          minHeight: 14,
        },
        // 배경 타일은 한 벌만 렌더된다(콘텐츠 해시가 테마별로 갈리면 안 된다).
        // 어두운 테마에서는 그 한 벌을 반전해 어두운 바닥 위에서도 읽히게 한다.
        ...(theme.palette.mode === 'dark' && {
          '& .probe-background-tiles': { filter: 'invert(1) hue-rotate(180deg)' },
        }),
      }}
    >
      {/* OL Overlay 가 위치를 잡는 팝업 컨테이너. 내용은 React 가 채운다. */}
      {/* 위치는 OL 이 감싸는 컨테이너에 준다 — 여기서 position 을 잡으면 그
          컨테이너 기준으로 다시 떠서 `positioning` 이 통째로 무시된다. */}
      <Box ref={popupRef}>
        {popup}
      </Box>
    </Box>
  );
}
