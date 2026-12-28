/**
 * Which robot models may wait on a wait node, read the way the fleet reads it (ADR-104).
 *
 * A wait node is a service point or a node inside a wait zone in use; a zone that is off keeps its
 * area and loses its rules. A node's own list comes first, else the union of the lists of every
 * wait zone in use it stands in, else every model. The editor shows the same value the fleet will
 * use, so a site does not trust a setting the fleet reads otherwise.
 */
import { type OverlayDocument, type OverlayNode, type OverlayZone } from './overlayTypes';
import { outlineContains } from './zoneArea';

/** The wait zones in use that `node` stands in. */
function waitZonesOf(doc: OverlayDocument, node: OverlayNode): OverlayZone[] {
  return doc.zones.filter(
    (zone) =>
      zone.taxonomy === 'wait' && zone.enabled !== false && outlineContains(zone.polygon, node.position.x, node.position.y),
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
    (node) => node.wait_models?.length && outlineContains(zone.polygon, node.position.x, node.position.y),
  );
}
