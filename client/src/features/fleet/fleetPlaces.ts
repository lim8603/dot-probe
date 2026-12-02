/**
 * The places the running fleet lets a move end at, read from the layout and the runtime overrides
 * by the fleet's own rules (`WorldContext::place_node` and the usable-port filter in
 * `servers/fleet/src/fleet_core.rs`). A screen that offers a place to send a robot to offers these
 * only, so the fleet's refusal is not the first the person hears of a place it will not take.
 */
import { portEnabled, type OverlayDocument } from '../layout/overlayTypes';
import { effectiveEnabled, type OverrideMap } from './useSolutionOverrides';

/** Point-in-polygon by ray casting, as the fleet tests a node against a zone's outline. */
export function pointInPolygon(x: number, y: number, ring: readonly (readonly number[])[]): boolean {
  let inside = false;
  for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
    const [xi, yi] = ring[i];
    const [xj, yj] = ring[j];
    const straddles = yi > y !== yj > y;
    if (straddles && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) inside = !inside;
  }
  return inside;
}

/** A place a robot can be sent to: a port or a node id, with the node it stands on there. */
export interface StandPlace {
  id: string;
  name: string | null;
  /** The route node the robot stands on: the node itself, or the port's contact node. */
  node: string;
}

/**
 * The ports and nodes a move other than a charge may end at, ports first. A node is one when it is
 * switched on, not drawn no-stop or charging-only, and outside every safety zone in force. A port
 * is one when it, its equipment and its contact node are on and that node is one.
 */
export function standPlaces(doc: OverlayDocument, overrides: OverrideMap): StandPlace[] {
  const safety = doc.zones.filter(
    (z) => z.taxonomy === 'safety' && effectiveEnabled(overrides, 'zone', z.id, z.enabled ?? true),
  );
  const endsMoves = new Set(
    doc.nodes
      .filter(
        (n) =>
          effectiveEnabled(overrides, 'node', n.id, n.enabled ?? true) &&
          !n.constraints.includes('no-stop') &&
          !n.constraints.includes('charging-only') &&
          !safety.some((z) => pointInPolygon(n.position.x, n.position.y, z.polygon)),
      )
      .map((n) => n.id),
  );
  const equipmentOn = new Map(doc.equipments.map((e) => [e.id, e.enabled ?? true]));
  const ports = doc.ports.flatMap((p) => {
    const node = p.node_id;
    if (!node || !endsMoves.has(node)) return [];
    if (!effectiveEnabled(overrides, 'port', p.id, portEnabled(p))) return [];
    const equip = p.equip_id;
    if (equip && !effectiveEnabled(overrides, 'equipment', equip, equipmentOn.get(equip) ?? true)) return [];
    return [{ id: p.id, name: p.label ?? null, node }];
  });
  const nodes = doc.nodes
    .filter((n) => endsMoves.has(n.id))
    .map((n) => ({ id: n.id, name: n.label ?? null, node: n.id }));
  return [...ports, ...nodes];
}

/**
 * The node an order's own destination was planned to: a port's contact node, otherwise the id
 * itself. The fleet planned the drive when the order came in, so a port switched off since still
 * names the node the robot was driving to.
 */
export function plannedNode(doc: OverlayDocument, place: string): string {
  return doc.ports.find((p) => p.id === place)?.node_id ?? place;
}

/**
 * A port or node id as a person reads it: the port's name, else the node's, else the id itself. A
 * port is looked up first, as the fleet resolves a place.
 */
export function placeLabel(doc: OverlayDocument | null, place: string): string {
  if (!doc) return place;
  return doc.ports.find((p) => p.id === place)?.label ?? doc.nodes.find((n) => n.id === place)?.label ?? place;
}

/**
 * Where a robot's route starts and ends: the fleet routes a task from the node the robot set out
 * from, so the chain's first node is where this drive began and its last where it goes. An end on a
 * port's node reads as the port, which is the place a person knows; a plain node reads by its name,
 * else its id. A route names nodes only, so a node carrying two ports reads as both. `from` is
 * `null` for a route of one node, or one that ends where it began, and both are `null` for no route.
 */
export function routeEnds(
  doc: OverlayDocument | null,
  route: readonly string[],
): { from: string | null; to: string | null } {
  if (route.length === 0) return { from: null, to: null };
  const name = (id: string) => {
    const ports = doc?.ports.filter((p) => p.node_id === id) ?? [];
    if (ports.length > 0) return ports.map((p) => p.label ?? p.id).join(' · ');
    return doc?.nodes.find((n) => n.id === id)?.label ?? id;
  };
  const first = route[0];
  const last = route[route.length - 1];
  return { from: first === last ? null : name(first), to: name(last) };
}

/**
 * Whether sending the robot to `place` completes the order: the fleet completes it when the robot
 * ends on the node the order's own drive was planned to, so a port and its contact node, or two
 * ports on one node, are the same destination. Without the layout, only the same id is.
 */
export function endsAtDestination(
  doc: OverlayDocument,
  places: readonly StandPlace[],
  place: string,
  destination: string | null,
): boolean {
  if (place === '' || destination === null) return false;
  const picked = places.find((p) => p.id === place);
  return picked ? picked.node === plannedNode(doc, destination) : place === destination;
}

/**
 * The start the follow view's task card shows above the destination, or `null` for none: only
 * while the robot drives somewhere. Whether the start and the end are one place is settled by node
 * in `routeEnds`; two places may share a name, so the names are not compared again here.
 */
export function shownOrigin(origin: string | null, moving: boolean): string | null {
  return moving ? origin : null;
}
