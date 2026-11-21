/**
 * Editor commands for undo and redo.
 *
 * Full-document snapshots are deliberately avoided: copying the whole overlay per step makes a
 * 100-step history a real memory cost on large layouts. Each command carries only what changed,
 * and `applyCommand` / `revertCommand` add or remove that delta. One user action = one command (a
 * vertex drag is one command, issued on release). An action made of several deltas, such as
 * deleting a node with its links, is wrapped in a `batch` so it stays one history entry.
 */
import type {
  LayoutSettings,
  OverlayDocument,
  OverlayEquipment,
  OverlayLink,
  OverlayNode,
  OverlayPort,
  OverlayPose,
  OverlayZone,
  Vertex,
} from './overlayTypes';
import { curveOnEnds } from './linkCurves';
import { isUnitPort } from './overlayTypes';

export interface OverlayCollections {
  zones: OverlayZone;
  nodes: OverlayNode;
  links: OverlayLink;
  ports: OverlayPort;
  equipments: OverlayEquipment;
}

export type CollectionKey = keyof OverlayCollections;

/**
 * Collections with a pose (position + heading) that can be dragged on the canvas.
 *
 * Ports are not here: a port's place is set by its contact node, so there is nothing separate to
 * drag, and ports stacked on one node (a multi-level rack) have no distinct coordinates at all.
 * Moving a port means changing its contact node.
 */
export type PosedCollectionKey = 'nodes' | 'equipments';

type AddCommand = {
  [K in CollectionKey]: { kind: 'add'; collection: K; item: OverlayCollections[K] };
}[CollectionKey];

/** Keeps the index so revert puts the item back in place and list order does not shift. */
type DeleteCommand = {
  [K in CollectionKey]: { kind: 'delete'; collection: K; item: OverlayCollections[K]; index: number };
}[CollectionKey];

/** Property edit (non-geometric). Holds both sides so it can be reverted. */
type EditCommand = {
  [K in CollectionKey]: {
    kind: 'edit';
    collection: K;
    id: string;
    before: Partial<OverlayCollections[K]>;
    after: Partial<OverlayCollections[K]>;
  };
}[CollectionKey];

export type EditorCommand =
  | AddCommand
  | DeleteCommand
  | EditCommand
  /** Point move or rotation, written to `position` for nodes and `pose` for equipment. */
  | { kind: 'move'; collection: PosedCollectionKey; id: string; before: OverlayPose; after: OverlayPose }
  /** Zone vertex move, insert or delete (OL `Modify`); keeps the whole polygon before and after. */
  | { kind: 'reshape-zone'; id: string; before: Vertex[]; after: Vertex[] }
  /**
   * Id change. `edit` finds its target by id, so the id itself needs its own command. References
   * to a node id (link ends, port contact nodes) are updated in the same batch by `renameCommand`.
   */
  | { kind: 'rename'; collection: CollectionKey; from: string; to: string }
  /** A whole-layout value; `undefined` on a side means the key is absent there. */
  | { kind: 'layout'; before: LayoutSettings; after: LayoutSettings }
  /** Several deltas from one user action (e.g. a node delete with its links); reverted in reverse order. */
  | { kind: 'batch'; commands: EditorCommand[] };

type Item = OverlayCollections[CollectionKey];

function withCollection(
  doc: OverlayDocument,
  key: CollectionKey,
  update: (items: Item[]) => Item[],
): OverlayDocument {
  // Per-collection item types were matched when the command was built; this only does array work.
  return { ...doc, [key]: update(doc[key] as Item[]) };
}

function replaceItem(
  doc: OverlayDocument,
  key: CollectionKey,
  id: string,
  update: (item: Item) => Item,
): OverlayDocument {
  return withCollection(doc, key, (items) => items.map((it) => (it.id === id ? update(it) : it)));
}

function poseKey(collection: PosedCollectionKey): 'position' | 'pose' {
  return collection === 'nodes' ? 'position' : 'pose';
}

/** `doc` with the layout values in `patch` written to its top level, an `undefined` one removed. */
function withLayoutSettings(doc: OverlayDocument, patch: LayoutSettings): OverlayDocument {
  const preserved = { ...doc.preserved };
  for (const [key, value] of Object.entries(patch)) {
    if (value === undefined) delete preserved[key];
    else preserved[key] = value;
  }
  return { ...doc, preserved };
}

