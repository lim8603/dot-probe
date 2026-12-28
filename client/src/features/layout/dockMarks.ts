/**
 * Port edits that keep a contact node marked as a dock.
 *
 * A port of an equipment placement stands in a dock, so the node it sits on takes the `dock` and
 * `no-rotation` marks it lacks whichever edit brings the two together: pointing an owned port at a
 * node, or giving an equipment to a port already on one. Each is one undo step. See ADR-094.
 */
import type { EditorCommand } from './editorCommands';
import type { OverlayDocument, OverlayPort } from './overlayTypes';

const DOCK_MARKS = ['dock', 'no-rotation'];

/** Points `port` at the contact node `next`. */
export function contactCommand(doc: OverlayDocument, port: OverlayPort, next: string | undefined): EditorCommand {
  const assign: EditorCommand = { kind: 'edit', collection: 'ports', id: port.id, before: { node_id: port.node_id }, after: { node_id: next } };
  return withDockMarks(doc, port.equip_id ? next : undefined, assign);
}

/** Gives `port` the owning equipment `next`, or none to make it physical-only. */
export function ownerCommand(doc: OverlayDocument, port: OverlayPort, next: string | undefined): EditorCommand {
  const assign: EditorCommand = { kind: 'edit', collection: 'ports', id: port.id, before: { equip_id: port.equip_id }, after: { equip_id: next } };
  return withDockMarks(doc, next ? port.node_id : undefined, assign);
}

/** `assign`, batched with the dock marks the node `nodeId` lacks. */
function withDockMarks(doc: OverlayDocument, nodeId: string | undefined, assign: EditorCommand): EditorCommand {
  const node = nodeId ? doc.nodes.find((n) => n.id === nodeId) : undefined;
  const missing = node ? DOCK_MARKS.filter((mark) => !node.constraints.includes(mark)) : [];
  if (!node || missing.length === 0) return assign;
  return {
    kind: 'batch',
    commands: [
      assign,
      { kind: 'edit', collection: 'nodes', id: node.id, before: { constraints: node.constraints }, after: { constraints: [...node.constraints, ...missing] } },
    ],
  };
}
