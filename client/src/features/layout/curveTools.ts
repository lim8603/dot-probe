/**
 * The editor's curve tools: rounding off the corner between two straight links, joining a link to
 * the lanes at its ends with an S, and setting a curved link straight again. See ADR-096.
 *
 * Each tool use is one command, so one undo step. Every curve comes from the kernel (`linkCurves`),
 * never from TypeScript geometry, so the shape drawn is the shape the save and the robot judge. A
 * link's reverse twin (ADR-072: two-way is two links) takes the same shape driven the other way.
 */
import { applyCommand, deleteNodeCommand, type EditorCommand, linkEndPatch, nextItemId } from './editorCommands';
import { bendableLine, curveHeadingsOf, joiningCurve, reversedCurve, roundedCorner } from './linkCurves';
import type { OverlayDocument, OverlayLink, OverlayNode, OverlayTrajectory } from './overlayTypes';

/** Why a tool cannot be used, the key under `layoutEditor.curveTools.reason`. */
export type CurveToolReason =
  /** The curve kernel did not load. */
  | 'kernel'
  /** No other link meets an end of the link, so there is no lane to follow there. */
  | 'noLane'
  /** The links meeting an end of the link run more than one way. */
  | 'lanesDiffer'
  /** No two links run through the node one after the other between the two neighbours. */
  | 'notACorner'
  /** A link at the corner is already curved: the curve must meet straight links. */
  | 'curvedLink'
  /** The two links go straight on, or turn back the way they came. */
  | 'doesNotTurn'
  /** The radius is not a positive number. */
  | 'radius'
  /** The curve needs more of a link than the link has. */
  | 'tooLong';

export type CurveToolResult =
  | {
      ok: true;
      command: EditorCommand;
      /** The link to select once the command has run. */
      select: string;
    }
  | { ok: false; reason: CurveToolReason };

type Point = { x: number; y: number };

/** How closely the links at a node must agree to make one lane: one degree. */
const LANE_TOLERANCE_RAD = Math.PI / 180;

/**
 * Room left between a new tangent node and the far node of its link, metres: a tangent node on top
 * of its neighbour would make a link of no length.
 */
const MIN_STRAIGHT_M = 0.001;

function positionOf(doc: OverlayDocument, nodeId: string): Point | null {
  const node = doc.nodes.find((n) => n.id === nodeId);
  return node ? { x: node.position.x, y: node.position.y } : null;
}

/** The headings a link leaves its start and arrives at its end with, radians. */
function headingsOf(doc: OverlayDocument, link: OverlayLink): { start: number; end: number } | null {
  if (link.trajectory) return curveHeadingsOf(link.trajectory);
  const from = positionOf(doc, link.from);
  const to = positionOf(doc, link.to);
  if (!from || !to || (from.x === to.x && from.y === to.y)) return null;
  const heading = Math.atan2(to.y - from.y, to.x - from.x);
  return { start: heading, end: heading };
}

/** The link the other way between the same two nodes, if there is one. */
export function twinOf(doc: OverlayDocument, link: OverlayLink): OverlayLink | undefined {
  return doc.links.find((l) => l.from === link.to && l.to === link.from);
}

/** `angle` folded onto [0, π): the direction of a line, either way along it. */
const lineAngle = (angle: number) => ((angle % Math.PI) + Math.PI) % Math.PI;

/**
 * The lane through `nodeId`, as the direction of its line (mod π), from every link that meets the node
 * except those to `otherId`, the far end of the link being shaped. Lanes running both ways count once.
 */
function laneAt(doc: OverlayDocument, nodeId: string, otherId: string): number | 'none' | 'differ' {
  const lines: number[] = [];
  for (const link of doc.links) {
    const leaves = link.from === nodeId && link.to !== otherId;
    const arrives = link.to === nodeId && link.from !== otherId;
    if (!leaves && !arrives) continue;
    const headings = headingsOf(doc, link);
    if (headings) lines.push(lineAngle(leaves ? headings.start : headings.end));
  }
  if (lines.length === 0) return 'none';
  const apart = (a: number, b: number) => {
    const d = Math.abs(a - b);
    return Math.min(d, Math.PI - d);
  };
  return lines.every((line) => apart(line, lines[0]) <= LANE_TOLERANCE_RAD) ? lines[0] : 'differ';
}

/** The way along `line` that goes forward along `chord`, radians. */
function forwardAlong(line: number, chord: number): number {
  return Math.cos(line - chord) >= 0 ? line : line + Math.PI;
}

