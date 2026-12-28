/**
 * Moving several placed items at once: the picked nodes dragged together, nudged with the arrow
 * keys, or shifted by numbers. Sites are seldom built as drawn, so on site a person moves nodes by
 * a few centimetres around pipes and fixtures that the drawing does not show.
 *
 * Coordinates are site metres with y pointing up (see `mapProjection`). A move keeps each item's
 * heading. Items that do not move are left out, and when nothing moves the result is null so the
 * history gets no empty entry; one result is one undo step.
 */
import type { EditorCommand, PosedCollectionKey } from './editorCommands';
import type { OverlayDocument, OverlayLink, OverlayPose } from './overlayTypes';

/** The pose of an item in a posed collection, or undefined when the document has no such item. */
function poseOf(doc: OverlayDocument, collection: PosedCollectionKey, id: string): OverlayPose | undefined {
  return collection === 'nodes'
    ? doc.nodes.find((n) => n.id === id)?.position
    : doc.equipments.find((e) => e.id === id)?.pose;
}

/** Shifts the items `ids` by `dx`, `dy` metres as one command; ids the document lacks are skipped. */
export function moveItemsCommand(
  doc: OverlayDocument,
  collection: PosedCollectionKey,
  ids: readonly string[],
  dx: number,
  dy: number,
): EditorCommand | null {
  if (dx === 0 && dy === 0) return null;
  const commands = ids.flatMap((id): EditorCommand[] => {
    const before = poseOf(doc, collection, id);
    if (!before) return [];
    return [{ kind: 'move', collection, id, before, after: { ...before, x: before.x + dx, y: before.y + dy } }];
  });
  if (commands.length === 0) return null;
  return commands.length === 1 ? commands[0] : { kind: 'batch', commands };
}

/**
 * A rigid move: turn by `angleRad` (counter-clockwise, as y points up) about `pivot`, then shift by
 * `dx`, `dy` metres.
 */
export interface LayoutTransform {
  dx: number;
  dy: number;
  angleRad: number;
  pivot: { x: number; y: number };
}

/**
 * Coordinates are kept to a tenth of a millimetre, so a turn leaves no float dust in the layout; a
 * negative zero becomes zero, so a saved layout never says `-0`.
 */
const round = (v: number) => Math.round(v * 1e4) / 1e4 || 0;

/** An angle folded into (−π, π], kept to a microradian. */
const foldAngle = (a: number) => Math.round(Math.atan2(Math.sin(a), Math.cos(a)) * 1e6) / 1e6 || 0;

function placed(t: LayoutTransform, x: number, y: number): [number, number] {
  const cos = Math.cos(t.angleRad);
  const sin = Math.sin(t.angleRad);
  const ox = x - t.pivot.x;
  const oy = y - t.pivot.y;
  return [round(t.pivot.x + cos * ox - sin * oy + t.dx), round(t.pivot.y + sin * ox + cos * oy + t.dy)];
}

function turnedPose(t: LayoutTransform, pose: OverlayPose): OverlayPose {
  const [x, y] = placed(t, pose.x, pose.y);
  return { ...pose, x, y, theta: t.angleRad === 0 ? pose.theta : foldAngle(pose.theta + t.angleRad) };
}

const samePose = (a: OverlayPose, b: OverlayPose) => a.x === b.x && a.y === b.y && a.theta === b.theta;

/** The middle of the nodes' bounding box, the pivot a turn of picked nodes defaults to. */
export function centreOf(doc: OverlayDocument, nodeIds: readonly string[] | null): { x: number; y: number } {
  const nodes = nodeIds === null ? doc.nodes : doc.nodes.filter((n) => nodeIds.includes(n.id));
  if (nodes.length === 0) return { x: 0, y: 0 };
  const xs = nodes.map((n) => n.position.x);
  const ys = nodes.map((n) => n.position.y);
  return { x: round((Math.min(...xs) + Math.max(...xs)) / 2), y: round((Math.min(...ys) + Math.max(...ys)) / 2) };
}

/**
 * Moves the nodes `nodeIds` rigidly, or with `null` the whole layout over its background: nodes,
 * curved links, equipment and zones. Headings turn with the angle. A curve whose two nodes both move
 * is turned with them as it is; a curve with one end left behind follows its ends the usual way
 * (`withFollowingCurves`). Ports are placed by their node and their equipment, so they follow
 * without a command of their own. The background does not move: it has no placement to change, and
 * on site it is the reference (a scanned robot map, or the drawing) the layout is fitted onto.
 */
export function transformCommand(
  doc: OverlayDocument,
  t: LayoutTransform,
  nodeIds: readonly string[] | null,
): EditorCommand | null {
  if (t.dx === 0 && t.dy === 0 && t.angleRad === 0) return null;
  const moving = new Set(nodeIds ?? doc.nodes.map((n) => n.id));
  const commands: EditorCommand[] = [];
  for (const node of doc.nodes) {
    if (!moving.has(node.id)) continue;
    const after = turnedPose(t, node.position);
    if (!samePose(after, node.position)) {
      commands.push({ kind: 'move', collection: 'nodes', id: node.id, before: node.position, after });
    }
  }
  for (const link of doc.links) {
    if (!moving.has(link.from) || !moving.has(link.to)) continue;
    const before: Partial<OverlayLink> = {};
    const after: Partial<OverlayLink> = {};
    if (link.trajectory) {
      before.trajectory = link.trajectory;
      after.trajectory = {
        ...link.trajectory,
        control_points: link.trajectory.control_points.map((p) => {
          const [x, y] = placed(t, p.x, p.y);
          return { ...p, x, y };
        }),
      };
    }
    // A heading held in the map frame turns with the layout; one along the direction of travel
    // already follows the link.
    if (t.angleRad !== 0 && link.drive?.orientation_type === 'global') {
      before.drive = link.drive;
      after.drive = { ...link.drive, orientation: foldAngle((link.drive.orientation ?? 0) + t.angleRad) };
    }
    if (Object.keys(after).length > 0) commands.push({ kind: 'edit', collection: 'links', id: link.id, before, after });
  }
  if (nodeIds === null) {
    for (const equipment of doc.equipments) {
      const after = turnedPose(t, equipment.pose);
      if (!samePose(after, equipment.pose)) {
        commands.push({ kind: 'move', collection: 'equipments', id: equipment.id, before: equipment.pose, after });
      }
    }
    for (const zone of doc.zones) {
      const after = zone.polygon.map(([x, y]) => placed(t, x, y));
      commands.push({ kind: 'reshape-zone', id: zone.id, before: zone.polygon, after });
    }
  }
  if (commands.length === 0) return null;
  return commands.length === 1 ? commands[0] : { kind: 'batch', commands };
}

/** One arrow-key press moves the picked items this far, in metres; with Shift ten times as far. */
export const NUDGE_STEP_M = 0.01;
export const NUDGE_STEP_SHIFT_M = 0.1;

/** The shift an arrow key asks for, or null for any other key. */
export function nudgeOf(key: string, shift: boolean): { dx: number; dy: number } | null {
  const step = shift ? NUDGE_STEP_SHIFT_M : NUDGE_STEP_M;
  switch (key) {
    case 'ArrowLeft':
      return { dx: -step, dy: 0 };
    case 'ArrowRight':
      return { dx: step, dy: 0 };
    case 'ArrowUp':
      return { dx: 0, dy: step };
    case 'ArrowDown':
      return { dx: 0, dy: -step };
    default:
      return null;
  }
}
