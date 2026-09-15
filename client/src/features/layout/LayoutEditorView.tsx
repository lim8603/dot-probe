/**
 * 레이아웃 편집기 (TASK-059A/B, `ui_spec` §4 / ADR-020 / ADR-023).
 *
 * **레이아웃 = 애그리거트가 아니라 합성**이다 — 이 화면은 빈 캔버스가 아니라
 * 솔루션이 핀한 배경(전역 마스터, 불변) 위에 솔루션 소유 오버레이를 편집한다.
 * 배경 자체는 여기서 절대 수정되지 않는다(임포트는 기준정보 > 배경 소관).
 *
 * 059B 스트림 A 에서 오버레이가 5종(존·노드·링크·앵커·설비)으로 늘었다.
 * 좌표계(`C`)만 잠겨 있다 — CRS 는 배경 파이프라인(스트림 B) 소관.
 */
import { type ReactNode, useCallback, useEffect, useMemo, useState } from 'react';
import { Link as RouterLink, useParams } from 'react-router-dom';
import {
  Alert,
  Autocomplete,
  Box,
  Button,
  Chip,
  CircularProgress,
  Divider,
  IconButton,
  MenuItem,
  Stack,
  Switch,
  TextField,
  ToggleButton,
  ToggleButtonGroup,
  Tooltip,
  Typography,
} from '@mui/material';
import { DeleteOutline as DeleteOutlineIcon, Info as InfoIcon, Layers as LayersIcon, Lock as LockIcon, LockOpen as LockOpenIcon, PushPin as PushPinIcon, Redo as RedoIcon, Undo as UndoIcon, Visibility as VisibilityIcon, VisibilityOff as VisibilityOffIcon } from '../../components/icons';
import { useTranslation } from 'react-i18next';

import { usePermission } from '../auth/usePermission';
import { useAppDispatch } from '../../app/hooks';
import { apiClient } from '../../api/client';
import { type components } from '../../api/types';
import { notificationEnqueued } from '../ui/uiSlice';
import LayoutCanvas, {
  type CanvasTool,
  type EditorSelection,
  type PlaceKind,
} from './LayoutCanvas';
import {
  deleteEquipmentCommand,
  deleteNodeCommand,
  nextPortLevel,
  portsOnNode,
} from './editorCommands';
import { EDITOR_TOOLS, OVERLAY_LAYER_KEYS, type OverlayLayerKey } from './editorTools';
import { formatCoordinate, formatScale } from './mapProjection';
import {
  ZONE_TAXONOMY,
  type OverlayPort,
  type OverlayEquipment,
  type OverlayLink,
  type OverlayNode,
  type OverlayPose,
  type OverlayZone,
  type Vertex,
  type ZoneTaxonomy,
} from './overlayTypes';
import { isUnitPort, portEnabled } from './overlayTypes';
import { directionOf, portsOf, stageTimeouts } from '../../components/master/equipmentPortList';
import { PortOffsetField } from '../../components/master/portFields';
import { applyUnitPortChanges, type UnitPortChange, unitPortChanges } from './unitPortWrites';
import { type CellArray, listGeometryOf, parseCellArray } from '../../components/master/cellArray';
import PortLayout from '../../components/master/PortLayout';
import { PortDirectionField } from '../../components/master/portFields';
import { useEditorHistory } from './useEditorHistory';
import { useEquipmentTypeNames } from './useEquipmentTypes';
import { useProtocolCatalog } from '../master/useProtocols';
import { useOverlayDocument } from './useOverlayDocument';
import { useSolutionPin } from './useSolutionPin';
import { useMapBackground } from './useMapBackground';

/** probe-world `node_constraint` 의 well-known 값 — freeSolo 라 목록 밖도 허용. */
const NODE_CONSTRAINT_OPTIONS = ['charging-only', 'bidirectional', 'no-stop'];

/** 기준정보 설비 개체 — 편집기는 이것을 **골라 놓기만** 한다(ADR-062, Master #182). */
type EquipmentUnit = components['schemas']['Equipment'];
type EquipmentTypeRow = components['schemas']['EquipmentType'];
interface EquipmentPlacement {
  solution_id: string;
  solution_name: string;
  map_id: string;
  lifecycle: string;
}
/** `Equipment.placements` — 서버 뷰가 채우는 배치 목록(0040). 모양이 어긋나면 빈 목록. */
function placementsOf(unit: EquipmentUnit): EquipmentPlacement[] {
  if (!Array.isArray(unit.placements)) return [];
  return unit.placements.filter(
    (p): p is EquipmentPlacement =>
      typeof p === 'object' &&
      p !== null &&
      typeof (p as EquipmentPlacement).solution_id === 'string' &&
      typeof (p as EquipmentPlacement).solution_name === 'string',
  );
}

const degOf = (theta: number) => Math.round(((theta * 180) / Math.PI) * 10) / 10;
const radOf = (deg: number) => (deg * Math.PI) / 180;

const ALL_VISIBLE: Record<OverlayLayerKey, boolean> = {
  zones: true,
  links: true,
  nodes: true,
  ports: true,
  equipments: true,
};

/** 단축키 → 도구. 잠긴 도구(coordinate)는 아예 등재하지 않는다. */
const TOOL_SHORTCUTS: Record<string, CanvasTool> = {
  v: 'select',
  z: 'zone',
  n: 'node',
  l: 'link',
  p: 'port',
  e: 'equipment',
  m: 'measure',
};