/** Gives `link` the shape `trajectory`, and its twin the same shape the other way. */
export function shapeCommand(doc: OverlayDocument, link: OverlayLink, trajectory: OverlayTrajectory | undefined): CurveToolResult {
  const commands: EditorCommand[] = [
    { kind: 'edit', collection: 'links', id: link.id, before: { trajectory: link.trajectory }, after: { trajectory } },
  ];
  const twin = twinOf(doc, link);
  if (twin && (trajectory || twin.trajectory)) {
    const reversed = trajectory ? reversedCurve(trajectory) : undefined;
    if (reversed === null) return { ok: false, reason: 'kernel' };
    commands.push({
      kind: 'edit',
      collection: 'links',
      id: twin.id,
      before: { trajectory: twin.trajectory },
      after: { trajectory: reversed },
    });
  }
  return { ok: true, command: commands.length === 1 ? commands[0] : { kind: 'batch', commands }, select: link.id };
}

/**
 * Curves `linkId` into an S that leaves and arrives along the lanes at its ends, the lane at each end
 * read from the other links meeting that node: a lane change between parallel lanes.
 */
export function joinCommand(doc: OverlayDocument, linkId: string): CurveToolResult {
  const link = doc.links.find((l) => l.id === linkId);
  const from = link && positionOf(doc, link.from);
  const to = link && positionOf(doc, link.to);
  if (!link || !from || !to) return { ok: false, reason: 'noLane' };
  const startLane = laneAt(doc, link.from, link.to);
  const endLane = laneAt(doc, link.to, link.from);
  if (startLane === 'none' || endLane === 'none') return { ok: false, reason: 'noLane' };
  if (startLane === 'differ' || endLane === 'differ') return { ok: false, reason: 'lanesDiffer' };
  const chord = Math.atan2(to.y - from.y, to.x - from.x);
  const trajectory = joiningCurve(from, forwardAlong(startLane, chord), to, forwardAlong(endLane, chord));
  if (!trajectory) return { ok: false, reason: 'kernel' };
  return shapeCommand(doc, link, trajectory);
}

/**
 * Makes the straight link `linkId` a curve that is still straight, its inner control points ready to
 * be dragged on the map: a free curve.
 */
export function freeCurveCommand(doc: OverlayDocument, linkId: string): CurveToolResult {
  const link = doc.links.find((l) => l.id === linkId);
  const from = link && positionOf(doc, link.from);
  const to = link && positionOf(doc, link.to);
  if (!link || !from || !to) return { ok: false, reason: 'noLane' };
  const trajectory = bendableLine(from, to);
  if (!trajectory) return { ok: false, reason: 'kernel' };
  return shapeCommand(doc, link, trajectory);
}

/** Sets `linkId` straight again, and its twin with it. */
export function straightenCommand(doc: OverlayDocument, linkId: string): CurveToolResult {
  const link = doc.links.find((l) => l.id === linkId);
  if (!link) return { ok: false, reason: 'noLane' };
  return shapeCommand(doc, link, undefined);
}

/**
 * The corners at `nodeId`: each pair of neighbours a path runs between through it, one way or the
 * other, once per pair, as `[before, after]` along a link's direction.
 */
export function cornerPairs(doc: OverlayDocument, nodeId: string): [string, string][] {
  const into = doc.links.filter((l) => l.to === nodeId).map((l) => l.from);
  const outOf = doc.links.filter((l) => l.from === nodeId).map((l) => l.to);
  const pairs: [string, string][] = [];
  for (const before of into) {
    for (const after of outOf) {
      if (before === after || pairs.some(([a, b]) => a === after && b === before)) continue;
      pairs.push([before, after]);
    }
  }
  return pairs;
}

export interface RoundCornerInput {
  /** The corner node. */
  node: string;
  /** The neighbour the curve comes from, and the one it goes on to. */
  before: string;
  after: string;
  /** Metres. */
  radius: number;
  /** Metres at each end over which the curvature grows from zero; 0 = an exact arc. */
  transition: number;
  /** Delete the corner node once no link runs through it. */
  removeCorner: boolean;
}

/** The links a rounding reroutes: the way through the corner from `before` to `after`, and back. */
function cornerLinks(doc: OverlayDocument, input: RoundCornerInput) {
  const find = (from: string, to: string) => doc.links.find((l) => l.from === from && l.to === to);
  const intoCorner = find(input.before, input.node);
  const outOfCorner = find(input.node, input.after);
  const backInto = find(input.after, input.node);
  const backOut = find(input.node, input.before);
  return {
    forward: intoCorner && outOfCorner ? ([intoCorner, outOfCorner] as const) : null,
    backward: backInto && backOut ? ([backInto, backOut] as const) : null,
  };
}

