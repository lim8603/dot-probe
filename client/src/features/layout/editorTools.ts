/**
 * Layout editor tools in dock order, with their keyboard shortcuts.
 *
 * The coordinate system tool (`C`) stays locked: the CRS is fixed per background version and
 * changed in master data, not here. A locked tool still holds its dock slot, so tool positions
 * users have learned do not shift when a tool is enabled.
 */
import type { SvgIconComponent } from '../../components/icons';
import {
  Adjust as NodeIcon,
  DeleteOutline as DeleteOutlineIcon,
  Input as InputIcon,
  LinearScale as LinearScaleIcon,
  Memory as EquipmentIcon,
  MyLocation as CoordinateIcon,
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
  | 'coordinate'
  | 'measure';

export interface EditorToolEntry {
  id: EditorToolId;
  shortcut: string;
  icon: SvgIconComponent;
  /** Whether the tool works; false = shown in the dock but locked. */
  available: boolean;
  /** Dock group: select, draw, delete or inspect. A divider stands where the group changes. */
  group: 'select' | 'draw' | 'delete' | 'inspect';
}

// Order: select | draw (zone, node, link, port, equipment) | delete | inspect (coordinate, measure).
export const EDITOR_TOOLS: EditorToolEntry[] = [
  { id: 'select', shortcut: 'V', icon: NearMeIcon, available: true, group: 'select' },
  { id: 'zone', shortcut: 'Z', icon: PentagonOutlinedIcon, available: true, group: 'draw' },
  { id: 'node', shortcut: 'N', icon: NodeIcon, available: true, group: 'draw' },
  { id: 'link', shortcut: 'L', icon: LinearScaleIcon, available: true, group: 'draw' },
  { id: 'port', shortcut: 'P', icon: InputIcon, available: true, group: 'draw' },
  // Master data equipment uses `Build` (`navConfig.ts`): that one is the register, this one is the
  // act of placing on the map. The split is deliberate; do not unify them.
  { id: 'equipment', shortcut: 'E', icon: EquipmentIcon, available: true, group: 'draw' },
  { id: 'delete', shortcut: 'Del', icon: DeleteOutlineIcon, available: true, group: 'delete' },
  { id: 'coordinate', shortcut: 'C', icon: CoordinateIcon, available: false, group: 'inspect' },
  { id: 'measure', shortcut: 'M', icon: StraightenIcon, available: true, group: 'inspect' },
];

/** Overlay collections in the layer rail, in render order (zones at the bottom). */
export const OVERLAY_LAYER_KEYS = ['zones', 'links', 'nodes', 'ports', 'equipments'] as const;

export type OverlayLayerKey = (typeof OVERLAY_LAYER_KEYS)[number];

/** Layer rail glyph = the glyph of the tool that draws that layer. */
export const OVERLAY_LAYER_ICONS: Record<OverlayLayerKey, SvgIconComponent> = {
  zones: PentagonOutlinedIcon,
  links: LinearScaleIcon,
  nodes: NodeIcon,
  ports: InputIcon,
  equipments: EquipmentIcon,
};