export default function LayoutEditorView() {
  const { id } = useParams<{ id: string }>();
  const { t } = useTranslation('solution');
  const dispatch = useAppDispatch();
  const canWrite = usePermission('solution:write');

  const overlay = useOverlayDocument(id);
  const pin = useSolutionPin(id);
  // 설비 카드 「규약」 절의 선택지 — 표준 템플릿 + 이 솔루션 조직의 규약 (ADR-063).
  const protocolCatalog = useProtocolCatalog(pin.organizationId);
  const background = useMapBackground(pin.mapId, pin.mapVersionId);
  // 배경 타일 기술자는 안정적인 정체성이어야 한다 — 인라인 객체 리터럴로 넘기면
  // 매 렌더(포인터 이동 시 `setPointer` 가 상위를 재렌더한다)마다 새 객체가 되어
  // 캔버스의 타일 effect(`[backgroundTiles, extent]`)가 재실행되고, 그때마다
  // `setSource(null)→setSource(...)` 로 타일이 사라졌다 다시 뜬다(이동 중 깜박임).
  const backgroundTiles = useMemo(
    () =>
      background.background && pin.mapId
        ? {
            mapId: pin.mapId,
            versionId: background.background.version.id,
            maxZoom: background.background.version.tile_max_zoom,
          }
        : undefined,
    [background.background, pin.mapId],
  );
  const history = useEditorHistory();
  const { reset } = history;
  const equipmentTypes = useEquipmentTypeNames();

  const [tool, setTool] = useState<CanvasTool>('select');
  const [selection, setSelection] = useState<EditorSelection | null>(null);
  const [visibility, setVisibility] = useState(ALL_VISIBLE);
  const [measure, setMeasure] = useState<number | null>(null);
  const [pointer, setPointer] = useState<number[] | undefined>(undefined);
  const [resolution, setResolution] = useState<number | undefined>(undefined);

  // 오른쪽 패널 두 칸 — 「배치」(열 때 첫 칸 · 개체를 고르고 도면에 놓는다)와 「오버레이」
  // (고른 요소의 속성). 도면에서 무엇을 고르면 오버레이로 넘어간다(TASK-178 S2 · C 판단 A).
  const [panelTab, setPanelTab] = useState<'place' | 'overlay'>('place');
  // 배치 칸에서 고른 개체 — 그 뒤 도면을 누른 자리에 놓인다. 편집기는 개체를 만들지 않는다.
  const [pickedUnit, setPickedUnit] = useState<EquipmentUnit | null>(null);
  // 이동 잠금 — 열 때마다 잠긴다(기억하지 않는다 · C 구현 답). 놓기는 막지 않는다.
  const [moveLocked, setMoveLocked] = useState(true);
  // 설비 카드의 포트 행 거르기 — 배선에 쓰는 둘(전체 · 접점 없음)만 남았다(7차 지시).
  const [portFilter, setPortFilter] = useState<'all' | 'noContact'>('all');
  // null = 아직 안 불러옴 · [] = 없음/실패.
  const [units, setUnits] = useState<EquipmentUnit[] | null>(null);
  // 도구 전환 한 곳 — 설비 도구는 배치 칸을 세우고, 다른 도구로 나오면 고른 개체를 내려놓는다.
  const chooseTool = useCallback((next: CanvasTool) => {
    setTool(next);
    if (next === 'equipment') {
      setSelection(null);
      setPanelTab('place');
    } else {
      setPickedUnit(null);
    }
  }, []);
  // 선택이 서면 그 속성이 보여야 한다 — 오버레이 칸으로 넘어간다.
  const select = useCallback((next: EditorSelection | null) => {
    setSelection(next);
    if (next) setPanelTab('overlay');
  }, []);
  // 배치 칸을 열 때마다 새로 읽는다 — 다른 솔루션의 배치가 그사이 바뀌었을 수 있다.
  useEffect(() => {
    if (panelTab !== 'place') return;
    let alive = true;
    void apiClient
      .get<{ items: EquipmentUnit[] }>('/equipments?page=0&page_size=200&sort=name:asc')
      .then((paged) => {
        if (alive) setUnits(paged.items);
      })
      .catch(() => {
        if (alive) setUnits([]);
      });
    return () => {
      alive = false;
    };
  }, [panelTab]);
  // 개체 → 그 타입의 포트 배열 — 개체 포트를 타입의 기하(격자 / 행 목록)로 그린다(TASK-187 S2).
  // 오버레이 설비는 개체 id 만 들므로 개체 목록으로 타입을 찾는다.
  const [unitGeometry, setUnitGeometry] = useState<Map<string, CellArray>>(() => new Map());
  useEffect(() => {
    let alive = true;
    void Promise.all([
      apiClient.get<{ items: EquipmentTypeRow[] }>('/equipment-types?page=0&page_size=200'),
      apiClient.get<{ items: EquipmentUnit[] }>('/equipments?page=0&page_size=200'),
    ])
      .then(([types, unitRows]) => {
        if (!alive) return;
        const byType = new Map(types.items.map((ty) => [ty.id, parseCellArray(ty.ports)]));
        setUnitGeometry(
          new Map(
            unitRows.items.flatMap((unit) => {
              const geometry = byType.get(unit.type_id);
              return geometry ? [[unit.id, geometry] as const] : [];
            }),
          ),
        );
      })
      .catch(() => {
        /* 기하를 못 읽으면 키 순서의 행 목록으로 그린다 */
      });
    return () => {
      alive = false;
    };
  }, []);
  // Esc = 고른 개체를 내려놓는다. 캔버스의 Esc 는 그리던 것만 멈추므로 설비 도구는 여기서 푼다.
  useEffect(() => {
    if (tool !== 'equipment') return undefined;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') chooseTool('select');
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [tool, chooseTool]);

  // 서버 판이 도착/재도착하면 이력을 비우고 그 위에서 다시 편집한다.
  useEffect(() => {
    if (!overlay.loading) reset(overlay.doc);
  }, [overlay.loading, overlay.doc, reset]);

  // live/retired 솔루션은 편집 자체가 거부되므로 읽기 전용으로 연다(ADR-020).
  const lifecycleLocked = pin.lifecycle !== null && pin.lifecycle !== 'draft';
  const readOnly = !canWrite || lifecycleLocked;

  const doc = history.doc;
  const selected = useMemo(() => {
    if (!selection) return null;
    switch (selection.kind) {
      case 'zone':
        return doc.zones.find((z) => z.id === selection.id) ?? null;
      case 'node':
        return doc.nodes.find((n) => n.id === selection.id) ?? null;
      case 'link':
        return doc.links.find((l) => l.id === selection.id) ?? null;
      case 'port':
        return doc.ports.find((p) => p.id === selection.id) ?? null;
      case 'equipment':
        return doc.equipments.find((e) => e.id === selection.id) ?? null;
    }
  }, [doc, selection]);
  // 문서에서 사라진 선택(undo 등)은 패널만 비우면 된다 — 별도 정리 effect 불요.
  const selectedZone = selection?.kind === 'zone' ? (selected as OverlayZone | null) : null;
  const selectedNode = selection?.kind === 'node' ? (selected as OverlayNode | null) : null;
  const selectedLink = selection?.kind === 'link' ? (selected as OverlayLink | null) : null;
  const selectedPort = selection?.kind === 'port' ? (selected as OverlayPort | null) : null;
  /**
   * 이 포트가 든 규약의 매체 — 카탈로그 우선, 없으면 GET 파생값. RF 만 통신 ID 를
   * 쓴다. 규약은 개체 포트가 들고 배치는 읽는다(ADR-063 Amendment 1 결정 8·10).
   */
  const portOwnerMedium = (port: OverlayPort): string | undefined => {
    const dc = port.direct_comm;
    if (!dc) return undefined;
    return protocolCatalog.protocols.find((p) => p.id === dc.protocol_id)?.medium ?? dc.protocol_medium;
  };
  /**
   * 참조 포트의 규약 읽기 글자 — 이름(카탈로그 우선 · 없으면 GET 파생값)과, 이 포트에만
   * 다르게 둔 단계 수. 오버라이드는 개체 포트의 값이고 배치는 손대지 않는다.
   */
  const portProtocolText = (port: OverlayPort): string => {
    const dc = port.direct_comm;
    if (!dc) return t('port.protocolNone');
    const name =
      protocolCatalog.protocols.find((p) => p.id === dc.protocol_id)?.name ??
      dc.protocol_name ??
      dc.protocol_id.slice(0, 8);
    return name;
  };
  /** 규약 단계마다 타임아웃 — 규약과 다른 단계만 읽기 행으로 선다(디자인 4차 M5 · 질문 E). */
  const portTimeoutRows = (port: OverlayPort) => {
    const dc = port.direct_comm;
    if (!dc) return [];
    const protocol = protocolCatalog.protocols.find((p) => p.id === dc.protocol_id);
    return stageTimeouts(protocol?.body.stages ?? [], dc.timeout_overrides);
  };
  const selectedEquipment =
    selection?.kind === 'equipment' ? (selected as OverlayEquipment | null) : null;
  /** 포트의 소유 설비 이름 — 개체 참조면 개체 이름이 라벨로 실려 온다. */
  const equipmentName = (equipId: string | undefined): string => {
    const equipment = doc.equipments.find((e) => e.id === equipId);
    return equipment ? (equipment.label ?? equipment.type_name ?? equipment.equipment_type) : '—';
  };

  const nodeName = useCallback(
    (nodeId: string) => {
      const node = doc.nodes.find((n) => n.id === nodeId);
      return node?.label || nodeId.slice(0, 8);
    },
    [doc.nodes],
  );

  const selectionName = useMemo(() => {
    if (!selection || !selected) return null;
    switch (selection.kind) {
      case 'zone':
        return (selected as OverlayZone).name;
      case 'node':
        return (selected as OverlayNode).label || selection.id.slice(0, 8);
      case 'port': {
        const port = selected as OverlayPort;
        const stack = port.level === undefined ? '' : ` · ${port.level}단`;
        return `${port.label || selection.id.slice(0, 8)}${stack}`;
      }
      case 'equipment': {
        const eq = selected as OverlayEquipment;
        return eq.label || eq.equipment_type;
      }
      case 'link': {
        const link = selected as OverlayLink;
        return `${nodeName(link.from)} → ${nodeName(link.to)}`;
      }
    }
  }, [selection, selected, nodeName]);

  const handleDrawZone = useCallback(
    (polygon: Vertex[]) => {
      const zone: OverlayZone = {
        id: crypto.randomUUID(),
        name: t('layoutEditor.newZoneName'),
        taxonomy: 'work',
        polygon,
      };
      history.run({ kind: 'add', collection: 'zones', item: zone });
      select({ kind: 'zone', id: zone.id });
      setTool('select');
    },
    [history, t, select],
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

  /** 고른 개체를 도면을 누른 자리에 놓는다 — 배치 하나와 그 개체의 포트가 한 번에 선다. */
  const placeUnit = useCallback(
    (unit: EquipmentUnit, pose: OverlayPose) => {
      const item: OverlayEquipment = {
        id: crypto.randomUUID(),
        equipment_id: unit.id,
        // 파생값은 화면용 스냅샷 — 저장 봉투에서 벗겨지고 GET 이 다시 채운다.
        label: unit.name,
        equipment_type: unit.equipment_type,
        pose,
        type_name: unit.type_name,
        manufacturer_id: unit.manufacturer_id ?? null,
        type_is_system: unit.type_is_system,
      };
      // 놓으면 그 개체의 포트가 그대로 따라온다(ADR-066 Amendment 2) — 접점 없이. 개체의
      // 값(별칭 · 단 · 통신 ID · 규약 · 사용)은 화면용 스냅샷이고 저장 봉투에서 벗겨진다.
      // 「사용」은 `equipment_enabled` 로 싣는다 — `enabled` 로 실으면 그것이 이 배치의
      // 오버라이드가 되어 개체 값을 굳힌다(ADR-066 Amendment 3 결정 18).
      const ports: OverlayPort[] = (unit.ports ?? []).map((port) => ({
        id: `${item.id}-${port.id}`,
        equip_id: item.id,
        equipment_port_id: port.id,
        ...(port.label ? { label: port.label } : {}),
        ...(typeof port.level === 'number' ? { level: port.level } : {}),
        ...(port.comm_id ? { comm_id: port.comm_id } : {}),
        ...(port.direction ? { direction: port.direction as OverlayPort['direction'] } : {}),
        ...(port.offset ? { offset: port.offset } : {}),
        ...(port.direct_comm ? { direct_comm: port.direct_comm } : {}),
        ...(port.enabled === false ? { equipment_enabled: false } : {}),
      }));
      history.run(
        ports.length === 0
          ? { kind: 'add', collection: 'equipments', item }
          : {
              kind: 'batch',
              commands: [
                { kind: 'add', collection: 'equipments', item },
                ...ports.map((port) => ({ kind: 'add' as const, collection: 'ports' as const, item: port })),
              ],
            },
      );
      chooseTool('select');
      select({ kind: 'equipment', id: item.id });
    },
    [history, chooseTool, select],
  );

  // 점 배치 — 노드는 도구를 유지한다(연속 배치가 기본 UX). 설비는 배치 칸에서 고른 개체가
  // 있을 때만 놓인다(순서 = 고르고 → 도면 · C 판단 A). 고르기 전의 클릭은 아무것도 만들지 않는다.
  const handlePlace = useCallback(
    (kind: PlaceKind, pose: OverlayPose) => {
      if (kind === 'equipment') {
        if (pickedUnit) placeUnit(pickedUnit, pose);
        return;
      }
      const itemId = crypto.randomUUID();
      const item: OverlayNode = { id: itemId, position: pose, constraints: [] };
      history.run({ kind: 'add', collection: 'nodes', item });
      select({ kind, id: itemId });
    },
    [history, pickedUnit, placeUnit, select],
  );

  /** 배치 칸의 행 — 고르면 설비 도구가 서고 도면을 누를 차례가 된다. 같은 행을 다시 누르면 내려놓는다. */
  const pickUnit = useCallback(
    (unit: EquipmentUnit) => {
      if (pickedUnit?.id === unit.id) {
        chooseTool('select');
        return;
      }
      chooseTool('equipment');
      setPickedUnit(unit);
    },
    [chooseTool, pickedUnit],
  );

  /**
   * 포트 추가 — 좌표가 아니라 **접점 노드**에 한 단을 얹는다.
   *
   * 도구를 유지하는 것은 다른 점 배치와 같지만, 여기서는 같은 노드를 연달아
   * 누르면 다단 랙이 한 단씩 쌓인다는 뜻이 된다(Master #132 의 1층·2층).
   */
  const handleAddPort = useCallback(
    (nodeId: string) => {
      const item: OverlayPort = {
        id: crypto.randomUUID(),
        node_id: nodeId,
        level: nextPortLevel(history.doc, nodeId),
      };
      history.run({ kind: 'add', collection: 'ports', item });
      select({ kind: 'port', id: item.id });
    },
    [history, select],
  );

  const handleLink = useCallback(
    (from: string, to: string) => {
      const item: OverlayLink = { id: crypto.randomUUID(), from, to };
      history.run({ kind: 'add', collection: 'links', item });
      select({ kind: 'link', id: item.id });
    },
    [history, select],
  );

  const handleMove = useCallback(
    (kind: PlaceKind, itemId: string, after: OverlayPose) => {
      const current = history.doc;
      const before =
        kind === 'node'
          ? current.nodes.find((n) => n.id === itemId)?.position
          : current.equipments.find((e) => e.id === itemId)?.pose;
      if (!before) return;
      // OL 이 점을 이미 옮겨놨다. 딸린 링크 선은 문서 파생이라 즉시 따라온다.
      history.run(
        { kind: 'move', collection: `${kind}s` as const, id: itemId, before, after },
        { canvasAlreadyUpdated: true },
      );
    },
    [history],
  );

  const handleDelete = useCallback(() => {
    if (!selection || !selected) return;
    if (selection.kind === 'node') {
      history.run(deleteNodeCommand(history.doc, selected as OverlayNode));
    } else if (selection.kind === 'equipment') {
      history.run(deleteEquipmentCommand(history.doc, selected as OverlayEquipment));
    } else {
      const collection = `${selection.kind}s` as const;
      const items = history.doc[collection] as { id: string }[];
      const index = items.findIndex((it) => it.id === selection.id);
      if (index < 0) return;
      // 컬렉션과 항목 타입은 selection.kind 로 이미 맞다 — 유니언 좁히기용 캐스트.
      history.run({
        kind: 'delete',
        collection,
        item: selected,
        index,
      } as Parameters<typeof history.run>[0]);
    }
    setSelection(null);
  }, [history, selection, selected]);

  /** 「사용」 설계값(영역 · 노드 · 링크 · 설비) — 켜짐은 값을 두지 않는다(없음 = 켜짐 · `Switchable`). */
  const setEnabled = useCallback(
    (
      collection: 'zones' | 'nodes' | 'links' | 'equipments',
      item: { id: string; enabled?: boolean },
      next: boolean,
    ) =>
      // 컬렉션과 항목 타입은 호출부에서 맞다 — 유니언 좁히기용 캐스트(삭제와 같은 관용구).
      history.run({
        kind: 'edit',
        collection,
        id: item.id,
        before: { enabled: item.enabled },
        after: { enabled: next ? undefined : false },
      } as Parameters<typeof history.run>[0]),
    [history],
  );

  /** 위치 칸의 반영 — 드래그와 달리 캔버스가 아직 옛 자리에 있으므로 다시 그리게 둔다. */
  const movePose = useCallback(
    (collection: 'nodes' | 'equipments', itemId: string, before: OverlayPose, after: OverlayPose) =>
      history.run({ kind: 'move', collection, id: itemId, before, after }),
    [history],
  );

  // 편집기에서 고친 개체 값(오프셋 · 통신 ID)은 개체에 먼저 쓴다 — Master #201 「편집기 저장 때 함께」.
  // 오버레이 저장은 개체 파생 키를 벗기므로 이 단계가 없으면 값이 조용히 사라진다. 두 쓰기는
  // 원자가 아니다 — 개체 쓰기가 실패하면 오버레이도 쓰지 않고 그 사실을 알린다.
  const writeUnitPorts = useCallback(
    async (changes: UnitPortChange[]): Promise<boolean> => {
      const byUnit = new Map<string, UnitPortChange[]>();
      for (const change of changes) byUnit.set(change.unitId, [...(byUnit.get(change.unitId) ?? []), change]);
      try {
        for (const [unitId, list] of byUnit) {
          const { data, etag } = await apiClient.getWithMeta<EquipmentUnit>(`/equipments/${unitId}`);
          const ports = applyUnitPortChanges(portsOf(data.ports), list);
          if (!ports) continue;
          await apiClient.put<EquipmentUnit>(
            `/equipments/${unitId}`,
            {
              name: data.name,
              type_id: data.type_id,
              properties: data.properties,
              capabilities: data.capabilities,
              organization_id: data.organization_id ?? null,
              ports,
            },
            etag ? { ifMatch: etag } : undefined,
          );
        }
        return true;
      } catch (error) {
        const detail = error instanceof Error ? error.message : String(error);
        dispatch(notificationEnqueued(t('layoutEditor.unitWriteFailed', { detail }), 'error'));
        return false;
      }
    },
    [dispatch, t],
  );

  const handleSave = useCallback(async () => {
    const changes = unitPortChanges(overlay.doc, history.doc);
    if (changes.length > 0 && !(await writeUnitPorts(changes))) return;
    const outcome = await overlay.save(history.doc);
    if (outcome === 'saved') {
      reset(history.doc);
      dispatch(notificationEnqueued(t('layoutEditor.saved'), 'success'));
    } else if (outcome === 'error') {
      dispatch(notificationEnqueued(t('layoutEditor.saveFailed'), 'error'));
    }
  }, [writeUnitPorts, overlay, history.doc, reset, dispatch, t]);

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
      if (mod) return;
      const key = event.key.toLowerCase();
      // 측정·선택은 읽기 전용에서도 쓸 수 있는 조회 도구다.
      if (key === 'v' || key === 'm') {
        chooseTool(TOOL_SHORTCUTS[key]);
        return;
      }
      if (readOnly) return;
      if (event.key === 'Delete') handleDelete();
      const shortcutTool = TOOL_SHORTCUTS[key];
      if (shortcutTool) chooseTool(shortcutTool);
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [history, handleDelete, readOnly, chooseTool]);

  if (!id) return null;

  const counts: Record<OverlayLayerKey, number> = {
    zones: doc.zones.length,
    links: doc.links.length,
    nodes: doc.nodes.length,
    ports: doc.ports.length,
    equipments: doc.equipments.length,
  };

  const hintKey =
    tool === 'zone'
      ? 'drawing'
      : tool === 'select'
        ? 'idle'
        : tool; // node·link·anchor·equipment·measure 는 도구명 그대로 힌트 키.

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
            {/* 이동 잠금 — 열 때마다 잠긴다. 새로 놓기와 영역 꼭짓점 편집은 막지 않는다(C 판단 D). */}
            <Tooltip
              title={
                moveLocked
                  ? t('layoutEditor.moveLock.lockedTip')
                  : t('layoutEditor.moveLock.unlockedTip')
              }
            >
              <Button
                size="small"
                variant="outlined"
                color={moveLocked ? 'warning' : 'inherit'}
                startIcon={moveLocked ? <LockIcon fontSize="small" /> : <LockOpenIcon fontSize="small" />}
                aria-pressed={moveLocked}
                data-testid="move-lock"
                onClick={() => setMoveLocked((prev) => !prev)}
                sx={{ whiteSpace: 'nowrap' }}
              >
                {moveLocked ? t('layoutEditor.moveLock.locked') : t('layoutEditor.moveLock.unlocked')}
              </Button>
            </Tooltip>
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
        {/* 도구 레일 — 9종. 조회 도구(선택·측정)는 읽기 전용에서도 산다 */}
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
            const viewOnlyTool = entry.id === 'select' || entry.id === 'measure';
            const locked = !entry.available || (readOnly && !viewOnlyTool);
            const active = !locked && entry.id === tool;
            return (
              <Stack key={entry.id} alignItems="center" spacing={0.25}>
                <Tooltip
                  title={
                    entry.available
                      ? t(`layoutEditor.tools.${entry.id}`)
                      : // 좌표계는 "후속 제공"이 아니라 **다른 화면 소관**이다:
                        // CRS 는 배경 버전에 고정되고(ADR-028 §6) 배경은 편집기에서
                        // 읽기 전용이라, 바꾸려면 기준정보에서 새 버전을 발행한다.
                        entry.id === 'coordinate'
                        ? t('layoutEditor.tools.coordinateElsewhere')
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
                        if (entry.id === 'delete') handleDelete();
                        else if (entry.id !== 'coordinate') chooseTool(entry.id);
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

        {/* 레이어 패널 — 배경(잠금) / 오버레이 5종(가시성 토글 + 개수) */}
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
          {(['drawing', 'walls'] as const).map((key) => (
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
          {OVERLAY_LAYER_KEYS.map((key) => {
            const visible = visibility[key];
            const activeLayer = selection && `${selection.kind}s` === key;
            return (
              <Stack
                key={key}
                direction="row"
                alignItems="center"
                spacing={1}
                sx={{
                  px: 1,
                  py: 0.25,
                  borderRadius: 1,
                  bgcolor: activeLayer ? 'action.selected' : undefined,
                  opacity: visible ? 1 : 0.45,
                }}
              >
                <IconButton
                  size="small"
                  aria-label={t('layoutEditor.layers.toggle', {
                    name: t(`layoutEditor.layers.${key}`),
                  })}
                  onClick={() => setVisibility((prev) => ({ ...prev, [key]: !prev[key] }))}
                >
                  {visible ? (
                    <VisibilityIcon sx={{ fontSize: 15, color: activeLayer ? 'primary.main' : 'text.secondary' }} />
                  ) : (
                    <VisibilityOffIcon sx={{ fontSize: 15, color: 'text.disabled' }} />
                  )}
                </IconButton>
                <Typography
                  variant="body2"
                  fontWeight={activeLayer ? 600 : 400}
                  sx={{ flex: 1 }}
                  color={visible ? 'text.primary' : 'text.disabled'}
                >
                  {t(`layoutEditor.layers.${key}`)}
                </Typography>
                <Typography
                  variant="caption"
                  fontWeight={700}
                  color={counts[key] > 0 ? 'primary.main' : 'text.disabled'}
                  data-testid={`${key}-layer-count`}
                >
                  {counts[key]}
                </Typography>
              </Stack>
            );
          })}
        </Stack>

        {/* 캔버스 */}
        <Box sx={{ flex: 1, minWidth: 0, position: 'relative' }}>
          {overlay.loading ? (
            <Stack alignItems="center" justifyContent="center" sx={{ height: '100%' }}>
              <CircularProgress size={28} />
            </Stack>
          ) : (
            <LayoutCanvas
              doc={doc}
              selection={selection}
              renderKey={history.renderKey}
              tool={tool}
              readOnly={readOnly}
              moveLocked={moveLocked}
              visibility={visibility}
              // 현장 범위와 바닥 타일은 발행된 배경 버전에서 온다(ADR-028).
              // 아직 임포트 전이면 둘 다 없고, 캔버스가 기본 범위 +
              // 플레이스홀더로 폴백한다.
              extent={background.background?.extent}
              backgroundTiles={backgroundTiles}
              // 설계값으로 꺼 둔 객체를 맵에서도 읽게 한다 (ADR-068). 편집기는
              // `enabledOf` 를 넘기지 않으므로 설계값이 곧 답이고, 관제만 그 위에
              // 라이브 층을 얹는다 — 도형 어휘는 둘이 같다.
              offLabel={t('layoutEditor.properties.disabledTag')}
              onSelect={select}
              onDrawZone={handleDrawZone}
              onReshapeZone={handleReshapeZone}
              onPlace={handlePlace}
              onMove={handleMove}
              onLink={handleLink}
              onAddPort={handleAddPort}
              onMeasure={setMeasure}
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
              {t(`layoutEditor.hint.${hintKey}`, { name: pin.mapName })}
            </Typography>
          )}
        </Box>

        {/* 속성 패널 — 선택 종류별 형태 */}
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
          {/* 패널 두 칸 — 「배치」가 첫 칸이다(열 때 · C 판단 A). 시안의 「정책」 칸은 계약이
              서기 전이라 세우지 않는다(B60). */}
          <ToggleButtonGroup
            exclusive
            fullWidth
            size="small"
            value={panelTab}
            onChange={(_, next: 'place' | 'overlay' | null) => {
              if (next) setPanelTab(next);
            }}
            data-testid="editor-panel-tabs"
          >
            <ToggleButton value="place">{t('layoutEditor.panel.place')}</ToggleButton>
            <ToggleButton value="overlay">{t('layoutEditor.panel.overlay')}</ToggleButton>
          </ToggleButtonGroup>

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

          {/* 배치 칸 = 기준정보 개체를 고르고 도면을 눌러 놓는다(시안 §6 · 편집기는 개체를
              만들지 않는다 · ADR-062). 순서는 고르기가 먼저다(C 판단 A). */}
          {panelTab === 'place' && (
            <Stack spacing={1} data-testid="equipment-picker">
              <Typography variant="subtitle2" fontWeight={700}>
                {t('layoutEditor.picker.title')}
              </Typography>
              <Typography variant="caption" color="text.disabled">
                {t('layoutEditor.picker.hint')}
              </Typography>
              {!readOnly && (
                <Typography
                  variant="caption"
                  fontWeight={600}
                  color={pickedUnit ? 'success.main' : 'text.secondary'}
                  data-testid="equipment-picker-status"
                >
                  {pickedUnit
                    ? t('layoutEditor.picker.placing', { name: pickedUnit.name })
                    : t('layoutEditor.picker.pickFirst')}
                </Typography>
              )}
              {units === null ? (
                <Typography variant="caption" color="text.disabled">
                  {t('layoutEditor.picker.loading')}
                </Typography>
              ) : units.length === 0 ? (
                <Typography variant="caption" color="text.disabled">
                  {t('layoutEditor.picker.empty')}
                </Typography>
              ) : (
                <Stack spacing={0.5} sx={{ maxHeight: 360, overflowY: 'auto' }}>
                  {[...units]
                    .map((unit) => {
                      const placedHere = doc.equipments.some((e) => e.equipment_id === unit.id);
                      const elsewhere = placementsOf(unit).filter((p) => p.solution_id !== id);
                      const rank = placedHere ? 2 : elsewhere.length > 0 ? 1 : 0;
                      return { unit, placedHere, elsewhere, rank };
                    })
                    .sort((a, b) => a.rank - b.rank)
                    .map(({ unit, placedHere, elsewhere }) => {
                      const picked = pickedUnit?.id === unit.id;
                      const badge = placedHere
                        ? t('layoutEditor.picker.placedHere')
                        : elsewhere.length > 0
                          ? t('layoutEditor.picker.placedElsewhere', {
                              name: elsewhere[0].solution_name,
                            })
                          : t('layoutEditor.picker.unplaced');
                      return (
                        <Tooltip
                          key={unit.id}
                          title={
                            placedHere
                              ? t('layoutEditor.picker.tipPlacedHere')
                              : elsewhere.length > 0
                                ? t('layoutEditor.picker.tipElsewhere')
                                : ''
                          }
                        >
                          <span>
                            <Button
                              fullWidth
                              size="small"
                              variant={picked ? 'contained' : 'outlined'}
                              disableElevation
                              disabled={readOnly || placedHere}
                              aria-pressed={picked}
                              onClick={() => pickUnit(unit)}
                              data-testid="equipment-picker-row"
                              sx={{
                                justifyContent: 'space-between',
                                textTransform: 'none',
                                opacity: placedHere ? 0.55 : 1,
                              }}
                            >
                              {/* 이름이 길면 배지를 덮지 않고 줄임표로 끝난다 — 배지는 제 폭을 지킨다. */}
                              <Stack alignItems="flex-start" sx={{ minWidth: 0, flex: 1, overflow: 'hidden', textAlign: 'left' }}>
                                <Typography variant="body2" fontWeight={700} noWrap sx={{ maxWidth: '100%' }}>
                                  {unit.name}
                                </Typography>
                                <Typography variant="caption" color={picked ? 'inherit' : 'text.disabled'} noWrap sx={{ maxWidth: '100%' }}>
                                  {unit.type_is_system
                                    ? t('layoutEditor.properties.instanceGeneric')
                                    : unit.type_name}
                                  {' · '}
                                  {unit.equipment_type}
                                </Typography>
                              </Stack>
                              <Chip
                                size="small"
                                label={badge}
                                color={placedHere ? 'default' : elsewhere.length > 0 ? 'warning' : 'success'}
                                variant={picked ? 'filled' : 'outlined'}
                                sx={{ height: 20, fontSize: 10.5, flex: 'none', ml: 1 }}
                              />
                            </Button>
                          </span>
                        </Tooltip>
                      );
                    })}
                </Stack>
              )}
              {moveLocked && !readOnly && (
                <Typography variant="caption" color="warning.main">
                  {t('layoutEditor.moveLock.placeHint')}
                </Typography>
              )}
              <Button
                component={RouterLink}
                to="/master/equipments"
                size="small"
                variant="text"
                sx={{ alignSelf: 'flex-start', textTransform: 'none' }}
              >
                {t('layoutEditor.picker.register')}
              </Button>
            </Stack>
          )}

          {panelTab === 'overlay' && (
          <>
          <Typography variant="overline" color="text.disabled">
            {t('layoutEditor.properties.title')}
          </Typography>

          {selectedZone && (
            <>
              <UseRow
                checked={selectedZone.enabled !== false}
                disabled={readOnly}
                onChange={(next) => setEnabled('zones', selectedZone, next)}
              />
              <TextField
                size="small"
                label={t('layoutEditor.properties.name')}
                value={selectedZone.name}
                disabled={readOnly}
                onChange={(event) =>
                  history.run({
                    kind: 'edit',
                    collection: 'zones',
                    id: selectedZone.id,
                    before: { name: selectedZone.name },
                    after: { name: event.target.value },
                  })
                }
              />
              <TextField
                select
                size="small"
                label={t('layoutEditor.properties.taxonomy')}
                value={selectedZone.taxonomy}
                disabled={readOnly}
                onChange={(event) =>
                  history.run({
                    kind: 'edit',
                    collection: 'zones',
                    id: selectedZone.id,
                    before: { taxonomy: selectedZone.taxonomy },
                    after: { taxonomy: event.target.value as ZoneTaxonomy },
                  })
                }
              >
                {ZONE_TAXONOMY.map((value) => (
                  <MenuItem key={value} value={value}>
                    {t(`layoutEditor.taxonomy.${value}`)}
                  </MenuItem>
                ))}
              </TextField>
              <PropertyRow
                label={t('layoutEditor.properties.vertices')}
                value={String(selectedZone.polygon.length)}
              />
            </>
          )}

          {selectedNode && (
            <>
              <UseRow
                checked={selectedNode.enabled !== false}
                disabled={readOnly}
                onChange={(next) => setEnabled('nodes', selectedNode, next)}
              />
              <TextField
                size="small"
                label={t('layoutEditor.properties.name')}
                value={selectedNode.label ?? ''}
                disabled={readOnly}
                onChange={(event) =>
                  history.run({
                    kind: 'edit',
                    collection: 'nodes',
                    id: selectedNode.id,
                    before: { label: selectedNode.label },
                    after: { label: event.target.value || undefined },
                  })
                }
              />
              <Autocomplete
                multiple
                freeSolo
                size="small"
                options={NODE_CONSTRAINT_OPTIONS}
                value={selectedNode.constraints}
                disabled={readOnly}
                onChange={(_, value) =>
                  history.run({
                    kind: 'edit',
                    collection: 'nodes',
                    id: selectedNode.id,
                    before: { constraints: selectedNode.constraints },
                    after: { constraints: [...new Set(value)] },
                  })
                }
                renderTags={(value, getTagProps) =>
                  value.map((option, index) => (
                    <Chip size="small" label={option} {...getTagProps({ index })} key={option} />
                  ))
                }
                renderInput={(params) => (
                  <TextField {...params} label={t('layoutEditor.properties.constraints')} />
                )}
              />
              <MeterField
                key={`${selectedNode.id}-x`}
                label={t('layoutEditor.properties.posX')}
                value={selectedNode.position.x}
                disabled={readOnly}
                testId="node-pos-x"
                onCommit={(x) => movePose('nodes', selectedNode.id, selectedNode.position, { ...selectedNode.position, x })}
              />
              <MeterField
                key={`${selectedNode.id}-y`}
                label={t('layoutEditor.properties.posY')}
                value={selectedNode.position.y}
                disabled={readOnly}
                testId="node-pos-y"
                onCommit={(y) => movePose('nodes', selectedNode.id, selectedNode.position, { ...selectedNode.position, y })}
              />
            </>
          )}

          {selectedLink && (
            <>
              <UseRow
                checked={selectedLink.enabled !== false}
                disabled={readOnly}
                onChange={(next) => setEnabled('links', selectedLink, next)}
              />
              <PropertyRow
                label={t('layoutEditor.properties.from')}
                value={nodeName(selectedLink.from)}
              />
              <PropertyRow label={t('layoutEditor.properties.to')} value={nodeName(selectedLink.to)} />
              <TextField
                size="small"
                type="number"
                label={t('layoutEditor.properties.speedLimit')}
                value={selectedLink.speed_limit ?? ''}
                disabled={readOnly}
                inputProps={{ min: 0, step: 0.1 }}
                onChange={(event) => {
                  const raw = event.target.value;
                  const parsed = raw === '' ? undefined : Math.max(0, Number(raw));
                  history.run({
                    kind: 'edit',
                    collection: 'links',
                    id: selectedLink.id,
                    before: { speed_limit: selectedLink.speed_limit },
                    after: { speed_limit: parsed },
                  });
                }}
              />
              <TextField
                size="small"
                type="number"
                label={t('layoutEditor.properties.cost')}
                value={selectedLink.cost ?? ''}
                disabled={readOnly}
                inputProps={{ min: 0, step: 0.1 }}
                onChange={(event) => {
                  const raw = event.target.value;
                  const parsed = raw === '' ? undefined : Math.max(0, Number(raw));
                  history.run({
                    kind: 'edit',
                    collection: 'links',
                    id: selectedLink.id,
                    before: { cost: selectedLink.cost },
                    after: { cost: parsed },
                  });
                }}
              />
            </>
          )}

          {selectedPort && (
            <>
              {/* 포트 속성 순서 = 무엇인가(이름 · 사용) → 어디에 붙는가 → 어떻게 쓰는가(편집기
                  오버레이 정리 6차). 개체 포트는 소유 설비 · 방향 · 오프셋 · 규약 · 통신 ID 를 읽기로
                  들고, 여기서 고치는 것은 「사용」과 접점 노드 둘뿐이다(7차 · ADR-066 Amendment 4). */}
              {isUnitPort(selectedPort) && (
                <>
                  <Stack spacing={0.5} sx={{ p: 1.25, borderRadius: 1, bgcolor: 'action.hover' }} data-testid="port-unit-card">
                    <Typography variant="body2" fontWeight={700} noWrap>
                      {selectedPort.equipment_port_id}
                      {selectedPort.label ? ` · ${selectedPort.label}` : ''}
                    </Typography>
                  </Stack>
                  {/* 개체 값 — 저장처는 설비 개체다(ADR-066 결정 5). 오프셋 · 통신 ID 는 여기서도 고치고
                      편집기 「저장」 때 개체에 함께 쓴다(디자인 4차 M2 · Master #201). 나머지는 읽기다. */}
                  <PropertyRow
                    label={t('layoutEditor.properties.portOwner')}
                    value={equipmentName(selectedPort.equip_id)}
                  />
                  <PropertyRow
                    label={t('port.direction')}
                    value={t(`port.directionOption.${directionOf(selectedPort.direction)}`)}
                  />
                  <PortOffsetField
                    value={selectedPort.offset ?? null}
                    disabled={readOnly}
                    onChange={(next) =>
                      history.run({
                        kind: 'edit',
                        collection: 'ports',
                        id: selectedPort.id,
                        before: { offset: selectedPort.offset },
                        after: { offset: next ?? undefined },
                      })
                    }
                  />
                  <PropertyRow label={t('port.protocol')} value={portProtocolText(selectedPort)} />
                  {portTimeoutRows(selectedPort).length > 0 && (
                    <>
                      <PropertyRow
                        label={t('port.timeout')}
                        value={(() => {
                          const count = portTimeoutRows(selectedPort).filter((row) => row.current !== undefined).length;
                          return count > 0 ? t('port.timeoutSetCount', { count }) : t('port.timeoutDefault');
                        })()}
                      />
                      {portTimeoutRows(selectedPort)
                        .filter((row) => row.current !== undefined)
                        .map((row) => (
                          <PropertyRow key={row.index} label={row.name} value={`${row.current}s`} />
                        ))}
                    </>
                  )}
                  {/* 통신 ID 는 RF 규약에서만 뜻이 있다 — IR 은 마주봄이 주소다(규칙 24). */}
                  {portOwnerMedium(selectedPort) === 'RF' && (
                    <TextField
                      size="small"
                      label={t('layoutEditor.properties.portCommId')}
                      value={selectedPort.comm_id ?? ''}
                      disabled={readOnly}
                      error={!selectedPort.comm_id}
                      placeholder={t('layoutEditor.properties.portCommIdPlaceholder')}
                      slotProps={{ htmlInput: { 'data-testid': 'port-comm-id' } }}
                      onChange={(event) =>
                        history.run({
                          kind: 'edit',
                          collection: 'ports',
                          id: selectedPort.id,
                          before: { comm_id: selectedPort.comm_id },
                          after: { comm_id: event.target.value.trim() || undefined },
                        })
                      }
                    />
                  )}
                  {/* 여기부터 이 도면의 값 — 개체 값과 절 머리 한 낱말로 가른다(디자인 4차 질문 A). */}
                  <Divider />
                  <Typography variant="caption" fontWeight={700} color="text.secondary">
                    {t('layoutEditor.properties.thisLayout')}
                  </Typography>
                </>
              )}
              {/* 「사용」 = 이 배치가 덮는 값(ADR-066 Amendment 3 결정 16·17). 실효값 =
                  배치 ?? 개체 설계값이고, 개체와 같은 값으로 되돌리면 오버라이드 자체를
                  걷는다 — 같은 값을 굳혀 두면 나중에 개체가 바뀌어도 따라가지 않는다. */}
              <UseRow
                checked={portEnabled(selectedPort)}
                disabled={readOnly}
                onChange={(next) => {
                  const unitValue = selectedPort.equipment_enabled ?? true;
                  history.run({
                    kind: 'edit',
                    collection: 'ports',
                    id: selectedPort.id,
                    before: { enabled: selectedPort.enabled },
                    after: { enabled: next === unitValue ? undefined : next },
                  });
                }}
              >
                {/* 개체 값과 다를 때만 그 사실과 되돌리는 길을 보인다(Amendment 3 파급). */}
                {selectedPort.enabled !== undefined && isUnitPort(selectedPort) && (
                  <>
                    <Typography variant="caption" color="warning.main" fontWeight={700}>
                      {t('port.useOverride', {
                        unit: t(selectedPort.equipment_enabled === false ? 'port.useOff' : 'port.useOn'),
                      })}
                    </Typography>
                    <Button
                      size="small"
                      variant="text"
                      disabled={readOnly}
                      sx={{ minWidth: 0, px: 0.5 }}
                      onClick={() =>
                        history.run({
                          kind: 'edit',
                          collection: 'ports',
                          id: selectedPort.id,
                          before: { enabled: selectedPort.enabled },
                          after: { enabled: undefined },
                        })
                      }
                    >
                      {t('port.useRevert')}
                    </Button>
                  </>
                )}
              </UseRow>
              {!isUnitPort(selectedPort) && (
                <>
                  {/* 물리만 있는 포트(옛 오버레이) — 개체가 없으니 값의 주인이 이 배치다. */}
                  <TextField
                    size="small"
                    label={t('layoutEditor.properties.name')}
                    value={selectedPort.label ?? ''}
                    disabled={readOnly}
                    onChange={(event) =>
                      history.run({
                        kind: 'edit',
                        collection: 'ports',
                        id: selectedPort.id,
                        before: { label: selectedPort.label },
                        after: { label: event.target.value || undefined },
                      })
                    }
                  />
                  <TextField
                    size="small"
                    type="number"
                    label={t('layoutEditor.properties.level')}
                    value={selectedPort.level ?? ''}
                    disabled={readOnly}
                    inputProps={{ step: 1 }}
                    helperText={t('layoutEditor.properties.levelHint')}
                    onChange={(event) => {
                      const raw = event.target.value;
                      const parsed = raw === '' ? undefined : Math.trunc(Number(raw));
                      if (parsed !== undefined && !Number.isFinite(parsed)) return;
                      history.run({
                        kind: 'edit',
                        collection: 'ports',
                        id: selectedPort.id,
                        before: { level: selectedPort.level },
                        after: { level: parsed },
                      });
                    }}
                  />
                  {/* 소유 설비 — "어느 설비의 몇 번 포트"의 앞부분(ADR-060 Slice 2).
                      후보는 같은 오버레이의 설비 배치이고 각 행이 포트 개수를 함께 든다.
                      비우면 물리만 있는 포트로 저장된다(D2). */}
                  <TextField
                    select
                    size="small"
                    label={t('layoutEditor.properties.portOwner')}
                    value={
                      selectedPort.equip_id &&
                      doc.equipments.some((e) => e.id === selectedPort.equip_id)
                        ? selectedPort.equip_id
                        : ''
                    }
                    disabled={readOnly}
                    error={!selectedPort.equip_id}
                    helperText={
                      selectedPort.equip_id
                        ? t('layoutEditor.properties.portOwnerHint')
                        : t('layoutEditor.properties.portOwnerMissing')
                    }
                    inputProps={{ 'data-testid': 'port-owner-select' }}
                    onChange={(event) => {
                      const next = event.target.value || undefined;
                      history.run({
                        kind: 'edit',
                        collection: 'ports',
                        id: selectedPort.id,
                        before: { equip_id: selectedPort.equip_id },
                        after: { equip_id: next },
                      });
                    }}
                  >
                    <MenuItem value="">
                      <em>{t('layoutEditor.properties.portOwnerNone')}</em>
                    </MenuItem>
                    {doc.equipments.map((equipment) => (
                      <MenuItem key={equipment.id} value={equipment.id}>
                        {t('layoutEditor.properties.portOwnerOption', {
                          name: equipment.label ?? equipment.type_name ?? equipment.equipment_type,
                          count: doc.ports.filter((p) => p.equip_id === equipment.id).length,
                        })}
                      </MenuItem>
                    ))}
                  </TextField>
                  {/* 통신 ID = 로봇이 이 포트를 무선으로 지목하는 주소 (ADR-061: 포트에 산다).
                      규약 매체가 RF 일 때만 칸이 선다. 비어 있음은 붉은 테두리와 ⓘ 툴팁이 말한다
                      (경고 문구는 걷었다 — 편집기 오버레이 정리 2차). */}
                  {portOwnerMedium(selectedPort) === 'RF' && (
                    <TextField
                      size="small"
                      label={t('layoutEditor.properties.portCommId')}
                      value={selectedPort.comm_id ?? ''}
                      disabled={readOnly}
                      error={!selectedPort.comm_id}
                      placeholder={t('layoutEditor.properties.portCommIdPlaceholder')}
                      inputProps={{ 'data-testid': 'port-comm-id' }}
                      slotProps={{
                        input: {
                          endAdornment: (
                            <Tooltip title={t('layoutEditor.properties.portCommIdHint')}>
                              <InfoIcon fontSize="small" color="disabled" aria-label={t('layoutEditor.properties.portCommIdHint')} />
                            </Tooltip>
                          ),
                        },
                      }}
                      onChange={(event) =>
                        history.run({
                          kind: 'edit',
                          collection: 'ports',
                          id: selectedPort.id,
                          before: { comm_id: selectedPort.comm_id },
                          after: { comm_id: event.target.value.trim() || undefined },
                        })
                      }
                    />
                  )}
                  {/* 방향은 물리 전용 포트만 여기서 정한다 — 개체 포트의 방향은 설비 기준정보가
                      든다(ADR-066 Amendment 4 결정 20). */}
                  <PortDirectionField
                    value={selectedPort.direction}
                    disabled={readOnly}
                    helperText={t('port.directionHint')}
                    fullWidth
                    onChange={(next) =>
                      history.run({
                        kind: 'edit',
                        collection: 'ports',
                        id: selectedPort.id,
                        // `Both` 는 캐노니컬 기본이라 오버레이에 남기지 않는다(빈 값 = 양방향).
                        before: { direction: selectedPort.direction },
                        after: { direction: next ?? undefined },
                      })
                    }
                  />
                </>
              )}
              {/* 접점 노드 — 개체 포트는 노드 없이 따라오므로 여기서 정한다(ADR-066 Amendment 2 ·
                  시안 C ⑫: 타이핑 검색 · 항목 = 노드 id 만). 비우면 트레이(접점 없음)이고, 켜진
                  포트의 접점 누락은 승격 게이트가 거른다. */}
              <Autocomplete
                size="small"
                options={doc.nodes.map((node) => node.id)}
                getOptionLabel={(id) => nodeName(id)}
                value={selectedPort.node_id && doc.nodes.some((n) => n.id === selectedPort.node_id) ? selectedPort.node_id : null}
                disabled={readOnly}
                onChange={(_, next) =>
                  history.run({
                    kind: 'edit',
                    collection: 'ports',
                    id: selectedPort.id,
                    before: { node_id: selectedPort.node_id },
                    after: { node_id: next ?? undefined },
                  })
                }
                renderInput={(params) => (
                  <TextField
                    {...params}
                    label={t('layoutEditor.properties.contactNode')}
                    error={!selectedPort.node_id && selectedPort.enabled !== false}
                    placeholder={t('layoutEditor.properties.contactNodeNone')}
                    inputProps={{ ...params.inputProps, 'data-testid': 'port-contact-node' }}
                  />
                )}
              />
            </>
          )}

          {/* 노드를 고르면 그 노드에 쌓인 포트가 단 순서로 보인다 — 지도는 개수만
              말하고 어느 단인지는 여기가 말한다(Master #132). */}
          {selectedNode && portsOnNode(doc, selectedNode.id).length > 0 && (
            <>
              <Divider />
              <Typography variant="caption" color="text.secondary">
                {t('layoutEditor.properties.portsOnNode', {
                  count: portsOnNode(doc, selectedNode.id).length,
                })}
              </Typography>
              <Stack spacing={0.5}>
                {portsOnNode(doc, selectedNode.id).map((port) => (
                  <Button
                    key={port.id}
                    size="small"
                    variant="outlined"
                    sx={{ justifyContent: 'flex-start' }}
                    onClick={() => setSelection({ kind: 'port', id: port.id })}
                  >
                    {port.level === undefined
                      ? (port.label ?? port.id.slice(0, 8))
                      : `${port.level} · ${port.label ?? port.id.slice(0, 8)}`}
                  </Button>
                ))}
              </Stack>
            </>
          )}

          {/* 설비 카드 순서 = 「사용」이 맨 위(무엇을 쓰는가가 먼저 · 3차 지시) → 개체 머리 →
              위치 X · Y · 각도 → 포트 행. 개체 고르기는 배치 칸으로 옮겼다(TASK-178 S2). */}
          {selectedEquipment && (
            <UseRow
              checked={selectedEquipment.enabled !== false}
              disabled={readOnly}
              onChange={(next) => setEnabled('equipments', selectedEquipment, next)}
            />
          )}

          {selectedEquipment && selectedEquipment.equipment_id && (
            // 개체 참조 배치 — 이름·타입·속성은 기준정보 소유(읽기 전용, 시안 §7).
            <Stack spacing={0.5} sx={{ p: 1.25, borderRadius: 1, bgcolor: 'action.hover' }}>
              <Stack direction="row" alignItems="center" spacing={1}>
                <Typography variant="body2" fontWeight={700} noWrap sx={{ flex: 1 }}>
                  {selectedEquipment.label ?? selectedEquipment.equipment_id.slice(0, 8)}
                </Typography>
                <Button
                  component={RouterLink}
                  to="/master/equipments"
                  size="small"
                  variant="text"
                  sx={{ textTransform: 'none', minWidth: 0, px: 0.5 }}
                >
                  {t('layoutEditor.properties.instanceOpen')}
                </Button>
              </Stack>
              <Typography variant="caption" color="text.secondary" noWrap>
                {selectedEquipment.type_is_system
                  ? t('layoutEditor.properties.instanceGeneric')
                  : (selectedEquipment.type_name ?? '')}
                {' · '}
                {selectedEquipment.equipment_type}
              </Typography>
              <Typography variant="caption" color="text.disabled">
                {t('layoutEditor.properties.instanceHint')}
              </Typography>
            </Stack>
          )}

          {selectedEquipment && !selectedEquipment.equipment_id && (
            <>
              {/* 옛 오버레이(IR 유래) — 종류 문자열만 있는 배치. 이행기 동안 예전 편집을 유지한다. */}
              <TextField
                size="small"
                label={t('layoutEditor.properties.name')}
                value={selectedEquipment.label ?? ''}
                disabled={readOnly}
                onChange={(event) =>
                  history.run({
                    kind: 'edit',
                    collection: 'equipments',
                    id: selectedEquipment.id,
                    before: { label: selectedEquipment.label },
                    after: { label: event.target.value || undefined },
                  })
                }
              />
              <TextField
                select
                size="small"
                label={t('layoutEditor.properties.equipmentType')}
                value={selectedEquipment.equipment_type}
                disabled={readOnly}
                onChange={(event) =>
                  history.run({
                    kind: 'edit',
                    collection: 'equipments',
                    id: selectedEquipment.id,
                    before: { equipment_type: selectedEquipment.equipment_type },
                    after: { equipment_type: event.target.value },
                  })
                }
              >
                {/* 서버 목록 밖 저장값도 원문 유지(058C 규칙) — 목록에 합쳐 노출 */}
                {[...new Set([...equipmentTypes, selectedEquipment.equipment_type])].map((value) => (
                  <MenuItem key={value} value={value}>
                    {value}
                  </MenuItem>
                ))}
              </TextField>
            </>
          )}

          {selectedEquipment && (
            <>
              {/* 위치는 칸마다 한 줄 · 각각 입력 — 한 문자열로 합치면 사람이 규칙대로 적지 않는다
                  (편집기 오버레이 정리 3차). 단위는 라벨이 든다. */}
              <MeterField
                key={`${selectedEquipment.id}-x`}
                label={t('layoutEditor.properties.posX')}
                value={selectedEquipment.pose.x}
                disabled={readOnly}
                testId="equipment-pos-x"
                onCommit={(x) =>
                  movePose('equipments', selectedEquipment.id, selectedEquipment.pose, { ...selectedEquipment.pose, x })
                }
              />
              <MeterField
                key={`${selectedEquipment.id}-y`}
                label={t('layoutEditor.properties.posY')}
                value={selectedEquipment.pose.y}
                disabled={readOnly}
                testId="equipment-pos-y"
                onCommit={(y) =>
                  movePose('equipments', selectedEquipment.id, selectedEquipment.pose, { ...selectedEquipment.pose, y })
                }
              />
              <MeterField
                key={`${selectedEquipment.id}-theta`}
                label={t('layoutEditor.properties.theta')}
                value={degOf(selectedEquipment.pose.theta)}
                disabled={readOnly}
                testId="equipment-pos-theta"
                onCommit={(deg) =>
                  movePose('equipments', selectedEquipment.id, selectedEquipment.pose, {
                    ...selectedEquipment.pose,
                    theta: radOf(deg),
                  })
                }
              />
            </>
          )}

          {/* 이 개체의 포트(참조) — 편집기가 정하는 것은 **접점 노드와 「사용」 둘**이다
              (ADR-066 Amendment 4 결정 22). 행을 누르면 그 포트가 선택된다. 칩은 배선에 쓰는
              둘만 남았다(전체 · 접점 없음 — 7차 지시). */}
          {selectedEquipment && selectedEquipment.equipment_id && (() => {
            const unitPorts = doc.ports.filter((p) => p.equip_id === selectedEquipment.id && isUnitPort(p));
            if (unitPorts.length === 0) return null;
            const unplaced = unitPorts.filter((p) => !p.node_id && p.enabled !== false);
            const shown = portFilter === 'noContact' ? unplaced : unitPorts;
            return (
              <>
                <Stack direction="row" spacing={0.5} alignItems="center">
                  <Chip
                    size="small"
                    clickable
                    label={t('layoutEditor.properties.portFilterAll', { count: unitPorts.length })}
                    color={portFilter === 'all' ? 'primary' : 'default'}
                    variant={portFilter === 'all' ? 'filled' : 'outlined'}
                    onClick={() => setPortFilter('all')}
                  />
                  <Chip
                    size="small"
                    clickable
                    label={t('layoutEditor.properties.unitPortsUnplaced', { count: unplaced.length })}
                    color={portFilter === 'noContact' ? 'warning' : 'default'}
                    variant={portFilter === 'noContact' ? 'filled' : 'outlined'}
                    onClick={() => setPortFilter('noContact')}
                    data-testid="unit-ports-no-contact"
                  />
                </Stack>
                {/* 표시는 타입 추가 · 설비 속성과 같은 조각이다(디자인 4차 M1 · M4) — 셀 구조 타입이면
                    격자, 아니면 행 목록이고 꼬리가 접점 노드를 든다. 격자는 칸을 뺄 수 없으므로 필터에
                    걸리지 않은 칸은 흐리게 선다. */}
                <PortLayout
                  geometry={
                    unitGeometry.get(selectedEquipment.equipment_id) ??
                    listGeometryOf(unitPorts.map((p) => p.equipment_port_id ?? p.id))
                  }
                  viewOf={(key) => {
                    const port = unitPorts.find((p) => (p.equipment_port_id ?? p.id) === key);
                    return port
                      ? {
                          label: port.label,
                          enabled: portEnabled(port),
                          direction: directionOf(port.direction),
                          offset: port.offset,
                        }
                      : undefined;
                  }}
                  selectedId={null}
                  onSelect={(key) => {
                    const port = unitPorts.find((p) => (p.equipment_port_id ?? p.id) === key);
                    if (port) setSelection({ kind: 'port', id: port.id });
                  }}
                  tailOf={(key) => {
                    const port = unitPorts.find((p) => (p.equipment_port_id ?? p.id) === key);
                    if (!port) return null;
                    return (
                      <Typography variant="caption" color={port.node_id ? 'text.secondary' : 'warning.main'}>
                        {port.node_id ? nodeName(port.node_id) : t('layoutEditor.properties.contactNodeNone')}
                      </Typography>
                    );
                  }}
                  dimOf={(key) => !shown.some((p) => (p.equipment_port_id ?? p.id) === key)}
                  testId="equipment-unit-ports"
                />
              </>
            );
          })()}

          {/* 설비 카드의 「규약」 절은 은퇴했다 (ADR-063 Amendment 1) — 규약의 주인은
              설비 개체의 포트이고, 고치는 곳은 설비 기준정보다. 이 화면에서는 고른
              포트의 속성에 규약 이름과 오버라이드 수가 읽기 행으로 선다. */}

          {selected ? (
            <Button
              variant="outlined"
              color="error"
              size="small"
              startIcon={<DeleteOutlineIcon />}
              disabled={readOnly}
              onClick={handleDelete}
            >
              {t('layoutEditor.properties.delete')}
            </Button>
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
          </>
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
        {measure !== null && (
          <>
            <Typography variant="caption" color="text.disabled">
              ·
            </Typography>
            <Typography variant="caption" color="text.secondary" noWrap>
              {t('layoutEditor.status.measure', { meters: measure.toFixed(2) })}
            </Typography>
          </>
        )}
        <Typography variant="caption" color="text.disabled">
          ·
        </Typography>
        <Typography variant="caption" color="text.secondary" noWrap>
          {selectedZone
            ? t('layoutEditor.status.selection', {
                name: selectedZone.name,
                vertices: selectedZone.polygon.length,
              })
            : selection && selectionName
              ? t('layoutEditor.status.selectionGeneric', {
                  kind: t(`layoutEditor.status.kind.${selection.kind}`),
                  name: selectionName,
                })
              : t('layoutEditor.status.noSelection')}
        </Typography>
      </Stack>
    </Stack>
  );
}

/** 읽기 전용 속성 행 — 시안의 회색 요약 박스 문법. */
function PropertyRow({ label, value }: { label: string; value: string }) {
  return (
    <Stack
      direction="row"
      justifyContent="space-between"
      sx={{ px: 1.25, py: 1, borderRadius: 1, bgcolor: 'action.hover' }}
    >
      <Typography variant="caption" color="text.secondary">
        {label}
      </Typography>
      <Typography variant="body2" fontWeight={600}>
        {value}
      </Typography>
    </Stack>
  );
}

/**
 * 「사용」 한 줄 — 켜져 있으면 스위치만, 꺼지면 「사용 안 함」 글자가 선다(편집기 오버레이
 * 정리 1차: 꺼짐만 말이 필요하다 · 색 단독 금지는 꺼짐 쪽에서 지켜진다). 다섯 객체가 같은
 * 조각을 쓴다. `children` = 줄 안에 덧붙는 설명(포트의 오버라이드 안내).
 */
function UseRow({
  checked,
  disabled,
  onChange,
  children,
}: {
  checked: boolean;
  disabled: boolean;
  onChange: (next: boolean) => void;
  children?: ReactNode;
}) {
  const { t } = useTranslation('solution');
  return (
    <Stack direction="row" alignItems="center" spacing={1} data-testid="use-row">
      <Typography variant="caption" color="text.secondary" sx={{ flex: 1 }}>
        {t('port.use')}
      </Typography>
      {children}
      {!checked && (
        <Typography variant="caption" fontWeight={700} color="text.secondary">
          {t('port.useOff')}
        </Typography>
      )}
      <Switch
        size="small"
        checked={checked}
        disabled={disabled}
        onChange={(event) => onChange(event.target.checked)}
        // `role` 을 함께 적는다 — MUI 7 `Switch` 는 입력 슬롯에 `{ role: 'switch' }` 를 넣는데,
        // `inputProps` 는 그 객체에 통째로 덮이고(이름이 사라진다) `slotProps.input` 은 그 객체를
        // 대체한다(role 이 사라진다). 둘 다 e2e 가 스위치를 못 찾아 드러났다.
        slotProps={{ input: { role: 'switch', 'aria-label': t('port.use') } }}
      />
    </Stack>
  );
}

/**
 * 미터 · 도 입력 한 칸 — 입력하는 동안은 초안 문자열을 들고 Enter · 포커스 이탈 때 한 번
 * 반영한다. 제어 숫자 칸은 「1.」을 치는 순간 점을 지우고, 키마다 되돌리기 이력이 쌓인다.
 * `type="number"` 는 쓰지 않는다(스피너가 좁은 칸의 값을 가린다 — 포트 오프셋 칸과 같은 관용구).
 */
function MeterField({
  label,
  value,
  disabled,
  onCommit,
  testId,
}: {
  label: string;
  value: number;
  disabled: boolean;
  onCommit: (next: number) => void;
  testId?: string;
}) {
  const [draft, setDraft] = useState<string | null>(null);
  const shown = draft ?? String(Math.round(value * 1000) / 1000);
  const commit = () => {
    if (draft === null) return;
    setDraft(null);
    const parsed = Number(draft);
    if (draft.trim() !== '' && Number.isFinite(parsed) && parsed !== value) onCommit(parsed);
  };
  return (
    <TextField
      size="small"
      label={label}
      value={shown}
      disabled={disabled}
      onChange={(event) => setDraft(event.target.value)}
      onBlur={commit}
      onKeyDown={(event) => {
        if (event.key === 'Enter') commit();
        else if (event.key === 'Escape') setDraft(null);
      }}
      slotProps={{ htmlInput: { inputMode: 'decimal', 'data-testid': testId } }}
    />
  );
}
