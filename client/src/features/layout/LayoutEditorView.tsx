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
import { useCallback, useEffect, useMemo, useState } from 'react';
import { Link as RouterLink, useNavigate, useParams } from 'react-router-dom';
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
  Divider,
  IconButton,
  Paper,
  Stack,
  ToggleButton,
  ToggleButtonGroup,
  Tooltip,
  Typography,
} from '@mui/material';
import { Layers as LayersIcon, Lock as LockIcon, LockOpen as LockOpenIcon, PushPin as PushPinIcon, Redo as RedoIcon, Undo as UndoIcon, VisibilityOff as VisibilityOffIcon } from '../../components/icons';
import { useTranslation } from 'react-i18next';
import { fs } from '../../theme/tokens';

import PageGuide from '../../components/layout/PageGuide';
import { usePermission } from '../auth/usePermission';
import { useAppDispatch } from '../../app/hooks';
import { apiClient } from '../../api/client';
import { type components } from '../../api/types';
import { notificationEnqueued } from '../ui/uiSlice';
import LayoutCanvas, {
  type CanvasTool,
  type EditorSelection,
  type PlaceKind,
  type SelectionKind,
} from './LayoutCanvas';
import {
  deleteItemsCommand,
  isIdTaken,
  type LinkEnd,
  linkEndPatch,
  nextItemId,
  nextPortLevel,
  renameCommand,
  shortId,
} from './editorCommands';
import { EquipmentCard, LinkCard, NodeCard, PortCard, ZoneCard } from './editorCards';
import { EDITOR_TOOLS, OVERLAY_LAYER_ICONS, OVERLAY_LAYER_KEYS, type OverlayLayerKey } from './editorTools';
import { formatCoordinate, formatScale } from './mapProjection';
import {
  type OverlayPort,
  type OverlayEquipment,
  type OverlayLink,
  type OverlayNode,
  type OverlayPose,
  type OverlayZone,
  type Vertex,
} from './overlayTypes';
import { portsOf, stageTimeouts } from '../../components/master/equipmentPortList';
import { applyUnitPortChanges, type UnitPortChange, unitPortChanges } from './unitPortWrites';
import { type CellArray, parseCellArray } from '../../components/master/cellArray';
import { useEditorHistory } from './useEditorHistory';
import { useEquipmentTypeNames } from './useEquipmentTypes';
import { useProtocolCatalog } from '../master/useProtocols';
import { useOverlayDocument } from './useOverlayDocument';
import { useSolutionPin } from './useSolutionPin';
import { useMapBackground } from './useMapBackground';