export function applyCommand(doc: OverlayDocument, command: EditorCommand): OverlayDocument {
  switch (command.kind) {
    case 'add':
      return withCollection(doc, command.collection, (items) => [...items, command.item]);
    case 'delete':
      return withCollection(doc, command.collection, (items) =>
        items.filter((it) => it.id !== command.item.id),
      );
    case 'edit':
      // `collection` and `after` were matched when the `EditCommand` was built, but through the union TS
      // loses the pairing (links and ports both have `direction`, so the merged types mix); cast back
      // the same way `withCollection` does.
      return replaceItem(doc, command.collection, command.id, (it) => ({ ...it, ...command.after }) as Item);
    case 'move':
      return replaceItem(doc, command.collection, command.id, (it) => ({
        ...it,
        [poseKey(command.collection)]: command.after,
      }));
    case 'reshape-zone':
      return replaceItem(doc, 'zones', command.id, (it) => ({ ...it, polygon: command.after }));
    case 'rename':
      return replaceItem(doc, command.collection, command.from, (it) => ({ ...it, id: command.to }));
    case 'layout':
      return withLayoutSettings(doc, command.after);
    case 'batch':
      return command.commands.reduce(applyCommand, doc);
  }
}

export function revertCommand(doc: OverlayDocument, command: EditorCommand): OverlayDocument {
  switch (command.kind) {
    case 'add':
      return withCollection(doc, command.collection, (items) =>
        items.filter((it) => it.id !== command.item.id),
      );
    case 'delete':
      return withCollection(doc, command.collection, (items) => {
        const next = [...items];
        next.splice(Math.min(command.index, next.length), 0, command.item);
        return next;
      });
    case 'edit':
      return replaceItem(doc, command.collection, command.id, (it) => ({ ...it, ...command.before }) as Item);
    case 'move':
      return replaceItem(doc, command.collection, command.id, (it) => ({
        ...it,
        [poseKey(command.collection)]: command.before,
      }));
    case 'reshape-zone':
      return replaceItem(doc, 'zones', command.id, (it) => ({ ...it, polygon: command.before }));
    case 'rename':
      return replaceItem(doc, command.collection, command.to, (it) => ({ ...it, id: command.from }));
    case 'layout':
      return withLayoutSettings(doc, command.before);
    case 'batch':
      return [...command.commands].reverse().reduce(revertCommand, doc);
  }
}

/** Whether `command` can change where a link's ends are: a node moved, or a link's end re-pointed. */
function movesLinkEnds(command: EditorCommand): boolean {
  if (command.kind === 'batch') return command.commands.some(movesLinkEnds);
  if (command.kind === 'move') return command.collection === 'nodes';
  return command.kind === 'edit' && command.collection === 'links' && ('from' in command.after || 'to' in command.after);
}

/**
 * `command` with every curved link whose ends it moves following them, in the same batch so undo
 * takes them back together: a node the link joins moved, or the link was re-pointed to another
 * node. A curve keeps its shape, turned and scaled onto its new ends by the kernel (ADR-096):
 * without this the curve would stay on its old ends and the save would refuse the layout. Every
 * edit goes through here, from the canvas, the cards or an alignment. A curve the command itself
 * sets is left as set, and one that cannot follow (its new ends are one point) is left as it was,
 * for the save to say so.
 */
export function withFollowingCurves(doc: OverlayDocument, command: EditorCommand): EditorCommand {
  if (!movesLinkEnds(command)) return command;
  const after = applyCommand(doc, command);
  const was = new Map(doc.nodes.map((n) => [n.id, n.position]));
  const now = new Map(after.nodes.map((n) => [n.id, n.position]));
  const samePlace = (a: OverlayPose | undefined, b: OverlayPose | undefined) => !!a && !!b && a.x === b.x && a.y === b.y;
  const follow = after.links.flatMap((link): EditorCommand[] => {
    const before = doc.links.find((l) => l.id === link.id);
    if (!link.trajectory || !before || before.trajectory !== link.trajectory) return [];
    const from = now.get(link.from);
    const to = now.get(link.to);
    if (samePlace(was.get(before.from), from) && samePlace(was.get(before.to), to)) return [];
    const trajectory = from && to ? curveOnEnds(link.trajectory, from, to) : null;
    if (!trajectory) return [];
    return [{ kind: 'edit', collection: 'links', id: link.id, before: { trajectory: link.trajectory }, after: { trajectory } }];
  });
  return follow.length === 0 ? command : { kind: 'batch', commands: [command, ...follow] };
}

