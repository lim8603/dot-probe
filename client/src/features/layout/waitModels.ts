/**
 * Which robot models may wait on a wait node, read the way the fleet reads it (ADR-104).
 *
 * A wait node is a service point or a node inside a wait zone in use; a zone that is off keeps its
 * area and loses its rules. A node's own list comes first, else the union of the lists of every
 * wait zone in use it stands in, else every model. The editor shows the same value the fleet will
 * use, so a site does not trust a setting the fleet reads otherwise.
 */
import { type OverlayDocument, type OverlayNode, type OverlayZone, type Vertex } from './overlayTypes';

/**
 * Point-in-polygon by ray casting, the same test as probe-world `Polygon::contains_point`, so a
 * node on a zone's edge falls on the side the fleet puts it.
 */
function inside(x: number, y: number, ring: readonly Vertex[]): boolean {
  let hit = false;
  for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
    const [xi, yi] = ring[i];
    const [xj, yj] = ring[j];
    if (yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) hit = !hit;
  }
  return hit;
}

/** The wait zones in use that `node` stands in. */
export function waitZonesOf(doc: OverlayDocument, node: OverlayNode): OverlayZone[] {
  return doc.zones.filter(
    (zone) =>
      zone.taxonomy === 'wait' && zone.enabled !== false && inside(node.position.x, node.position.y, zone.polygon),
  );
}

export function isWaitNode(doc: OverlayDocument, node: OverlayNode): boolean {
  return node.service_point === true || waitZonesOf(doc, node).length > 0;
}

/** The model list a wait node follows and where it comes from; `all` = no list limits it. */
export type WaitModelsInForce =
  | { source: 'node'; models: string[] }
  | { source: 'zones'; models: string[]; zones: OverlayZone[] }
  | { source: 'all' };

export function waitModelsInForce(doc: OverlayDocument, node: OverlayNode): WaitModelsInForce {
  if (node.wait_models?.length) return { source: 'node', models: node.wait_models };
  const zones = waitZonesOf(doc, node).filter((zone) => zone.wait_models?.length);
  if (zones.length === 0) return { source: 'all' };
  return { source: 'zones', models: [...new Set(zones.flatMap((zone) => zone.wait_models ?? []))], zones };
}

/** The nodes inside `zone` that keep a list of their own, and so do not follow the zone's. */
export function nodesWithOwnWaitModels(doc: OverlayDocument, zone: OverlayZone): OverlayNode[] {
  return doc.nodes.filter(
    (node) => node.wait_models?.length && inside(node.position.x, node.position.y, zone.polygon),
  );
}