/** 여럿 고르기가 서는 종류 — 포트는 설비 카드의 격자가 따로 고르고, 설비는 하나씩(디자인 4차 M16). */
const MULTI_SELECT_KINDS: SelectionKind[] = ['zone', 'node', 'link'];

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
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const navigate = useNavigate();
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
  const backgroundVersion = background.background?.version.version_no ?? null;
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
  // 링크 카드의 「맵에서 집기」가 기다리는 끝 — 다음 노드 클릭이 그 끝이 된다.
  const [pickEnd, setPickEnd] = useState<LinkEnd | null>(null);
  // 선택이 서면 그 속성이 보여야 한다 — 오버레이 칸으로 넘어간다. Ctrl · ⌘ · Shift + 클릭은 같은
  // 종류(영역 · 노드 · 링크)를 여럿 고른다(디자인 4차 M16) — 이미 든 것을 다시 누르면 뺀다.
  const select = useCallback(
    (next: EditorSelection | null, options?: { additive?: boolean }) => {
      if (pickEnd && next?.kind === 'node' && selection?.kind === 'link' && !selection.ids) {
        const link = history.doc.links.find((l) => l.id === selection.id);
        const other = pickEnd === 'from' ? link?.to : link?.from;
        if (link && next.id !== other && next.id !== link[pickEnd]) {
          history.run({
            kind: 'edit',
            collection: 'links',
            id: link.id,
            before: linkEndPatch(pickEnd, link[pickEnd]),
            after: linkEndPatch(pickEnd, next.id),
          });
        }
        setPickEnd(null);
        return;
      }
      setPickEnd(null);
      if (next) setPanelTab('overlay');
      setSelection((prev) => {
        if (!next) return null;
        if (!options?.additive || !prev || prev.kind !== next.kind || !MULTI_SELECT_KINDS.includes(next.kind)) return next;
        const ids = prev.ids ?? [prev.id];
        const removing = ids.includes(next.id);
        const nextIds = removing ? ids.filter((id) => id !== next.id) : [...ids, next.id];
        if (nextIds.length === 0) return null;
        const id = removing ? nextIds[nextIds.length - 1] : next.id;
        return nextIds.length === 1 ? { kind: next.kind, id } : { kind: next.kind, id, ids: nextIds };
      });
    },
    [history, pickEnd, selection],
  );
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
  // 고른 것 — 같은 종류를 여럿 골랐으면 `ids` 전부, 아니면 주 선택 하나. 문서에서 사라진 것(undo 등)은
  // 빠진다 — 패널만 비우면 되므로 별도 정리 effect 는 없다.
  const selectedItems = useMemo(() => {
    if (!selection) return [];
    const items = doc[`${selection.kind}s`] as { id: string }[];
    return (selection.ids ?? [selection.id]).flatMap((id) => {
      const item = items.find((it) => it.id === id);
      return item ? [item] : [];
    });
  }, [doc, selection]);
  const selected = selectedItems[0] ?? null;
  const selectedZones = selection?.kind === 'zone' ? (selectedItems as OverlayZone[]) : [];
  const selectedNodes = selection?.kind === 'node' ? (selectedItems as OverlayNode[]) : [];
  const selectedLinks = selection?.kind === 'link' ? (selectedItems as OverlayLink[]) : [];
  const selectedPort = selection?.kind === 'port' ? ((selected as OverlayPort | null) ?? null) : null;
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
  const selectedEquipment = selection?.kind === 'equipment' ? ((selected as OverlayEquipment | null) ?? null) : null;
  /** 포트의 소유 설비 이름 — 개체 참조면 개체 이름이 라벨로 실려 온다. */
  const equipmentName = (equipId: string | undefined): string => {
    const equipment = doc.equipments.find((e) => e.id === equipId);
    return equipment ? (equipment.label ?? equipment.type_name ?? equipment.equipment_type) : '—';
  };

  const nodeName = useCallback(
    (nodeId: string) => {
      const node = doc.nodes.find((n) => n.id === nodeId);
      return node?.label || shortId(nodeId);
    },
    [doc.nodes],
  );

  const selectionName = useMemo(() => {
    if (!selection || !selected) return null;
    switch (selection.kind) {
      case 'zone':
        return (selected as OverlayZone).name;
      case 'node':
        return (selected as OverlayNode).label || shortId(selection.id);
      case 'port': {
        const port = selected as OverlayPort;
        const stack = port.level === undefined ? '' : ` · ${port.level}단`;
        return `${port.label || shortId(selection.id)}${stack}`;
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
        id: nextItemId(history.doc, 'zones'),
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
        id: nextItemId(history.doc, 'equipments'),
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
      const itemId = nextItemId(history.doc, 'nodes');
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
        id: nextItemId(history.doc, 'ports'),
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
      const item: OverlayLink = { id: nextItemId(history.doc, 'links'), from, to };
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
    if (!selection) return;
    const command = deleteItemsCommand(history.doc, `${selection.kind}s` as const, selection.ids ?? [selection.id]);
    if (command) history.run(command);
    setSelection(null);
  }, [history, selection]);

  /** 카드 머리의 id 편집 — 참조를 함께 고치고(노드) 선택이 새 id 를 따라간다. 중복은 카드가 먼저 거른다. */
  const renameSelected = useCallback(
    (next: string): boolean => {
      if (!selection || selection.ids) return false;
      const collection = `${selection.kind}s` as const;
      if (isIdTaken(history.doc, collection, next)) return false;
      history.run(renameCommand(history.doc, collection, selection.id, next));
      setSelection({ kind: selection.kind, id: next });
      return true;
    },
    [history, selection],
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

  // 나가기 — 저장하지 않은 변경이 있으면 묻는다(배경 편집기와 같은 셋). 라우터가 data router 가
  // 아니라 `useBlocker` 가 없으므로, 앱 안 링크(메뉴 · 브레드크럼)는 클릭을 먼저 받아 멈춘다.
  const [leaveTo, setLeaveTo] = useState<string | null>(null);
  const requestLeave = (to: string) => {
    if (history.dirty) setLeaveTo(to);
    else void navigate(to);
  };
  useEffect(() => {
    if (!history.dirty) return undefined;
    const warn = (event: BeforeUnloadEvent) => event.preventDefault();
    const onLinkClick = (event: MouseEvent) => {
      if (event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
      const anchor = (event.target as Element | null)?.closest?.('a[href]');
      if (!(anchor instanceof HTMLAnchorElement) || anchor.target === '_blank') return;
      const url = new URL(anchor.href);
      if (url.origin !== window.location.origin || url.pathname === window.location.pathname) return;
      event.preventDefault();
      event.stopPropagation();
      setLeaveTo(`${url.pathname}${url.search}${url.hash}`);
    };
    window.addEventListener('beforeunload', warn);
    document.addEventListener('click', onLinkClick, true);
    return () => {
      window.removeEventListener('beforeunload', warn);
      document.removeEventListener('click', onLinkClick, true);
    };
  }, [history.dirty]);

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
      if (event.key === 'Escape') setPickEnd(null);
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
      {/* 헤더 밴드 — 닫기 · 무엇 위에서 무엇을 편집 중인가 + 저장 상태 */}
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
        <Button
          variant="outlined"
          color="inherit"
          onClick={() => requestLeave(`/solutions/${id}`)}
          data-testid="layout-editor-close"
          sx={{ flex: 'none' }}
        >
          {tc('action.close')}
        </Button>
        <Typography variant="subtitle1" fontWeight={700} noWrap>
          {pin.solutionName || t('layoutEditor.untitled')}
        </Typography>
        {pin.lifecycle && (
          <Chip label={t(`solutions.lifecycle.${pin.lifecycle}`, pin.lifecycle)} />
        )}
        <PageGuide page="layoutEditor" />
        <Divider orientation="vertical" flexItem sx={{ my: 1.5 }} />
        <PushPinIcon sx={{ fontSize: 15, color: 'probe.textFaint' }} />
        {/* 배경은 이름 + 버전 번호로 읽는다(규칙 5) — 핀 해시는 툴팁에. */}
        <Tooltip title={pin.shortHash ? `@${pin.shortHash}` : ''}>
          <Typography variant="body2" color="text.secondary" noWrap data-testid="background-pin">
            {backgroundVersion === null
              ? t('layoutEditor.backgroundPinName', { name: pin.mapName })
              : t('layoutEditor.backgroundPin', { name: pin.mapName, version: backgroundVersion })}
          </Typography>
        </Tooltip>
        <Chip
          variant="outlined"
          label={t('layoutEditor.backgroundReadOnly')}
          sx={{ height: 20, fontSize: fs.tag, flex: 'none' }}
        />
        <Box sx={{ flex: 1 }} />

        {readOnly ? (
          <Stack direction="row" alignItems="center" spacing={0.75} sx={{ minWidth: 0 }} data-testid="layout-editor-locked">
            <LockIcon sx={{ fontSize: 14, color: 'probe.textFaint' }} />
            <Typography variant="caption" color="text.secondary" noWrap>
              {lifecycleLocked
                ? t('layoutEditor.lockedByLifecycle')
                : t('layoutEditor.lockedByPermission')}
            </Typography>
          </Stack>
        ) : (
          <>
            {/* 이동 잠금 — 열 때마다 잠긴다. 새로 놓기와 영역 꼭짓점 편집은 막지 않는다(C 판단 D).
                상태는 자물쇠 모양과 글자가 말한다 — 색은 보조 액션 회색 그대로(규칙 19 · 39). */}
            <Tooltip
              title={
                moveLocked
                  ? t('layoutEditor.moveLock.lockedTip')
                  : t('layoutEditor.moveLock.unlockedTip')
              }
            >
              <Button
                variant="outlined"
                color="inherit"
                startIcon={moveLocked ? <LockIcon fontSize="small" /> : <LockOpenIcon fontSize="small" />}
                aria-pressed={moveLocked}
                data-testid="move-lock"
                onClick={() => setMoveLocked((prev) => !prev)}
                sx={{ whiteSpace: 'nowrap', flex: 'none' }}
              >
                {moveLocked ? t('layoutEditor.moveLock.locked') : t('layoutEditor.moveLock.unlocked')}
              </Button>
            </Tooltip>
            <Typography
              variant="caption"
              fontWeight={600}
              color={history.dirty ? 'warning.main' : 'probe.textFaint'}
              noWrap
              sx={{ flex: 'none' }}
            >
              {history.dirty ? t('layoutEditor.unsaved') : t('layoutEditor.savedState')}
            </Typography>
            <Tooltip title={t('layoutEditor.undo')}>
              <span>
                <IconButton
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
              disabled={!history.dirty || overlay.saving}
              onClick={() => void handleSave()}
              sx={{ flex: 'none' }}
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
        {/* 레이어 레일 56 — 배경(잠금 · 한 아이콘) + 오버레이 5종(글리프 + 개수 · 누르면 표시 전환 · 이름은 툴팁).
            도구는 캔버스 아래 독으로 갔다(디자인 답 6). */}
        <Stack
          alignItems="center"
          spacing={0.75}
          sx={{ flex: 'none', width: 56, py: 1.5, borderRight: 1, borderColor: 'divider', bgcolor: 'background.paper', overflowY: 'auto' }}
          data-testid="editor-layer-rail"
        >
          <Tooltip
            placement="right"
            title={`${t('layoutEditor.layers.background')} — ${t('layoutEditor.layers.drawing')} · ${t('layoutEditor.layers.walls')}`}
          >
            <Box sx={{ position: 'relative', width: 40, height: 40, display: 'flex', alignItems: 'center', justifyContent: 'center', color: 'text.secondary' }}>
              <LayersIcon fontSize="small" />
              <LockIcon sx={{ position: 'absolute', right: 4, bottom: 4, fontSize: 11, color: 'probe.textFaint' }} />
            </Box>
          </Tooltip>
          <Box sx={{ width: 28, borderTop: 1, borderColor: 'divider' }} />
          {OVERLAY_LAYER_KEYS.map((key) => {
            const visible = visibility[key];
            const activeLayer = selection && `${selection.kind}s` === key;
            const Glyph = OVERLAY_LAYER_ICONS[key];
            const name = t(`layoutEditor.layers.${key}`);
            return (
              <Stack key={key} alignItems="center" spacing={0.25}>
                <Tooltip
                  placement="right"
                  title={`${name} ${counts[key]} · ${visible ? t('layoutEditor.layers.shown') : t('layoutEditor.layers.hidden')}`}
                >
                  <IconButton
                    aria-label={t('layoutEditor.layers.toggle', { name })}
                    aria-pressed={visible}
                    onClick={() => setVisibility((prev) => ({ ...prev, [key]: !prev[key] }))}
                    sx={{
                      width: 40,
                      height: 40,
                      border: 1,
                      borderColor: activeLayer ? 'primary.main' : 'divider',
                      bgcolor: visible ? 'probe.bgSelected' : 'transparent',
                      color: visible ? 'primary.main' : 'text.disabled',
                    }}
                  >
                    {visible ? <Glyph fontSize="small" /> : <VisibilityOffIcon fontSize="small" />}
                  </IconButton>
                </Tooltip>
                <Typography
                  variant="caption"
                  fontWeight={700}
                  color={counts[key] > 0 ? 'text.secondary' : 'probe.textFaint'}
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
                <Button color="inherit" onClick={() => void overlay.reload()}>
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
                color: 'probe.textFaint',
                fontWeight: 600,
              }}
            >
              {t(`layoutEditor.hint.${hintKey}`, { name: pin.mapName })}
            </Typography>
          )}

          {/* 도구 독 — 캔버스 아래에 떠 있다(디자인 답 6). 왼쪽 아래 미니맵(168)을 비켜 그 오른쪽 띠의 가운데에 선다 —
              띠는 클릭을 통과시키고 독만 받는다. 조회 도구(선택 · 측정)는 읽기 전용에서도 산다. */}
          <Box
            sx={{
              position: 'absolute',
              bottom: 16,
              left: 196,
              right: 16,
              zIndex: 2,
              display: 'flex',
              justifyContent: 'center',
              pointerEvents: 'none',
            }}
          >
          <Paper
            elevation={3}
            sx={{
              pointerEvents: 'auto',
              display: 'flex',
              alignItems: 'center',
              gap: 0.5,
              p: 0.5,
              borderRadius: 2,
            }}
            data-testid="editor-tool-dock"
          >
            {EDITOR_TOOLS.map((entry, index) => {
              const Icon = entry.icon;
              const groupStart = index > 0 && EDITOR_TOOLS[index - 1].group !== entry.group;
              const viewOnlyTool = entry.id === 'select' || entry.id === 'measure';
              const locked = !entry.available || (readOnly && !viewOnlyTool);
              const active = !locked && entry.id === tool;
              return (
                <Stack key={entry.id} direction="row" alignItems="center" sx={{ gap: 0.5 }}>
                  {groupStart && <Divider orientation="vertical" flexItem sx={{ my: 0.75, mx: 0.25 }} />}
                  <Tooltip
                    title={
                      entry.available
                        ? `${t(`layoutEditor.tools.${entry.id}`)} (${entry.shortcut})`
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
                        aria-label={t(`layoutEditor.tools.${entry.id}`)}
                        disabled={locked}
                        color={active ? 'primary' : 'default'}
                        onClick={() => {
                          if (entry.id === 'delete') handleDelete();
                          else if (entry.id !== 'coordinate') chooseTool(entry.id);
                        }}
                        sx={{
                          width: 36,
                          height: 36,
                          border: 1,
                          borderColor: active ? 'primary.main' : 'transparent',
                          bgcolor: active ? 'probe.bgSelected' : undefined,
                        }}
                      >
                        <Icon fontSize="small" />
                      </IconButton>
                    </span>
                  </Tooltip>
                </Stack>
              );
            })}
          </Paper>
          </Box>
        </Box>

        {/* 속성 패널 — 선택 종류별 형태 */}
        <Stack
          spacing={1.5}
          sx={{
            flex: 'none',
            // 348(디자인 답 6).
            width: 348,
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
            value={panelTab}
            onChange={(_, next: 'place' | 'overlay' | null) => {
              if (next) setPanelTab(next);
            }}
            data-testid="editor-panel-tabs"
          >
            <ToggleButton value="place">{t('layoutEditor.panel.place')}</ToggleButton>
            <ToggleButton value="overlay">{t('layoutEditor.panel.overlay')}</ToggleButton>
          </ToggleButtonGroup>


          {/* 배치 칸 = 기준정보 개체를 고르고 도면을 눌러 놓는다(시안 §6 · 편집기는 개체를
              만들지 않는다 · ADR-062). 순서는 고르기가 먼저다(C 판단 A). */}
          {panelTab === 'place' && (
            <Stack spacing={1} data-testid="equipment-picker" sx={{ flex: 1, minHeight: 0 }}>
              <Typography variant="subtitle2" fontWeight={700}>
                {t('layoutEditor.picker.title')}
              </Typography>
              {/* 지금 이 순간의 사유만 — 고른 개체가 있을 때 「어디를 누르나」. 방법 설명은 「?」 안내로(규칙 3 · 4). */}
              {!readOnly && pickedUnit && (
                <Typography
                  variant="caption"
                  fontWeight={600}
                  color="primary.main"
                  data-testid="equipment-picker-status"
                >
                  {t('layoutEditor.picker.placing', { name: pickedUnit.name })}
                </Typography>
              )}
              {units === null ? (
                <Typography variant="caption" color="probe.textFaint">
                  {t('layoutEditor.picker.loading')}
                </Typography>
              ) : units.length === 0 ? (
                <Typography variant="caption" color="probe.textFaint">
                  {t('layoutEditor.picker.empty')}
                </Typography>
              ) : (
                <Stack spacing={0.5} sx={{ flex: 1, minHeight: 0, overflowY: 'auto' }}>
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
                            {/* 고른 것만 primary(규칙 39) — 나머지는 회색 외곽선. */}
                            <Button
                              fullWidth
                              variant={picked ? 'contained' : 'outlined'}
                              color={picked ? 'primary' : 'inherit'}
                              disableElevation
                              disabled={readOnly || placedHere}
                              aria-pressed={picked}
                              onClick={() => pickUnit(unit)}
                              data-testid="equipment-picker-row"
                              sx={{
                                justifyContent: 'space-between',
                                opacity: placedHere ? 0.55 : 1,
                                ...(picked ? {} : { borderColor: 'divider' }),
                              }}
                            >
                              {/* 이름이 길면 배지를 덮지 않고 줄임표로 끝난다 — 배지는 제 폭을 지킨다. */}
                              <Stack alignItems="flex-start" sx={{ minWidth: 0, flex: 1, overflow: 'hidden', textAlign: 'left' }}>
                                <Typography variant="body2" fontWeight={700} noWrap sx={{ maxWidth: '100%' }}>
                                  {unit.name}
                                </Typography>
                                <Typography variant="caption" color={picked ? 'inherit' : 'probe.textFaint'} noWrap sx={{ maxWidth: '100%' }}>
                                  {unit.type_is_system
                                    ? t('layoutEditor.properties.instanceGeneric')
                                    : unit.type_name}
                                  {' · '}
                                  {unit.equipment_type}
                                </Typography>
                              </Stack>
                              <Chip
                                label={badge}
                                color={placedHere ? 'default' : elsewhere.length > 0 ? 'warning' : 'success'}
                                variant={picked ? 'filled' : 'outlined'}
                                sx={{ height: 20, fontSize: fs.badge, flex: 'none', ml: 1 }}
                              />
                            </Button>
                          </span>
                        </Tooltip>
                      );
                    })}
                </Stack>
              )}
              {moveLocked && !readOnly && (
                <Stack direction="row" alignItems="center" spacing={0.5} sx={{ color: 'text.secondary', flex: 'none' }}>
                  <LockIcon sx={{ fontSize: 13 }} />
                  <Typography variant="caption" color="inherit">
                    {t('layoutEditor.moveLock.placeHint')}
                  </Typography>
                </Stack>
              )}
              <Button
                component={RouterLink}
                to="/master/equipments"
                variant="text"
                sx={{ alignSelf: 'flex-start', flex: 'none' }}
              >
                {t('layoutEditor.picker.register')}
              </Button>
            </Stack>
          )}

          {panelTab === 'overlay' && (
          <>
          <Typography variant="overline" color="probe.textFaint">
            {t('layoutEditor.properties.title')}
          </Typography>

          {/* 다섯 카드가 한 틀이다(디자인 4차 M16) — 조각은 `editorCards`. 같은 종류를 여럿 고르면 같은
              카드가 공통 값만 든다. */}
          {selectedNodes.length > 0 && (
            <NodeCard
              nodes={selectedNodes}
              doc={doc}
              readOnly={readOnly}
              run={history.run}
              onRename={renameSelected}
              idTaken={(candidate) => isIdTaken(doc, 'nodes', candidate)}
              onDelete={handleDelete}
              onSelectPort={(portId) => select({ kind: 'port', id: portId })}
            />
          )}
          {selectedLinks.length > 0 && (
            <LinkCard
              links={selectedLinks}
              doc={doc}
              nodeName={nodeName}
              readOnly={readOnly}
              run={history.run}
              onRename={renameSelected}
              idTaken={(candidate) => isIdTaken(doc, 'links', candidate)}
              onDelete={handleDelete}
              pickEnd={pickEnd}
              onPickEnd={setPickEnd}
            />
          )}
          {selectedZones.length > 0 && (
            <ZoneCard
              zones={selectedZones}
              readOnly={readOnly}
              run={history.run}
              onRename={renameSelected}
              idTaken={(candidate) => isIdTaken(doc, 'zones', candidate)}
              onDelete={handleDelete}
            />
          )}
          {selectedPort && (
            <PortCard
              port={selectedPort}
              doc={doc}
              readOnly={readOnly}
              run={history.run}
              nodeName={nodeName}
              equipmentName={equipmentName}
              ownerMedium={portOwnerMedium(selectedPort)}
              protocolText={portProtocolText(selectedPort)}
              timeoutRows={portTimeoutRows(selectedPort)}
              onDelete={handleDelete}
            />
          )}
          {selectedEquipment && (
            <EquipmentCard
              equipment={selectedEquipment}
              doc={doc}
              readOnly={readOnly}
              run={history.run}
              equipmentTypes={equipmentTypes}
              unitGeometry={unitGeometry}
              portFilter={portFilter}
              onPortFilter={setPortFilter}
              nodeName={nodeName}
              onSelectPort={(portId) => select({ kind: 'port', id: portId })}
              onDelete={handleDelete}
            />
          )}

          {!selected && (
            <Stack
              alignItems="center"
              spacing={1.25}
              sx={{ py: 4.5, px: 2, border: 1, borderStyle: 'dashed', borderColor: 'divider', borderRadius: 1 }}
            >
              <LayersIcon sx={{ color: 'probe.textFaint' }} />
              <Typography variant="caption" color="probe.textFaint" textAlign="center">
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
        <Typography variant="caption" color="probe.textFaint">
          ·
        </Typography>
        <Typography variant="caption" color="text.secondary" noWrap>
          {t('layoutEditor.status.zoom', { scale: formatScale(resolution) })}
        </Typography>
        {measure !== null && (
          <>
            <Typography variant="caption" color="probe.textFaint">
              ·
            </Typography>
            <Typography variant="caption" color="text.secondary" noWrap>
              {t('layoutEditor.status.measure', { meters: measure.toFixed(2) })}
            </Typography>
          </>
        )}
        <Typography variant="caption" color="probe.textFaint">
          ·
        </Typography>
        <Typography variant="caption" color="text.secondary" noWrap>
          {selectedZones.length === 1
            ? t('layoutEditor.status.selection', {
                name: selectedZones[0].name,
                vertices: selectedZones[0].polygon.length,
              })
            : selection && selectedItems.length > 1
              ? t('layoutEditor.status.selectionMulti', {
                  kind: t(`layoutEditor.status.kind.${selection.kind}`),
                  count: selectedItems.length,
                })
            : selection && selectionName
              ? t('layoutEditor.status.selectionGeneric', {
                  kind: t(`layoutEditor.status.kind.${selection.kind}`),
                  name: selectionName,
                })
              : t('layoutEditor.status.noSelection')}
        </Typography>
      </Stack>

      <Dialog open={leaveTo !== null} onClose={() => setLeaveTo(null)} maxWidth="xs" fullWidth>
        <DialogTitle sx={{ pb: 0.5 }}>{t('layoutEditor.leaveDialog.title')}</DialogTitle>
        <DialogContent>
          <Typography variant="body2">{t('layoutEditor.leaveDialog.message')}</Typography>
        </DialogContent>
        <DialogActions sx={{ px: 3, pb: 2 }}>
          <Button variant="outlined" color="inherit" onClick={() => setLeaveTo(null)}>
            {tc('action.cancel')}
          </Button>
          <Button
            variant="contained"
            color="error"
            data-testid="layout-editor-discard"
            onClick={() => {
              const to = leaveTo;
              setLeaveTo(null);
              if (to) void navigate(to);
            }}
          >
            {t('layoutEditor.leaveDialog.discard')}
          </Button>
        </DialogActions>
      </Dialog>
    </Stack>
  );
}