/**
 * Whether running the command must rebuild the canvas features. Adds, deletes, renames, moves and
 * reshapes change geometry or the feature set; a property edit only restyles, and a layout value
 * draws nothing. Link lines are rebuilt from the document on every change regardless.
 */
export function affectsGeometry(command: EditorCommand): boolean {
  if (command.kind === 'batch') return command.commands.some(affectsGeometry);
  return command.kind !== 'edit' && command.kind !== 'layout';
}

/**
 * Deletes one node together with its links and detaches it from the ports that use it as contact
 * node, as one batch. Each delete's index is computed on the document with the earlier deletes
 * applied, so revert restores the exact positions.
 *
 * Ports are kept (see ADR-066): a port belongs to the instance or the site, and the node is only
 * where a robot stands to work it. Without the node the port is left with no contact node (in the
 * tray), and an enabled port without one fails the promotion gate. Links belong between two
 * nodes, so they go too.
 */
export function deleteNodeCommand(doc: OverlayDocument, node: OverlayNode): EditorCommand {
  const commands: EditorCommand[] = [];
  let working = doc;
  for (;;) {
    const idx = working.links.findIndex((l) => l.from === node.id || l.to === node.id);
    if (idx < 0) break;
    const command: EditorCommand = {
      kind: 'delete',
      collection: 'links',
      item: working.links[idx],
      index: idx,
    };
    commands.push(command);
    working = applyCommand(working, command);
  }
  for (const port of working.ports) {
    if (port.node_id === node.id) {
      const command: EditorCommand = {
        kind: 'edit',
        collection: 'ports',
        id: port.id,
        before: { node_id: node.id },
        after: { node_id: undefined },
      };
      commands.push(command);
      working = applyCommand(working, command);
    }
  }
  commands.push({
    kind: 'delete',
    collection: 'nodes',
    item: node,
    index: working.nodes.findIndex((n) => n.id === node.id),
  });
  return commands.length === 1 ? commands[0] : { kind: 'batch', commands };
}

/**
 * Deletes one equipment placement. The unit port references it brought are deleted with it (the
 * instance's own ports stay in master data); physical ports that name it as owner only lose
 * their `equip_id`.
 *
 * Physical ports are kept because they belong to their contact node, but a leftover `equip_id`
 * naming a deleted placement makes the server reject the save. Revert restores the placement
 * together with the ports' ownership and the reference ports.
 */
export function deleteEquipmentCommand(
  doc: OverlayDocument,
  equipment: OverlayEquipment,
): EditorCommand {
  const commands: EditorCommand[] = [];
  let working = doc;

  for (;;) {
    const idx = working.ports.findIndex((p) => p.equip_id === equipment.id && isUnitPort(p));
    if (idx < 0) break;
    const command: EditorCommand = {
      kind: 'delete',
      collection: 'ports',
      item: working.ports[idx],
      index: idx,
    };
    commands.push(command);
    working = applyCommand(working, command);
  }
  for (const port of working.ports) {
    if (port.equip_id === equipment.id) {
      const command: EditorCommand = {
        kind: 'edit',
        collection: 'ports',
        id: port.id,
        before: { equip_id: equipment.id },
        after: { equip_id: undefined },
      };
      commands.push(command);
      working = applyCommand(working, command);
    }
  }

  commands.push({
    kind: 'delete',
    collection: 'equipments',
    item: equipment,
    index: working.equipments.findIndex((e) => e.id === equipment.id),
  });

  return commands.length === 1 ? commands[0] : { kind: 'batch', commands };
}

export type LinkEnd = 'from' | 'to';

/** Delta for one link end. A computed key would lose TS's pairing with `Partial<OverlayLink>`. */
export function linkEndPatch(end: LinkEnd, nodeId: string): Partial<OverlayLink> {
  return end === 'from' ? { from: nodeId } : { to: nodeId };
}

/** Whether the collection already has this id; the duplicate check for an id change. */
export function isIdTaken(doc: OverlayDocument, collection: CollectionKey, id: string): boolean {
  return (doc[collection] as { id: string }[]).some((it) => it.id === id);
}

