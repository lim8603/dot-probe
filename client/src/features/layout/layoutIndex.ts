import type {
  OverlayDocument,
  OverlayEquipment,
  OverlayLink,
  OverlayNode,
  OverlayPort,
  OverlayZone,
} from './overlayTypes';

/** Lookups the map's style functions need, built once per document. */
export interface LayoutIndex {
  zones: Map<string, OverlayZone>;
  nodes: Map<string, OverlayNode>;
  links: Map<string, OverlayLink>;
  /** Links whose reverse partner exists; both of a pair are drawn shifted apart. */
  paired: Set<string>;
  /** Ports of each contact node, in document order. Nodes without ports are absent. */
  portsByNode: Map<string, OverlayPort[]>;
  equipments: Map<string, OverlayEquipment>;
}

const cache = new WeakMap<OverlayDocument, LayoutIndex>();

/**
 * Returns the lookups for `doc`.
 *
 * Style functions run once per feature on every repaint, so searching the document's arrays there
 * costs the square of the object count (a link looks up itself and its reverse partner among all
 * links). Documents are replaced, never edited in place, so the identity of `doc` is the cache key.
 */
export function layoutIndex(doc: OverlayDocument): LayoutIndex {
  const hit = cache.get(doc);
  if (hit) return hit;
  const byId = <T extends { id: string }>(items: T[]) => new Map(items.map((item) => [item.id, item]));
  const ends = new Set(doc.links.map((l) => `${l.from}\u0000${l.to}`));
  const portsByNode = new Map<string, OverlayPort[]>();
  for (const port of doc.ports) {
    if (!port.node_id) continue;
    const onNode = portsByNode.get(port.node_id);
    if (onNode) onNode.push(port);
    else portsByNode.set(port.node_id, [port]);
  }
  const index: LayoutIndex = {
    zones: byId(doc.zones),
    nodes: byId(doc.nodes),
    links: byId(doc.links),
    paired: new Set(doc.links.filter((l) => ends.has(`${l.to}\u0000${l.from}`)).map((l) => l.id)),
    portsByNode,
    equipments: byId(doc.equipments),
  };
  cache.set(doc, index);
  return index;
}
