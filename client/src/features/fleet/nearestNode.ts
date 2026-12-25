import { curveHeadingsOf } from '../layout/linkCurves';
import { layoutArrivalRadius, type OverlayDocument, type OverlayLink } from '../layout/overlayTypes';

/**
 * Radians within which a robot faces the way a link drives. The fleet sets a robot off along a link
 * only within this much (`ON_LINK_HEADING_TOLERANCE_RAD`, 5°); no contract carries it, so it is
 * mirrored here.
 */
export const HEADING_TOLERANCE = (5 * Math.PI) / 180;

/** Whether the person's site still uses a node or link; the design flag when nothing else says. */
export type Usable = (kind: 'node' | 'link', id: string, design: boolean) => boolean;

/** Where the nearest node is from a robot, and how far it must turn to face the way in. */
export interface NearestNode {
  id: string;
  /** The node's name, else its id. */
  label: string;
  /** Metres from the robot to the node. */
  distance: number;
  /** Metres the node lies ahead of the robot (negative = behind). */
  ahead: number;
  /** Metres the node lies to the robot's left (negative = right). */
  left: number;
  /**
   * Radians the robot must turn to face the reference direction, counterclockwise positive, in
   * (-π, π]. The reference is the way a robot faces as a link brings it into the node; a node only
   * links leave is met the way a robot faces setting off on its first link.
   */
  turn: number;
  /** Whether the reference is a link coming in or, failing one, a link going out. */
  via: 'in' | 'out';
  /** The name of the node at the reference link's other end. */
  other: string;
  /** Metres within which the robot counts as on the node. */
  radius: number;
  /** Within the node's arrival radius. */
  onNode: boolean;
  /** Facing the reference direction within the fleet's tolerance. */
  facing: boolean;
  /** On the node and facing the way in: the robot can be handed to automatic driving here. */
  aligned: boolean;
}

/** An angle folded into (-π, π]. */
function fold(angle: number): number {
  return Math.atan2(Math.sin(angle), Math.cos(angle));
}

/**
 * The direction a link runs at one of its ends, radians counterclockwise. A curve's comes from the
 * kernel the fleet checks a robot's heading with, never from its control points: two of them may be
 * one point, and then the leg between them has no direction while the curve still has one. A
 * straight link, or a curve the kernel cannot read, runs from node to node. See ADR-112.
 */
function endDirection(
  link: OverlayLink,
  end: 'from' | 'to',
  at: (id: string) => { x: number; y: number } | undefined,
): number | null {
  const headings = link.trajectory ? curveHeadingsOf(link.trajectory) : null;
  if (headings) return end === 'to' ? headings.end : headings.start;
  const from = at(link.from);
  const to = at(link.to);
  if (!from || !to || (from.x === to.x && from.y === to.y)) return null;
  return Math.atan2(to.y - from.y, to.x - from.x);
}

/**
 * The way a robot faces at one end of a link, radians counterclockwise: the direction the link runs
 * there turned by the link's `orientation` (a link driven in reverse adds π), or that orientation
 * itself on a link that holds one heading in the map frame. The fleet sets a robot off by the same
 * rule, so a person lining a robot up by hand meets the heading it will check.
 */
function endFacing(
  link: OverlayLink,
  end: 'from' | 'to',
  at: (id: string) => { x: number; y: number } | undefined,
): number | null {
  const orientation = link.drive?.orientation ?? 0;
  if (link.drive?.orientation_type === 'global') return orientation;
  const direction = endDirection(link, end, at);
  return direction === null ? null : direction + orientation;
}

/**
 * The node nearest a robot and how to bring the robot onto it, for a person placing the robot by
 * hand. Only nodes some link touches count: a node standing alone marks a reference point, not a
 * place a robot sets off from. Of several links into the node, the one the robot already faces most
 * nearly is the reference. `null` when the document has no linked node.
 */
export function nearestNode(
  doc: OverlayDocument,
  robot: { x: number; y: number; theta: number },
  usable: Usable = (_kind, _id, design) => design,
): NearestNode | null {
  const nodes = new Map(doc.nodes.filter((n) => usable('node', n.id, n.enabled !== false)).map((n) => [n.id, n]));
  const links = doc.links.filter(
    (l) => usable('link', l.id, l.enabled !== false) && nodes.has(l.from) && nodes.has(l.to),
  );
  const at = (id: string) => nodes.get(id)?.position;
  const linked = new Set(links.flatMap((l) => [l.from, l.to]));

  let best: { id: string; distance: number } | null = null;
  for (const id of linked) {
    const p = nodes.get(id)!.position;
    const distance = Math.hypot(p.x - robot.x, p.y - robot.y);
    if (!best || distance < best.distance) best = { id, distance };
  }
  if (!best) return null;
  const node = nodes.get(best.id)!;

  const candidates = (end: 'from' | 'to') =>
    links
      .filter((l) => l[end] === node.id)
      .flatMap((l) => {
        const facing = endFacing(l, end, at);
        return facing === null ? [] : [{ turn: fold(facing - robot.theta), other: end === 'to' ? l.from : l.to }];
      });
  const incoming = candidates('to');
  const via: 'in' | 'out' = incoming.length > 0 ? 'in' : 'out';
  const pool = via === 'in' ? incoming : candidates('from');
  if (pool.length === 0) return null;
  const reference = pool.reduce((a, b) => (Math.abs(b.turn) < Math.abs(a.turn) ? b : a));

  const dx = node.position.x - robot.x;
  const dy = node.position.y - robot.y;
  const radius = node.arrival_radius ?? layoutArrivalRadius(doc);
  const otherNode = nodes.get(reference.other);
  const onNode = best.distance <= radius;
  const facing = Math.abs(reference.turn) <= HEADING_TOLERANCE;
  return {
    id: node.id,
    label: node.label ?? node.id,
    distance: best.distance,
    ahead: dx * Math.cos(robot.theta) + dy * Math.sin(robot.theta),
    left: -dx * Math.sin(robot.theta) + dy * Math.cos(robot.theta),
    turn: reference.turn,
    via,
    other: otherNode?.label ?? reference.other,
    radius,
    onNode,
    facing,
    aligned: onNode && facing,
  };
}
