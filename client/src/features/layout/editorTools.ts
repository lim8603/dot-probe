/**
 * Layout editor tools in dock order, with their keyboard shortcuts.
 *
 * There is no coordinate system tool: the CRS is fixed per background version and calibrated in the
 * background editor, so it is not something this editor can change.
 */
import type { SvgIconComponent } from '../../components/icons';
import {
  Adjust as NodeIcon,
  DeleteOutline as DeleteOutlineIcon,
  Input as InputIcon,
  LinearScale as LinearScaleIcon,
  Memory as EquipmentIcon,
  NearMe as NearMeIcon,
  Pentagon as PentagonOutlinedIcon,
  Straighten as StraightenIcon,
} from '../../components/icons';

export type EditorToolId =
  | 'select'
  | 'zone'
  | 'delete'
  | 'node'
  | 'link'
  | 'port'
  | 'equipment'
  | 'measure';

export interface EditorToolEntry {
  id: EditorToolId;
  shortcut: string;
  icon: SvgIconComponent;
  /** Dock group: select, draw, delete or inspect. A divider stands where the group changes. */
  group: 'select' | 'draw' | 'delete' | 'inspect';
}

// Order: select | draw (zone, node, link, port, equipment) | delete | inspect (measure).
export const EDITOR_TOOLS: EditorToolEntry[] = [
  { id: 'select', shortcut: 'V', icon: NearMeIcon, group: 'select' },
  { id: 'zone', shortcut: 'Z', icon: PentagonOutlinedIcon, group: 'draw' },
  { id: 'node', shortcut: 'N', icon: NodeIcon, group: 'draw' },
  { id: 'link', shortcut: 'L', icon: LinearScaleIcon, group: 'draw' },
  { id: 'port', shortcut: 'P', icon: InputIcon, group: 'draw' },
  // Master data equipment uses `Build` (`navConfig.ts`): that one is the register, this one is the
  // act of placing on the map. The split is deliberate; do not unify them.
  { id: 'equipment', shortcut: 'E', icon: EquipmentIcon, group: 'draw' },
  { id: 'delete', shortcut: 'Del', icon: DeleteOutlineIcon, group: 'delete' },
  { id: 'measure', shortcut: 'M', icon: StraightenIcon, group: 'inspect' },
];

/** Inspection tools change nothing, so they stay live when the layout cannot be edited. */
export function isViewTool(id: EditorToolId): boolean {
  return id === 'select' || id === 'measure';
}

/** Overlay collections, in render order (zones at the bottom). */
export const OVERLAY_LAYER_KEYS = ['zones', 'links', 'nodes', 'ports', 'equipments'] as const;

export type OverlayLayerKey = (typeof OVERLAY_LAYER_KEYS)[number];
