/**
 * Layout editor (ADR-020, ADR-023).
 *
 * A layout is a composition, not an aggregate: this screen edits the solution-owned overlay on top
 * of the background the solution pins (global master data, immutable), not a blank canvas. The
 * background itself is never changed here; importing belongs to master data backgrounds.
 *
 * The overlay holds five kinds: zones, nodes, links, ports and equipment. Only the coordinate
 * system tool (`C`) is locked, because the CRS belongs to the background version.
 */
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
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
import { Close as CloseIcon, Layers as LayersIcon, Lock as LockIcon, LockOpen as LockOpenIcon, OpenWith as OpenWithIcon, PushPin as PushPinIcon, Redo as RedoIcon, Undo as UndoIcon, Visibility as VisibilityIcon, VisibilityOff as VisibilityOffIcon } from '../../components/icons';
import { useTranslation } from 'react-i18next';
import { fs } from '../../theme/tokens';
import { equipmentTypeName, systemName } from '../../lib/systemNames';

import PageGuide from '../../components/layout/PageGuide';
import { createLiveValue, type LiveValue, useLiveValue } from '../../hooks/liveValue';
import { useUnsavedBackGuard } from '../../hooks/useUnsavedBackGuard';
import { usePermission } from '../auth/usePermission';
import { useAppDispatch } from '../../app/hooks';
import { apiClient } from '../../api/client';
import { fetchAllPages } from '../../api/pages';
import { type components } from '../../api/types';
import type { EveryField } from '../../api/everyField';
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
import { EquipmentCard, LayoutCard, LinkCard, NodeCard, PortCard, ZoneCard } from './editorCards';
import { EDITOR_TOOLS, isViewTool, OVERLAY_LAYER_KEYS, type OverlayLayerKey } from './editorTools';
import { MAP_INSET } from './mapChrome';
import { ALIGN_HOWS, ALIGN_ICONS, alignNodesCommand } from './nodeAlignment';
import { centreOf, moveItemsCommand, nudgeOf, transformCommand } from './nodeMoves';
import TransformDialog from './TransformDialog';
import { formatCoordinate, formatScale } from './mapProjection';
import {
  type OverlayPort,
  type OverlayEquipment,
  type OverlayLink,
  type OverlayNode,
  type OverlayPose,
  type OverlayTrajectory,
  type OverlayZone,
  type Vertex,
} from './overlayTypes';
import { portsOf, stageTimeouts } from '../../components/master/equipmentPortList';
import { applyUnitPortChanges, type UnitPortChange, unitPortChanges } from './unitPortWrites';
import { type CellArray, parseCellArray } from '../../components/master/cellArray';
import { shapeCommand } from './curveTools';
import { useEditorHistory } from './useEditorHistory';
import { useEquipmentTypeNames } from './useEquipmentTypes';
import { useProtocolCatalog } from '../master/useProtocols';
import { useOverlayDocument } from './useOverlayDocument';
import { useSolutionPin } from './useSolutionPin';
import { useMapBackground } from './useMapBackground';
import LifecycleChip from '../solution/LifecycleChip';

/**
 * Kinds that support multi-select. Ports are picked through the equipment card's grid, and
 * equipment one at a time.
 */
const MULTI_SELECT_KINDS: SelectionKind[] = ['zone', 'node', 'link'];

/** Arrow presses closer together than this, on the same picked items, are one undo step. */
const NUDGE_BURST_MS = 1000;

/** Master data equipment instance; the editor only picks and places these (ADR-062). */
type EquipmentUnit = components['schemas']['Equipment'];
type EquipmentTypeRow = components['schemas']['EquipmentType'];
interface EquipmentPlacement {
  solution_id: string;
  solution_name: string;
  map_id: string;
  lifecycle: string;
}
/**
 * `Equipment.placements`, the placement list the server view fills in. Empty when the shape does
 * not match.
 */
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

/** The status bar's pointer coordinate, the one part of the view re-rendered as the pointer moves. */
function PointerReadout({ pointer }: { pointer: LiveValue<number[] | undefined> }) {
  return <>{formatCoordinate(useLiveValue(pointer))}</>;
}

const ALL_VISIBLE: Record<OverlayLayerKey, boolean> = {
  zones: true,
  links: true,
  nodes: true,
  ports: true,
  equipments: true,
};

/** Shortcut key → tool. */
const TOOL_SHORTCUTS: Record<string, CanvasTool> = {
  v: 'select',
  z: 'zone',
  n: 'node',
  l: 'link',
  p: 'port',
  e: 'equipment',
  m: 'measure',
};

