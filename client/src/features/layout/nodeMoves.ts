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
import type { OverlayDocument, OverlayPose } from './overlayTypes';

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
