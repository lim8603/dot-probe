/**
 * Aligns or distributes several nodes (the six actions of the node card's align row).
 *
 * Coordinates are site metres with y pointing up (see `mapProjection`), so top alignment takes the
 * largest y and bottom the smallest; thinking in screen pixels (y down) flips them. Distribution
 * needs three or more nodes (with two, both are the ends). Nodes that do not move are left out of
 * the command, and when nothing moves the result is null so history gets no empty entry.
 */
import {
  AlignBottom,
  AlignLeft,
  AlignRight,
  AlignTop,
  DistributeH,
  DistributeV,
  type SvgIconComponent,
} from '../../components/icons';
import type { EditorCommand } from './editorCommands';
import type { OverlayNode } from './overlayTypes';

export const ALIGN_HOWS = ['left', 'right', 'top', 'bottom', 'distribute-h', 'distribute-v'] as const;
export type AlignHow = (typeof ALIGN_HOWS)[number];

/** The glyph of each alignment, shared by the node card's align row and the editor's tool dock. */
export const ALIGN_ICONS: Record<AlignHow, SvgIconComponent> = {
  left: AlignLeft,
  right: AlignRight,
  top: AlignTop,
  bottom: AlignBottom,
  'distribute-h': DistributeH,
  'distribute-v': DistributeV,
};

export function alignNodesCommand(nodes: readonly OverlayNode[], how: AlignHow): EditorCommand | null {
  if (nodes.length < 2) return null;
  const targets = new Map<string, { x?: number; y?: number }>();
  const xs = nodes.map((n) => n.position.x);
  const ys = nodes.map((n) => n.position.y);
  switch (how) {
    case 'left': {
      const x = Math.min(...xs);
      for (const n of nodes) targets.set(n.id, { x });
      break;
    }
    case 'right': {
      const x = Math.max(...xs);
      for (const n of nodes) targets.set(n.id, { x });
      break;
    }
    case 'top': {
      const y = Math.max(...ys);
      for (const n of nodes) targets.set(n.id, { y });
      break;
    }
    case 'bottom': {
      const y = Math.min(...ys);
      for (const n of nodes) targets.set(n.id, { y });
      break;
    }
    case 'distribute-h':
    case 'distribute-v': {
      if (nodes.length < 3) return null;
      const axis = how === 'distribute-h' ? 'x' : 'y';
      const sorted = [...nodes].sort((a, b) => a.position[axis] - b.position[axis]);
      const lo = sorted[0].position[axis];
      const hi = sorted[sorted.length - 1].position[axis];
      const step = (hi - lo) / (sorted.length - 1);
      sorted.forEach((n, i) => targets.set(n.id, { [axis]: lo + step * i }));
      break;
    }
  }
  const commands: EditorCommand[] = [];
  for (const node of nodes) {
    const target = targets.get(node.id);
    if (!target) continue;
    const after = { ...node.position, ...target };
    if (after.x === node.position.x && after.y === node.position.y) continue;
    commands.push({ kind: 'move', collection: 'nodes', id: node.id, before: node.position, after });
  }
  if (commands.length === 0) return null;
  return commands.length === 1 ? commands[0] : { kind: 'batch', commands };
}