/** `leaveTo` value for the browser's Back: there is no path, the guard knows where Back goes. */
const LEAVE_BACK = 'back';

export default function LayoutEditorView() {
  const { id } = useParams<{ id: string }>();
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const navigate = useNavigate();
  const canWrite = usePermission('solution:write');

  const overlay = useOverlayDocument(id);
  const pin = useSolutionPin(id);
  // Protocol choices for port cards: standard templates + this solution's organization (ADR-063).
  const protocolCatalog = useProtocolCatalog(pin.organizationId);
  const background = useMapBackground(pin.mapId, pin.mapVersionId);
  // The background tile descriptor needs a stable identity. As an inline object literal it would be
  // new on every render of this view, rerunning the canvas tile effect (`[backgroundTiles, extent]`),
  // whose `setSource(null)` → `setSource(...)` makes tiles vanish and reappear (flicker while moving).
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
  // Same reason: the canvas syncs these labels into a ref in an effect keyed on them.
  const minimapLabels = useMemo(
    () => ({ tip: tc('minimap.tip'), collapse: tc('minimap.collapse'), expand: tc('minimap.expand') }),
    [tc],
  );
  const backgroundVersion = background.background?.version.version_no ?? null;
  const backgroundHash = background.background?.version.content_hash.slice(0, 8) ?? '';
  const history = useEditorHistory();
  const { reset } = history;
  const equipmentTypes = useEquipmentTypeNames();

  const [tool, setTool] = useState<CanvasTool>('select');
  const [selection, setSelection] = useState<EditorSelection | null>(null);
  const [visibility, setVisibility] = useState(ALL_VISIBLE);
  const [measure, setMeasure] = useState<number | null>(null);
  const [pointer] = useState(() => createLiveValue<number[] | undefined>(undefined));
  const [resolution, setResolution] = useState<number | undefined>(undefined);

  // Right panel tabs: place (first on open; pick an instance and place it on the plan) and overlay
  // (properties of the selected item). Selecting something on the plan switches to overlay.
  const [panelTab, setPanelTab] = useState<'place' | 'overlay'>('place');
  // Instance picked in the place tab; the next click on the plan places it. The editor never creates
  // instances.
  const [pickedUnit, setPickedUnit] = useState<EquipmentUnit | null>(null);
  // Move lock: locked every time the editor opens (not remembered). Placing is not blocked.
  const [moveLocked, setMoveLocked] = useState(true);
  // The arrow-key burst under way: its merge key, the picked ids it moves and its last press.
  const nudgeBurstRef = useRef<{ key: string; ids: string; at: number } | null>(null);
  // The shift-and-turn dialog of the tool dock.
  const [transformOpen, setTransformOpen] = useState(false);
  // Port row filter in the equipment card: all, or ports without a contact node.
  const [portFilter, setPortFilter] = useState<'all' | 'noContact'>('all');
  // null = not loaded yet · [] = none, or the request failed for the reason in `unitsError`.
  const [units, setUnits] = useState<EquipmentUnit[] | null>(null);
  const [unitsError, setUnitsError] = useState<string | null>(null);
  // Single place to switch tools: the equipment tool opens the place tab, and any other tool drops
  // the picked instance.
  const chooseTool = useCallback((next: CanvasTool) => {
    setTool(next);
    if (next === 'equipment') {
      setSelection(null);
      setPanelTab('place');
    } else {
      setPickedUnit(null);
    }
  }, []);
  // Link end waiting for the link card's pick-from-map; the next node click becomes that end.
  const [pickEnd, setPickEnd] = useState<LinkEnd | null>(null);
  // A new selection must show its properties, so the panel switches to the overlay tab. Ctrl, ⌘ or
  // Shift + click picks several of the same kind (zone, node, link); clicking one already held
  // removes it.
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
  // Reload whenever the place tab opens: placements in other solutions may have changed meanwhile.
  useEffect(() => {
    if (panelTab !== 'place') return;
    let alive = true;
    void fetchAllPages<EquipmentUnit>('/equipments', { sort: 'name:asc' })
      .then((rows) => {
        if (!alive) return;
        setUnits(rows);
        setUnitsError(null);
      })
      .catch((err: unknown) => {
        if (!alive) return;
        setUnits([]);
        setUnitsError(err instanceof Error ? err.message : String(err));
      });
    return () => {
      alive = false;
    };
  }, [panelTab]);
  // Instance → its type's port array, so unit ports are drawn with the type's geometry (grid or row
  // list). Overlay equipment holds only the instance id, so the type is found through the instance
  // list.
  const [unitGeometry, setUnitGeometry] = useState<Map<string, CellArray>>(() => new Map());
  useEffect(() => {
    let alive = true;
    void Promise.all([
      fetchAllPages<EquipmentTypeRow>('/equipment-types'),
      fetchAllPages<EquipmentUnit>('/equipments'),
    ])
      .then(([types, unitRows]) => {
        if (!alive) return;
        const byType = new Map(types.map((ty) => [ty.id, parseCellArray(ty.ports)]));
        setUnitGeometry(
          new Map(
            unitRows.flatMap((unit) => {
              const geometry = byType.get(unit.type_id);
              return geometry ? [[unit.id, geometry] as const] : [];
            }),
          ),
        );
      })
      .catch(() => {
        /* Without the geometry, ports are drawn as a row list in key order. */
      });
    return () => {
      alive = false;
    };
  }, []);
  // Esc drops the picked instance. The canvas's Esc only stops drawing, so the equipment tool is
  // released here.
  useEffect(() => {
    if (tool !== 'equipment') return undefined;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') chooseTool('select');
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [tool, chooseTool]);

  // When a server version arrives (again), clear history and continue editing on top of it.
  useEffect(() => {
    if (!overlay.loading) reset(overlay.doc);
  }, [overlay.loading, overlay.doc, reset]);

  // A live or retired solution refuses edits, so it opens read-only (ADR-020).
  const lifecycleLocked = pin.lifecycle !== null && pin.lifecycle !== 'draft';
  const readOnly = !canWrite || lifecycleLocked;
  const shownTab = readOnly ? 'overlay' : panelTab;
  const dockTools = canWrite ? EDITOR_TOOLS : EDITOR_TOOLS.filter((entry) => isViewTool(entry.id));

  const doc = history.doc;
  // Selected items: every `ids` entry for a multi-selection, else the primary one. Items gone from
  // the document (after undo, etc.) drop out; the panel just empties, so no cleanup effect is
  // needed.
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
   * Medium of the protocol this port uses: the catalog first, else the value derived on GET. Only RF
   * uses a comm id. The protocol belongs to the instance port; the placement only reads it
   * (ADR-063).
   */
  const portOwnerMedium = (port: OverlayPort): string | undefined => {
    const dc = port.direct_comm;
    if (!dc) return undefined;
    return protocolCatalog.protocols.find((p) => p.id === dc.protocol_id)?.medium ?? dc.protocol_medium;
  };
  /**
   * Protocol name shown for a reference port: from the catalog, else the value derived on GET, else
   * a short id.
   */
  const portProtocolText = (port: OverlayPort): string => {
    const dc = port.direct_comm;
    if (!dc) return t('port.protocolNone');
    const known = protocolCatalog.protocols.find((p) => p.id === dc.protocol_id);
    if (known) return systemName(t, known.name, known.is_system);
    return dc.protocol_name ? systemName(t, dc.protocol_name, dc.protocol_is_system) : dc.protocol_id.slice(0, 8);
  };
  /**
   * Timeout per protocol stage, with this port's override where set; the card lists only the
   * overridden stages.
   */
  const portTimeoutRows = (port: OverlayPort) => {
    const dc = port.direct_comm;
    if (!dc) return [];
    const protocol = protocolCatalog.protocols.find((p) => p.id === dc.protocol_id);
    return stageTimeouts(protocol?.body.stages ?? [], dc.timeout_overrides);
  };
  const selectedEquipment = selection?.kind === 'equipment' ? ((selected as OverlayEquipment | null) ?? null) : null;
  /**
   * Name of a port's owning equipment; for an instance reference the instance name arrives as the
   * label.
   */
  const equipmentName = (equipId: string | undefined): string => {
    const equipment = doc.equipments.find((e) => e.id === equipId);
    return equipment ? (equipment.label ?? equipmentTypeName(t, equipment)) : '—';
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
        const stack =
          port.level === undefined
            ? ''
            : ` · ${t('layoutEditor.properties.levelLabel', { level: port.level })}`;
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
  }, [selection, selected, nodeName, t]);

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

  // A curved link bent by a control point on the map; its reverse twin takes the same shape.
  const handleReshapeCurve = useCallback(
    (linkId: string, trajectory: OverlayTrajectory) => {
      const link = history.doc.links.find((l) => l.id === linkId);
      if (!link) return;
      const result = shapeCommand(history.doc, link, trajectory);
      if (result.ok) history.run(result.command);
    },
    [history],
  );

  const handleReshapeZone = useCallback(
    (zoneId: string, polygon: Vertex[]) => {
      const before = history.doc.zones.find((z) => z.id === zoneId)?.polygon;
      if (!before) return;
      // OL has already updated the feature; a rebuild would cut the drag interaction.
      history.run(
        { kind: 'reshape-zone', id: zoneId, before, after: polygon },
        { canvasAlreadyUpdated: true },
      );
    },
    [history],
  );

  /**
   * Places the picked instance where the plan was clicked: one placement and the instance's ports
   * appear together.
   */
  const placeUnit = useCallback(
    (unit: EquipmentUnit, pose: OverlayPose) => {
      const item: OverlayEquipment = {
        id: nextItemId(history.doc, 'equipments'),
        equipment_id: unit.id,
        // Derived values are a display snapshot: stripped from the saved envelope and refilled by GET.
        label: unit.name,
        equipment_type: unit.equipment_type,
        pose,
        type_name: unit.type_name,
        manufacturer_id: unit.manufacturer_id ?? null,
        type_is_system: unit.type_is_system,
      };
      // Placing brings the instance's ports along (ADR-066), without contact nodes. The instance values
      // (label, level, comm id, protocol, enabled) are a display snapshot stripped from the saved
      // envelope. Enabled is carried as `equipment_enabled`: carried as `enabled` it would become this
      // placement's override and freeze the instance value.
      const ports: OverlayPort[] = (unit.ports ?? []).map((port) => ({
        id: `${item.id}-${port.id}`,
        equip_id: item.id,
        equipment_port_id: port.id,
        ...(port.label ? { label: port.label } : {}),
        ...(typeof port.level === 'number' ? { level: port.level } : {}),
        ...(port.comm_id ? { comm_id: port.comm_id } : {}),
        ...(port.direction ? { direction: port.direction as OverlayPort['direction'] } : {}),
        ...(port.contact_offset ? { contact_offset: port.contact_offset } : {}),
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

  // Point placement. Nodes keep the tool (placing in a row is the default). Equipment is placed only
  // when an instance was picked in the place tab (pick first, then click the plan); a click before
  // picking creates nothing.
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

  /**
   * A place tab row: picking it arms the equipment tool so the next plan click places it. Clicking
   * the same row again drops it.
   */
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
   * Adds a port: stacks one level on a contact node, not at a coordinate.
   *
   * The tool stays active like other point tools, so clicking the same node repeatedly stacks a
   * multi-level rack one level at a time.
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
      // OL has already moved the point. Attached link lines derive from the document and follow at once.
      history.run(
        { kind: 'move', collection: kind === 'node' ? 'nodes' : 'equipments', id: itemId, before, after },
        { canvasAlreadyUpdated: true },
      );
    },
    [history],
  );

  // Several picked items dragged together: OL has moved them already, so the history only records it.
  const handleMoveMany = useCallback(
    (kind: PlaceKind, ids: string[], dx: number, dy: number) => {
      const command = moveItemsCommand(history.doc, kind === 'node' ? 'nodes' : 'equipments', ids, dx, dy);
      if (command) history.run(command, { canvasAlreadyUpdated: true });
    },
    [history],
  );

  // A box drawn with Shift adds the nodes inside it to the picked nodes, or picks them afresh when
  // something else was picked. The node last in the box becomes the one the card names.
  const selectMany = useCallback((kind: SelectionKind, ids: string[]) => {
    setPickEnd(null);
    setPanelTab('overlay');
    setSelection((prev) => {
      const kept = prev && prev.kind === kind ? (prev.ids ?? [prev.id]) : [];
      const all = [...kept, ...ids.filter((id) => !kept.includes(id))];
      const id = all[all.length - 1];
      return all.length === 1 ? { kind, id } : { kind, id, ids: all };
    });
  }, []);

  const handleDelete = useCallback(() => {
    if (!selection) return;
    const command = deleteItemsCommand(history.doc, `${selection.kind}s` as const, selection.ids ?? [selection.id]);
    if (command) history.run(command);
    setSelection(null);
  }, [history, selection]);

  /**
   * Id edit in the card header: references are updated too (for nodes) and the selection follows
   * the new id. The card rejects duplicates first.
   */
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

  // Instance values edited in the editor (offset, comm id) are written to the instances first. The
  // overlay save strips instance-derived keys, so without this step the values are silently lost.
  // The two writes are not atomic: when an instance write fails, the overlay is not saved either and
  // the failure is reported.
  const writeUnitPorts = useCallback(
    async (changes: UnitPortChange[]): Promise<boolean> => {
      const byUnit = new Map<string, UnitPortChange[]>();
      for (const change of changes) byUnit.set(change.unitId, [...(byUnit.get(change.unitId) ?? []), change]);
      try {
        for (const [unitId, list] of byUnit) {
          const { data, etag } = await apiClient.getWithMeta<EquipmentUnit>(`/equipments/${unitId}`);
          const ports = applyUnitPortChanges(portsOf(data.ports), list);
          if (!ports) continue;
          const body: EveryField<components['schemas']['UpsertEquipment']> = {
            name: data.name,
            type_id: data.type_id,
            properties: data.properties,
            capabilities: data.capabilities,
            organization_id: data.organization_id ?? null,
            ports,
          };
          await apiClient.put<EquipmentUnit>(
            `/equipments/${unitId}`,
            body,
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
    } else if (typeof outcome === 'object') {
      dispatch(notificationEnqueued(t('layoutEditor.saveFailed', { detail: outcome.failed }), 'error'));
    }
  }, [writeUnitPorts, overlay, history.doc, reset, dispatch, t]);

  // Leaving asks first when there are unsaved changes. The router is not a data router, so
  // `useBlocker` is unavailable: in-app links inside the editor are intercepted on click in the
  // capture phase, and the browser's Back goes through `useUnsavedBackGuard`. `leaveTo` is the
  // path the user was going to, or `'back'` when it was Back.
  const [leaveTo, setLeaveTo] = useState<string | null>(null);
  const backGuard = useUnsavedBackGuard(history.dirty, () => setLeaveTo(LEAVE_BACK));
  const requestLeave = (to: string) => {
    if (history.dirty) setLeaveTo(to);
    else void navigate(to, backGuard.exitOptions());
  };
  const stayInEditor = () => {
    if (leaveTo === LEAVE_BACK) backGuard.stay();
    setLeaveTo(null);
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

  // Keyboard: tool shortcuts, delete, undo and redo. A dialog, menu or list that has the focus owns
  // its keys: an arrow pressed on a dialog's button must not nudge the layout behind it.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      if (target && ['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName)) return;
      if (target?.closest?.('[role="dialog"], [role="menu"], [role="listbox"]')) return;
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
      // Measure and select are inspection tools, usable in read-only mode too.
      if (key === 'v' || key === 'm') {
        chooseTool(TOOL_SHORTCUTS[key]);
        return;
      }
      if (readOnly) return;
      // Arrow keys nudge the picked nodes (or piece of equipment): a centimetre, ten with Shift. One
      // burst of presses is one undo step. With move lock on, the first press of a burst says why
      // nothing moves.
      const nudge = nudgeOf(event.key, event.shiftKey);
      if (nudge && selection && (selection.kind === 'node' || selection.kind === 'equipment')) {
        event.preventDefault();
        const ids = selection.ids ?? [selection.id];
        const now = performance.now();
        const burst = nudgeBurstRef.current;
        const same = burst !== null && now - burst.at < NUDGE_BURST_MS && burst.ids === ids.join(',');
        const merge = same ? burst.key : `nudge-${now}`;
        nudgeBurstRef.current = { key: merge, ids: ids.join(','), at: now };
        if (moveLocked) {
          if (!same) dispatch(notificationEnqueued(t('layoutEditor.moveLock.placeHint'), 'info'));
          return;
        }
        const collection = selection.kind === 'node' ? 'nodes' : 'equipments';
        const command = moveItemsCommand(history.doc, collection, ids, nudge.dx, nudge.dy);
        if (command) history.run(command, { merge });
        return;
      }
      if (event.key === 'Delete') handleDelete();
      const shortcutTool = TOOL_SHORTCUTS[key];
      if (shortcutTool) chooseTool(shortcutTool);
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [history, handleDelete, readOnly, chooseTool, selection, moveLocked, dispatch, t]);

  if (!id) return null;

  const counts: Record<OverlayLayerKey, number> = {
    zones: doc.zones.length,
    links: doc.links.length,
    nodes: doc.nodes.length,
    ports: doc.ports.length,
    equipments: doc.equipments.length,
  };

  // The select tool has nothing to say: the hint is only the steps of a drawing tool in use.
  const hintKey =
    tool === 'zone'
      ? 'drawing'
      : tool === 'select'
        ? null
        : tool; // node, link, port, equipment and measure use the tool name as the hint key.

  return (
    <Stack sx={{ height: '100%', minHeight: 0 }}>
      {/* Header band: close, what is being edited on top of what, and save state */}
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
        <Typography variant="subtitle1" component="h1" fontWeight={700} noWrap>
          {pin.solutionName || t('layoutEditor.untitled')}
        </Typography>
        {pin.lifecycle && (
          <LifecycleChip lifecycle={pin.lifecycle} />
        )}
        <PageGuide page="layoutEditor" />
        <Divider orientation="vertical" flexItem sx={{ my: 1.5 }} />
        <PushPinIcon sx={{ fontSize: 15, color: 'probe.textFaint' }} />
        {/*
         * The background reads as name + version number. That it is fixed here, and where it is changed,
         * is a description and goes in the tooltip with the version's short content hash: a "read-only"
         * word beside the pin read as if the whole editor were locked.
         */}
        <Tooltip
          title={
            <>
              {t('layoutEditor.backgroundPinTip')}
              {backgroundHash && (
                <Box component="span" sx={{ display: 'block', mt: 0.5 }}>
                  @{backgroundHash}
                </Box>
              )}
            </>
          }
        >
          <Typography variant="body2" color="text.secondary" noWrap data-testid="background-pin">
            {backgroundVersion === null
              ? t('layoutEditor.backgroundPinName', { name: pin.mapName })
              : t('layoutEditor.backgroundPin', { name: pin.mapName, version: backgroundVersion })}
          </Typography>
        </Tooltip>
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
            {/*
             * Move lock: locked on every open. Placing and zone vertex editing are not blocked. The state is
             * told by the lock icon and text; the colour stays the secondary action grey.
             */}
            <Tooltip
              describeChild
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

      <Stack direction="row" sx={{ flex: 1, minHeight: 0, position: 'relative' }}>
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
              // Site extent and base tiles come from the published background version (ADR-028). Before import
              // neither exists, and the canvas falls back to the default extent and placeholder.
              extent={background.background?.extent}
              backgroundTiles={backgroundTiles}
              // Design-time disabled objects show on the map too (ADR-068). The editor passes no `enabledOf`,
              // so the design value is the answer; only the fleet view adds the live layer, with the same
              // shapes.
              offLabel={t('layoutEditor.properties.disabledTag')}
              minimapLabels={minimapLabels}
              onSelect={select}
              onDrawZone={handleDrawZone}
              onReshapeZone={handleReshapeZone}
              onReshapeCurve={handleReshapeCurve}
              onPlace={handlePlace}
              onMove={handleMove}
              onSelectMany={selectMany}
              onMoveMany={handleMoveMany}
              onLink={handleLink}
              onAddPort={handleAddPort}
              onMeasure={setMeasure}
              onPointerMove={pointer.set}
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

          {!overlay.loading && !overlay.conflict && hintKey && (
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
              {t(`layoutEditor.hint.${hintKey}`)}
            </Typography>
          )}

          {/*
           * Tool dock floating below the canvas. It stays clear of the bottom-left minimap (168) and centres
           * in the strip to its right; the strip lets clicks through and only the dock takes them.
           * Inspection tools (select, measure) stay live in read-only mode. Without write permission the
           * editing tools are not shown at all; on a solution past draft they stay visible but disabled,
           * and the tooltip says why.
           */}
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
            {dockTools.map((entry, index) => {
              const Icon = entry.icon;
              const groupStart = index > 0 && dockTools[index - 1].group !== entry.group;
              const locked = readOnly && !isViewTool(entry.id);
              const active = !locked && entry.id === tool;
              const name = t(`layoutEditor.tools.${entry.id}`);
              return (
                <Stack key={entry.id} direction="row" alignItems="center" sx={{ gap: 0.5 }}>
                  {groupStart && <Divider orientation="vertical" flexItem sx={{ my: 0.75, mx: 0.25 }} />}
                  <Tooltip
                    title={
                      locked ? (
                        <>
                          {name}
                          <Box component="span" sx={{ display: 'block', mt: 0.5 }}>
                            {t('layoutEditor.lockedByLifecycle')}
                          </Box>
                        </>
                      ) : (
                        `${name} (${entry.shortcut})`
                      )
                    }
                  >
                    <span>
                      <IconButton
                        aria-label={name}
                        // Delete is a one-shot action; the others are tools that stay on.
                        aria-pressed={entry.id === 'delete' ? undefined : active}
                        disabled={locked}
                        color={active ? 'primary' : 'default'}
                        onClick={() => {
                          if (entry.id === 'delete') handleDelete();
                          else chooseTool(entry.id);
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
            {/*
             * Aligning picked nodes is the edit made most on site, so it sits in the dock while two or
             * more nodes are picked, besides the node card's align row; both run the same command.
             */}
            {!readOnly && selectedNodes.length >= 2 && (
              <Stack direction="row" alignItems="center" sx={{ gap: 0.5 }} data-testid="editor-dock-align">
                <Divider orientation="vertical" flexItem sx={{ my: 0.75, mx: 0.25 }} />
                {ALIGN_HOWS.map((how) => {
                  const Icon = ALIGN_ICONS[how];
                  const name = t(`layoutEditor.properties.alignHow.${how}`);
                  return (
                    <Tooltip key={how} title={name}>
                      <IconButton
                        aria-label={name}
                        data-dock-align={how}
                        onClick={() => {
                          const command = alignNodesCommand(selectedNodes, how);
                          if (command) history.run(command);
                        }}
                        sx={{ width: 36, height: 36 }}
                      >
                        <Icon fontSize="small" />
                      </IconButton>
                    </Tooltip>
                  );
                })}
              </Stack>
            )}
            {/* Shifting and turning by numbers: the picked nodes, or the whole layout with none picked. */}
            {!readOnly && (
              <Stack direction="row" alignItems="center" sx={{ gap: 0.5 }}>
                <Divider orientation="vertical" flexItem sx={{ my: 0.75, mx: 0.25 }} />
                <Tooltip title={t('layoutEditor.transform.title')}>
                  <IconButton
                    aria-label={t('layoutEditor.transform.title')}
                    data-testid="editor-dock-transform"
                    onClick={() => setTransformOpen(true)}
                    sx={{ width: 36, height: 36 }}
                  >
                    <OpenWithIcon fontSize="small" />
                  </IconButton>
                </Tooltip>
              </Stack>
            )}
          </Paper>
          </Box>
        </Box>
        {transformOpen && (
          <TransformDialog
            pickedCount={selectedNodes.length}
            wholeCounts={{ nodes: doc.nodes.length, equipments: doc.equipments.length, zones: doc.zones.length }}
            centre={centreOf(doc, selectedNodes.length > 0 ? selectedNodes.map((n) => n.id) : null)}
            onApply={(transform) => {
              const ids = selectedNodes.length > 0 ? selectedNodes.map((n) => n.id) : null;
              const command = transformCommand(history.doc, transform, ids);
              if (command) history.run(command);
            }}
            onClose={() => setTransformOpen(false)}
          />
        )}

        {/*
         * Property panel, shaped by the selection kind. Editing, it is docked beside the map. Read-only
         * there is nothing to place, so the panel only holds properties: it floats over the map's right
         * edge while something is picked and is gone otherwise, leaving the map the whole width. It
         * floats rather than docks so picking never narrows the map and shifts what was just picked.
         */}
        {(!readOnly || selected) && (
        <Stack
          spacing={1.5}
          data-testid="editor-panel"
          sx={
            readOnly
              ? {
                  position: 'absolute',
                  top: MAP_INSET,
                  right: MAP_INSET,
                  zIndex: 3,
                  width: 348,
                  // Clear of the tool dock at the bottom.
                  maxHeight: `calc(100% - ${MAP_INSET}px - 76px)`,
                  p: 2,
                  border: 1,
                  borderColor: 'divider',
                  borderRadius: 2,
                  boxShadow: 3,
                  bgcolor: 'background.paper',
                  overflowY: 'auto',
                }
              : {
                  flex: 'none',
                  width: 348,
                  p: 2.25,
                  borderLeft: 1,
                  borderColor: 'divider',
                  bgcolor: 'background.paper',
                  overflowY: 'auto',
                }
          }
        >
          {readOnly && (
            <Stack direction="row" alignItems="center" sx={{ mt: -0.75, mr: -1 }}>
              <Typography variant="subtitle2" component="h2" sx={{ flex: 1 }}>
                {t('layoutEditor.panel.overlay')}
              </Typography>
              <IconButton aria-label={tc('action.close')} onClick={() => setSelection(null)}>
                <CloseIcon fontSize="small" />
              </IconButton>
            </Stack>
          )}
          {/*
           * Two panel tabs, place first (on open). The mockup's policy tab is not built until its
           * contract exists.
           */}
          {!readOnly && (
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
          )}

          {/*
           * Place tab: pick a master data instance and click the plan to place it (the editor never creates
           * instances, ADR-062). Picking comes first.
           */}
          {shownTab === 'place' && (
            <Stack spacing={1} data-testid="equipment-picker" sx={{ flex: 1, minHeight: 0 }}>
              {/*
               * Only what matters right now: with an instance picked, where to click. How-to text lives in the
               * page guide.
               */}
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
              ) : unitsError !== null ? (
                <Typography variant="caption" color="error">
                  {t('layoutEditor.picker.loadFailed', { detail: unitsError })}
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
                            {/* Only the picked row is primary; the rest are grey outlined. */}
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
                              {/* A long name ends in an ellipsis instead of covering the badge; the badge keeps its width. */}
                              <Stack alignItems="flex-start" sx={{ minWidth: 0, flex: 1, overflow: 'hidden', textAlign: 'left' }}>
                                <Typography variant="body2" fontWeight={700} noWrap sx={{ maxWidth: '100%' }}>
                                  {unit.name}
                                </Typography>
                                <Typography variant="caption" color={picked ? 'inherit' : 'probe.textFaint'} noWrap sx={{ maxWidth: '100%' }}>
                                  {unit.type_is_system
                                    ? t('layoutEditor.properties.instanceGeneric')
                                    : unit.type_name}
                                  {' · '}
                                  {t(`equipments.kinds.${unit.equipment_type}`, { defaultValue: unit.equipment_type })}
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

          {shownTab === 'overlay' && (
          <>
          {/*
           * All the cards share one frame (`editorCards`). With several of one kind selected, the same card
           * shows only shared values.
           */}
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
              nodeName={nodeName}
              onSelectLink={(linkId) => select({ kind: 'link', id: linkId })}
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
              doc={doc}
              readOnly={readOnly}
              run={history.run}
              onRename={renameSelected}
              idTaken={(candidate) => isIdTaken(doc, 'zones', candidate)}
              onDelete={handleDelete}
              onSelectNodes={(ids) => {
                if (ids.length === 0) return;
                setPickEnd(null);
                setSelection(ids.length === 1 ? { kind: 'node', id: ids[0] } : { kind: 'node', id: ids[0], ids });
              }}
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

          {/* Nothing picked: the whole layout's values, then where an item's properties will show. */}
          {!selected && <LayoutCard doc={doc} readOnly={readOnly} run={history.run} />}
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
        )}
      </Stack>

      {/*
       * Status bar. Left: the drawing's layers by word and count, each a show/hide toggle (words, not
       * the tools' glyphs, so a layer is never mistaken for a tool). Right: pointer, zoom, measure and
       * selection.
       */}
      <Stack
        direction="row"
        alignItems="center"
        spacing={1.25}
        sx={{
          flex: 'none',
          height: 32,
          px: 1,
          borderTop: 1,
          borderColor: 'divider',
          bgcolor: 'action.hover',
          fontVariantNumeric: 'tabular-nums',
        }}
      >
        <Stack direction="row" alignItems="center" spacing={0.25} data-testid="editor-layer-toggles">
          {OVERLAY_LAYER_KEYS.map((key) => {
            const visible = visibility[key];
            const name = t(`layoutEditor.layers.${key}`);
            return (
              <Tooltip
                key={key}
                describeChild
                title={visible ? t('layoutEditor.layers.shown') : t('layoutEditor.layers.hidden')}
              >
                <Button
                  size="small"
                  color="inherit"
                  aria-pressed={visible}
                  onClick={() => setVisibility((prev) => ({ ...prev, [key]: !prev[key] }))}
                  startIcon={visible ? <VisibilityIcon /> : <VisibilityOffIcon />}
                  sx={{
                    height: 24,
                    minWidth: 0,
                    px: 0.75,
                    gap: 0.5,
                    fontSize: fs.caption,
                    fontWeight: 400,
                    color: visible ? 'text.secondary' : 'text.disabled',
                    '& .MuiButton-startIcon': { mr: 0, ml: 0 },
                    '& .MuiButton-startIcon svg': { fontSize: 15 },
                  }}
                >
                  {name}
                  <Box component="span" sx={{ fontWeight: 700 }} data-testid={`${key}-layer-count`}>
                    {counts[key]}
                  </Box>
                </Button>
              </Tooltip>
            );
          })}
        </Stack>
        <Box sx={{ flex: 1 }} />
        <Typography variant="caption" color="text.secondary" noWrap>
          <PointerReadout pointer={pointer} />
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

      <Dialog open={leaveTo !== null} onClose={stayInEditor} maxWidth="xs" fullWidth>
        <DialogTitle sx={{ pb: 0.5 }}>{t('layoutEditor.leaveDialog.title')}</DialogTitle>
        <DialogContent>
          <Typography variant="body2">{t('layoutEditor.leaveDialog.message')}</Typography>
        </DialogContent>
        <DialogActions sx={{ px: 3, pb: 2 }}>
          <Button variant="outlined" color="inherit" onClick={stayInEditor}>
            {tc('action.cancel')}
          </Button>
          <Button
            variant="contained"
            color="error"
            data-testid="layout-editor-discard"
            onClick={() => {
              const to = leaveTo;
              setLeaveTo(null);
              if (to === LEAVE_BACK) backGuard.leave();
              else if (to) void navigate(to, backGuard.exitOptions());
            }}
          >
            {t('layoutEditor.leaveDialog.discard')}
          </Button>
        </DialogActions>
      </Dialog>
    </Stack>
  );
}