/**
 * Id change as a batch. Links (from, to) and ports (contact node) point at node ids, so those
 * references are updated too; link and zone ids have no references. Callers reject duplicates
 * first with `isIdTaken`: with two items sharing an id, `edit` would change both.
 */
export function renameCommand(
  doc: OverlayDocument,
  collection: CollectionKey,
  from: string,
  to: string,
): EditorCommand {
  const commands: EditorCommand[] = [{ kind: 'rename', collection, from, to }];
  if (collection === 'nodes') {
    for (const link of doc.links) {
      if (link.from !== from && link.to !== from) continue;
      commands.push({
        kind: 'edit',
        collection: 'links',
        id: link.id,
        before: { from: link.from, to: link.to },
        after: { from: link.from === from ? to : link.from, to: link.to === from ? to : link.to },
      });
    }
    for (const port of doc.ports) {
      if (port.node_id !== from) continue;
      commands.push({
        kind: 'edit',
        collection: 'ports',
        id: port.id,
        before: { node_id: from },
        after: { node_id: to },
      });
    }
  }
  return commands.length === 1 ? commands[0] : { kind: 'batch', commands };
}

/**
 * Deletes every selected item as one command (one user action = one history entry). Nodes and
 * equipment use their dedicated commands, which take dependants along, and each next item is
 * looked up in the document with the earlier deletes applied (a link between two deleted nodes
 * is already gone after the first). Ids missing from the document are skipped.
 */
export function deleteItemsCommand(
  doc: OverlayDocument,
  collection: CollectionKey,
  ids: readonly string[],
): EditorCommand | null {
  const commands: EditorCommand[] = [];
  let working = doc;
  for (const id of ids) {
    const items = working[collection] as Item[];
    const index = items.findIndex((it) => it.id === id);
    if (index < 0) continue;
    const item = items[index];
    const command: EditorCommand =
      collection === 'nodes'
        ? deleteNodeCommand(working, item as OverlayNode)
        : collection === 'equipments'
          ? deleteEquipmentCommand(working, item as OverlayEquipment)
          : // Collection and item type match above; the cast narrows the union.
            ({ kind: 'delete', collection, item, index } as EditorCommand);
    commands.push(command);
    working = applyCommand(working, command);
  }
  if (commands.length === 0) return null;
  return commands.length === 1 ? commands[0] : { kind: 'batch', commands };
}

/** Next level number on a node: one above the highest level among its ports. */
export function nextPortLevel(doc: OverlayDocument, nodeId: string): number {
  const levels = doc.ports.filter((p) => p.node_id === nodeId).map((p) => p.level ?? 0);
  return levels.length === 0 ? 1 : Math.max(...levels) + 1;
}

/** Ports on `nodeId`, lowest level first (ports without a level last). */
export function portsOnNode(doc: OverlayDocument, nodeId: string): OverlayPort[] {
  return doc.ports
    .filter((p) => p.node_id === nodeId)
    .sort((a, b) => (a.level ?? Infinity) - (b.level ?? Infinity));
}

/** Kind prefix of new ids, following the demo world naming (`N-…`, `L-…`, `Z-…`, `P-…`, `EQ-…`). */
const ID_PREFIX: Record<CollectionKey, string> = {
  zones: 'Z',
  nodes: 'N',
  links: 'L',
  ports: 'P',
  equipments: 'EQ',
};

/**
 * Id for a newly placed item: kind prefix + three-digit serial (`N-017`). The serial follows the
 * highest one among ids of that shape in the document and skips ids already taken by hand-named
 * items. Gaps are not refilled, but deleting the highest serial frees that number again.
 */
export function nextItemId(doc: OverlayDocument, collection: CollectionKey): string {
  const prefix = ID_PREFIX[collection];
  const pattern = new RegExp(`^${prefix}-([0-9]+)$`);
  const items = doc[collection] as { id: string }[];
  let n = items.reduce((max, it) => Math.max(max, Number(pattern.exec(it.id)?.[1] ?? 0)), 0) + 1;
  const id = (k: number) => `${prefix}-${String(k).padStart(3, '0')}`;
  while (isIdTaken(doc, collection, id(n))) n += 1;
  return id(n);
}

/** Short id for display: the first 8 characters of a legacy UUID, readable ids as is. */
export function shortId(id: string): string {
  return /^[0-9a-f]{8}-[0-9a-f]{4}-/i.test(id) ? id.slice(0, 8) : id;
}