/**
 * Whether the corner node can go once rounded: no other link runs through it and no port stands on
 * it. A node another link uses stays.
 */
export function cornerRemovable(doc: OverlayDocument, input: Pick<RoundCornerInput, 'node' | 'before' | 'after'>): boolean {
  const { forward, backward } = cornerLinks(doc, { ...input, radius: 0, transition: 0, removeCorner: false });
  const rerouted = new Set([...(forward ?? []), ...(backward ?? [])].map((l) => l.id));
  const stays = doc.links.some((l) => (l.from === input.node || l.to === input.node) && !rerouted.has(l.id));
  return !stays && !doc.ports.some((p) => p.node_id === input.node);
}

/**
 * Rounds off the corner at `input.node`: a tangent node on each link where the curve meets it, the
 * links cut back to those nodes, and a curved link between them, both ways where the links run both
 * ways. The corner node is deleted when asked and nothing else uses it.
 */
export function roundCornerCommand(doc: OverlayDocument, input: RoundCornerInput): CurveToolResult & { setback?: number } {
  const corner = positionOf(doc, input.node);
  const a = positionOf(doc, input.before);
  const b = positionOf(doc, input.after);
  const { forward, backward } = cornerLinks(doc, input);
  if (!corner || !a || !b || (!forward && !backward)) return { ok: false, reason: 'notACorner' };
  if ([...(forward ?? []), ...(backward ?? [])].some((l) => l.trajectory)) return { ok: false, reason: 'curvedLink' };
  if (!(input.radius > 0)) return { ok: false, reason: 'radius' };
  const lengthIn = Math.hypot(corner.x - a.x, corner.y - a.y);
  const lengthOut = Math.hypot(b.x - corner.x, b.y - corner.y);
  if (lengthIn === 0 || lengthOut === 0) return { ok: false, reason: 'doesNotTurn' };
  const headingIn = Math.atan2(corner.y - a.y, corner.x - a.x);
  const headingOut = Math.atan2(b.y - corner.y, b.x - corner.x);
  const rounded = roundedCorner(corner, headingIn, headingOut, input.radius, Math.max(0, input.transition));
  if (!rounded) return { ok: false, reason: 'doesNotTurn' };
  const { trajectory, setback } = rounded;
  if (setback >= lengthIn - MIN_STRAIGHT_M || setback >= lengthOut - MIN_STRAIGHT_M) {
    return { ok: false, reason: 'tooLong', setback };
  }
  const back = backward ? reversedCurve(trajectory) : null;
  if (backward && !back) return { ok: false, reason: 'kernel' };

  const commands: EditorCommand[] = [];
  let working = doc;
  const run = (command: EditorCommand) => {
    commands.push(command);
    working = applyCommand(working, command);
  };
  const tangent = (along: number, heading: number): OverlayNode => ({
    id: nextItemId(working, 'nodes'),
    position: { x: corner.x + along * Math.cos(heading), y: corner.y + along * Math.sin(heading), theta: heading },
    constraints: [],
  });
  const entry = tangent(-setback, headingIn);
  run({ kind: 'add', collection: 'nodes', item: entry });
  const exit = tangent(setback, headingOut);
  run({ kind: 'add', collection: 'nodes', item: exit });
  const reroute = (link: OverlayLink, end: 'from' | 'to', to: string) =>
    run({ kind: 'edit', collection: 'links', id: link.id, before: linkEndPatch(end, link[end]), after: linkEndPatch(end, to) });
  const curved: string[] = [];
  const addCurve = (from: string, to: string, shape: OverlayTrajectory) => {
    const id = nextItemId(working, 'links');
    run({ kind: 'add', collection: 'links', item: { id, from, to, trajectory: shape } });
    curved.push(id);
  };
  if (forward) {
    reroute(forward[0], 'to', entry.id);
    reroute(forward[1], 'from', exit.id);
    addCurve(entry.id, exit.id, trajectory);
  }
  if (backward && back) {
    reroute(backward[0], 'to', exit.id);
    reroute(backward[1], 'from', entry.id);
    addCurve(exit.id, entry.id, back);
  }
  if (input.removeCorner && cornerRemovable(doc, input)) {
    const node = working.nodes.find((n) => n.id === input.node);
    if (node) run(deleteNodeCommand(working, node));
  }
  return { ok: true, command: { kind: 'batch', commands }, select: curved[0], setback };
}
