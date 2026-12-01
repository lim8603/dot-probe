import {
  PORT_DIRECTIONS,
  type PortDirection,
  type ContactOffset,
  isPortDirection,
  offsetOf,
} from '../../components/master/equipmentPortList';

/**
 * Overlay document types and the zone taxonomy (ADR-020).
 *
 * The server contract is one document, `GET/PUT /solutions/{id}/overlay`. Its `data` is an open
 * envelope holding zones, nodes, links, ports and equipment placements. Keys this client does not
 * know must survive a save: values a form cannot see are kept as they were.
 *
 * Node, link, port and equipment shapes follow the canonical entities in
 * `core/probe-world/src/entity.rs` (RouteNode, RouteLink, Port, Equipment), so composing the
 * overlay into World IR needs no field mapping. Zones are the exception and keep their `name` /
 * `taxonomy` shape.
 */

/**
 * The six operational taxonomy values; same order and values as the server's
 * `overlays::ZONE_TAXONOMY`.
 */
export const ZONE_TAXONOMY = [
  'work',
  'route',
  'restricted',
  'charge',
  'wait',
  'safety',
] as const;

export type ZoneTaxonomy = (typeof ZONE_TAXONOMY)[number];

export function isZoneTaxonomy(value: unknown): value is ZoneTaxonomy {
  return typeof value === 'string' && (ZONE_TAXONOMY as readonly string[]).includes(value);
}

/** Polygon vertex, in the same metre plane as the background. */
export type Vertex = [number, number];

/** probe-world `Pose`; `theta` is counterclockwise radians (math convention). */
export interface OverlayPose {
  x: number;
  y: number;
  theta: number;
}

/**
 * Design-time enabled flag, shared by all five object kinds (ADR-066, ADR-068). Absent means
 * enabled, and enabled is not written to the saved envelope (server and IR share the default).
 * Disabling is not deleting: the object stays and only drops out of rules, traffic, stopping and
 * handover.
 *
 * Ports alone have two layers: a port's `enabled` is this placement's override, and the
 * instance's design value arrives separately as read-only `equipment_enabled`. `portEnabled`
 * resolves the effective value.
 */
export interface Switchable {
  enabled?: boolean;
}

export interface OverlayZone extends Switchable {
  id: string;
  name: string;
  taxonomy: ZoneTaxonomy;
  /** At least 3 vertices (same rule as the server's 422 check); the closing point is not repeated. */
  polygon: Vertex[];
  /**
   * For a `wait` zone, the robot model ids that may wait on its nodes; a node's own list comes
   * first. Absent = every model. See ADR-104.
   */
  wait_models?: string[];
}

/** probe-world `RouteNode`; `position` is a pose, including the node's heading. */
export interface OverlayNode extends Switchable {
  id: string;
  label?: string;
  position: OverlayPose;
  constraints: string[];
  /**
   * Service point (probe-world `RouteNode.service_point`): where idle robots park and where
   * software updates stop a robot. Only `true` is stored (absent = no). Counted by the promotion
   * gate check `wait_nodes_enough`.
   */
  service_point?: boolean;
  /**
   * The robot model ids that may wait here when this is a wait node. Absent = the list of the wait
   * zone the node stands in, else every model. See ADR-104.
   */
  wait_models?: string[];
  /**
   * Metres from this node within which a robot counts as having reached it. Absent = the
   * overlay's top-level `node_arrival_radius`, else 0.2 m. See ADR-094.
   */
  arrival_radius?: number;
}

/**
 * probe-world `LinkDrive`: how a robot drives a link. Absent fields take the defaults (facing
 * along the link, turning allowed, ordinary arrival). See ADR-094.
 */
export interface OverlayLinkDrive {
  /** Radians: relative to the direction of travel (`tangential`) or in the map frame (`global`). */
  orientation?: number;
  orientation_type?: 'tangential' | 'global';
  /** Whether the robot may turn on the spot at the link's start. */
  rotation_allowed?: boolean;
  /** Precise mode: slow approach and a millimetre stop at the link's end. */
  precise?: boolean;
}

/** One control point of a link's curve; a weight of 1 when absent. */
export interface OverlayControlPoint {
  x: number;
  y: number;
  weight?: number;
}

/**
 * A link's curve (ADR-096): a clamped NURBS, the shape VDA5050 edges carry as their trajectory.
 * It starts on the link's `from` node and ends on its `to` node; the server checks the rest.
 */
export interface OverlayTrajectory {
  degree: number;
  knot_vector: number[];
  control_points: OverlayControlPoint[];
}

/**
 * probe-world `RouteLink`: one direction, from → to (ADR-072). Two-way traffic is a second,
 * reverse link.
 */
export interface OverlayLink extends Switchable {
  id: string;
  from: string;
  to: string;
  speed_limit?: number;
  cost?: number;
  /** Measured lane width (m). When absent the promotion gate measures from the background walls. */
  width?: number;
  drive?: OverlayLinkDrive;
  /** Absent = the straight line between its nodes. */
  trajectory?: OverlayTrajectory;
}

/**
 * Load pass-through side and position relative to the equipment origin. Their definitions live
 * in master data (`equipmentPortList`) because both are instance values (ADR-066). They are
 * re-exported so overlay parsing reads the same vocabulary; two parsers would leave values the
 * instance saved unreadable in the editor.
 */
export { PORT_DIRECTIONS, isPortDirection };
export type { PortDirection };
/**
 * probe-world `ContactOffset`: where a port sits from its contact node in mm, `x` into the dock along
 * the entry link, `y` to its left, `z` from the contact node's floor up to the load surface (ADR-094).
 */
export type OverlayPortOffset = ContactOffset;

/**
 * probe-world `Port`: a place where the site hands loads over (no workspace polygon here).
 *
 * `node_id` is the contact node, the route node a robot stands on to work the port. It is
 * optional (ADR-066): placing an instance brings its ports without nodes (the tray) and a person
 * assigns them; the promotion gate rejects an enabled port without one. Several ports pointing
 * at the same node is normal: levels 1 and 2 of a multi-level rack share x and y, and nodes have
 * no z.
 *
 * With `equipment_port_id` the port is a unit port reference: label, level, comm id, protocol,
 * direction and contact offset are read-only values the server fills from the instance on GET and
 * strips on save. The placement owns only the contact node and the enabled override (ADR-066).
 * Without it the port is physical-only and carries its own values.
 */
export interface OverlayPort extends Switchable {
  id: string;
  label?: string;
  node_id?: string;
  /** Order within the node's stack (lower level first). Absent for a single port. */
  level?: number;
  /**
   * Load pass-through side. Absent means `Both`, the canonical default. On a reference port this
   * is the instance's value (ADR-066): it shares an axis with the protocol's direction, so a
   * separate placement value would let the two diverge.
   */
  direction?: PortDirection;
  /**
   * Owning equipment = id of an equipment placement in the same overlay (ADR-060). Absent means a
   * physical-only port: not a missing value but a statement that it is not a direct
   * communication target.
   */
  equip_id?: string;
  /**
   * Port key on the instance the owning placement points at (`equipments.ports[].id`); present on
   * reference ports.
   */
  equipment_port_id?: string;
  /**
   * Comm id: the address a robot uses to name this port over radio (RF) (ADR-061: the comm id lives
   * on the port). Meaningful only when the owner's protocol medium is RF; with IR, facing each
   * other is the address. An empty comm id on an RF port is a warning, not a save refusal. On a
   * reference port it is the instance's value.
   */
  comm_id?: string;
  /**
   * Where the port sits from its contact node, in mm (ADR-094). On a reference port it is the
   * instance's value (ADR-066); the port card edits it and the editor writes it back to the instance
   * on save (`unitPortChanges`).
   */
  contact_offset?: OverlayPortOffset;
  /**
   * Whether the instance senses a payload at this port (ADR-085), read from the instance; the
   * editor does not change it.
   */
  senses_payload?: boolean;
  /**
   * Protocol this port uses to talk to robots (ADR-063). On a reference port it is read from the
   * instance; absent means a physical-only port. The editor does not change it.
   */
  direct_comm?: OverlayDirectComm;
  /**
   * The instance's enabled design value, read-only (ADR-066). Named apart from `enabled` because,
   * under the same name, the screen sending it back would freeze the derived value into a
   * placement override.
   */
  equipment_enabled?: boolean;
}

/**
 * Whether the port references an instance port (`equipment_port_id`), so its instance-owned
 * values come from master data.
 */
export function isUnitPort(port: OverlayPort): boolean {
  return typeof port.equipment_port_id === 'string' && port.equipment_port_id.length > 0;
}

/**
 * Effective enabled value of a port: placement override ?? instance design value ?? enabled
 * (ADR-066; same rule as the server's `overlays::port_enabled`).
 */
export function portEnabled(port: OverlayPort): boolean {
  return port.enabled ?? port.equipment_enabled ?? true;
}

/**
 * A port's protocol reference (ADR-063): the inlet and outlet of one equipment may use different
 * protocols. The value belongs to the instance's port; the placement only reads it from GET,
 * and it is edited in equipment master data. `protocol_*` are derived by the server from the
 * protocol, and none of this goes into the saved envelope.
 */
export interface OverlayDirectComm {
  protocol_id: string;
  /** Stage index → seconds. Empty = the protocol defaults. */
  timeout_overrides?: Record<string, number>;
  /** Who runs the handshake; absent = the robot (see ADR-085). */
  executor?: 'robot' | 'fleet';
  /** How many times a failure before the transfer may start over; absent = never. */
  retries?: number;
  /** How long one pause of the equipment may hold a step up, s; absent or null = the robot's own limit. */
  pause_limit_s?: number | null;
  protocol_name?: string;
  protocol_medium?: string;
  protocol_version?: number;
  protocol_stage_count?: number;
  protocol_is_system?: boolean;
}

/**
 * probe-world `Equipment` placement (ADR-062).
 *
 * With `equipment_id` the placement points at a master data instance: `label`, `equipment_type`,
 * `properties`, `type_name`, `manufacturer_id` and `type_is_system` are read-only values the server
 * fills on GET from the instance and its type, and `serializeOverlay` strips them on save (the
 * overlay holds only the reference). Without it the placement is a legacy one from the IR:
 * `equipment_type` is a kind string kept as is even outside the known list, and `properties` is
 * carried unparsed.
 */
export interface OverlayEquipment extends Switchable {
  id: string;
  /** Master data instance id (`equipments.id`). Absent on a legacy placement. */
  equipment_id?: string;
  label?: string;
  equipment_type: string;
  pose: OverlayPose;
  properties?: unknown;
  /** Derived (read-only, from server GET); present only with `equipment_id`. */
  type_name?: string;
  manufacturer_id?: string | null;
  type_is_system?: boolean;
}

// The derived keys inside `direct_comm` are read-only; the saved envelope strips `direct_comm`
// whole, so they need no key list of their own.

function parseDirectComm(raw: unknown): { direct_comm?: OverlayDirectComm } {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return {};
  const dc = raw as Record<string, unknown>;
  if (typeof dc.protocol_id !== 'string' || !dc.protocol_id) return {};
  const out: OverlayDirectComm = { protocol_id: dc.protocol_id };
  if (dc.timeout_overrides && typeof dc.timeout_overrides === 'object' && !Array.isArray(dc.timeout_overrides)) {
    const overrides: Record<string, number> = {};
    for (const [stage, seconds] of Object.entries(dc.timeout_overrides as Record<string, unknown>)) {
      if (typeof seconds === 'number' && Number.isFinite(seconds)) overrides[stage] = seconds;
    }
    if (Object.keys(overrides).length) out.timeout_overrides = overrides;
  }
  if (dc.executor === 'robot' || dc.executor === 'fleet') out.executor = dc.executor;
  if (typeof dc.retries === 'number' && Number.isInteger(dc.retries) && dc.retries > 0) out.retries = dc.retries;
  if (typeof dc.pause_limit_s === 'number' && Number.isInteger(dc.pause_limit_s) && dc.pause_limit_s > 0) {
    out.pause_limit_s = dc.pause_limit_s;
  }
  if (typeof dc.protocol_name === 'string') out.protocol_name = dc.protocol_name;
  if (typeof dc.protocol_medium === 'string') out.protocol_medium = dc.protocol_medium;
  if (typeof dc.protocol_version === 'number') out.protocol_version = dc.protocol_version;
  if (typeof dc.protocol_stage_count === 'number') out.protocol_stage_count = dc.protocol_stage_count;
  if (typeof dc.protocol_is_system === 'boolean') out.protocol_is_system = dc.protocol_is_system;
  return { direct_comm: out };
}

/**
 * Keys the server fills from the instance port; not written into a reference port's saved
 * envelope. `enabled` is not among them: it is this placement's override.
 */
const DERIVED_PORT_KEYS = [
  'label',
  'level',
  'comm_id',
  'direction',
  'contact_offset',
  'senses_payload',
  'direct_comm',
  'equipment_enabled',
] as const;

/** Keys the server fills from the instance and its type; not written into the saved envelope. */
const DERIVED_EQUIPMENT_KEYS = [
  'label',
  'equipment_type',
  'properties',
  'type_name',
  'manufacturer_id',
  'type_is_system',
] as const;

/**
 * Overlay document. Keys other than the five known collections are carried unparsed and returned
 * on save, so overlay kinds this client does not know are not erased.
 */
export interface OverlayDocument {
  zones: OverlayZone[];
  nodes: OverlayNode[];
  links: OverlayLink[];
  ports: OverlayPort[];
  equipments: OverlayEquipment[];
  /** Original keys other than the five collections (which the server may already hold). */
  preserved: Record<string, unknown>;
}

export const EMPTY_OVERLAY: OverlayDocument = {
  zones: [],
  nodes: [],
  links: [],
  ports: [],
  equipments: [],
  preserved: {},
};

/** The node arrival radius a layout without its own uses, metres (probe-world `DEFAULT_NODE_ARRIVAL_RADIUS_M`). */
export const DEFAULT_ARRIVAL_RADIUS_M = 0.2;

/**
 * Values that belong to the whole layout rather than to one item. They sit at the top level of the
 * overlay, so the editor model keeps them in `preserved`; a key set to `undefined` is left out.
 */
export interface LayoutSettings {
  /** Metres within which a robot counts as at a node that sets no `arrival_radius`. See ADR-094. */
  node_arrival_radius?: number;
}

/** Metres within which a robot counts as at nodes without their own radius in this layout. */
export function layoutArrivalRadius(doc: OverlayDocument): number {
  const radius = doc.preserved.node_arrival_radius;
  return typeof radius === 'number' ? radius : DEFAULT_ARRIVAL_RADIUS_M;
}

function parseArray<T>(raw: unknown, parse: (item: unknown) => T[]): T[] {
  return Array.isArray(raw) ? raw.flatMap(parse) : [];
}

/** Converts the server's open `data` into the editor model. Malformed items are dropped silently. */
export function parseOverlay(data: unknown): OverlayDocument {
  if (!data || typeof data !== 'object' || Array.isArray(data)) return EMPTY_OVERLAY;
  const {
    zones: rawZones,
    nodes: rawNodes,
    links: rawLinks,
    ports: rawPorts,
    equipments: rawEquipments,
    ...preserved
  } = data as Record<string, unknown>;

  const nodes = parseArray(rawNodes, parseNode);
  const nodeIds = new Set(nodes.map((n) => n.id));
  return {
    zones: parseArray(rawZones, parseZone),
    nodes,
    // A dangling link (unknown node) cannot be drawn. The server rejects it with 422, but documents
    // written elsewhere may arrive, so reading drops it leniently.
    links: parseArray(rawLinks, parseLink).filter((l) => nodeIds.has(l.from) && nodeIds.has(l.to)),
    ports: parseArray(rawPorts, parsePort),
    equipments: parseArray(rawEquipments, parseEquipment),
    preserved,
  };
}

function parseZone(raw: unknown): OverlayZone[] {
  if (!raw || typeof raw !== 'object') return [];
  const z = raw as Record<string, unknown>;
  if (typeof z.id !== 'string' || !z.id) return [];
  if (!isZoneTaxonomy(z.taxonomy)) return [];
  if (!Array.isArray(z.polygon)) return [];
  const polygon = z.polygon.flatMap((point): Vertex[] =>
    Array.isArray(point) && point.length === 2 && point.every((n) => typeof n === 'number')
      ? [[point[0], point[1]] as Vertex]
      : [],
  );
  if (polygon.length < 3) return [];
  return [
    {
      ...unreadKeys(z, ZONE_KEYS),
      id: z.id,
      name: typeof z.name === 'string' ? z.name : '',
      taxonomy: z.taxonomy,
      polygon,
      ...parseWaitModels(z.wait_models),
      ...parseEnabled(z.enabled),
    },
  ];
}

/** A wait node's or wait zone's model list; kept only when it names at least one model. */
function parseWaitModels(raw: unknown): { wait_models?: string[] } {
  if (!Array.isArray(raw)) return {};
  const models = raw.filter((m): m is string => typeof m === 'string' && m !== '');
  return models.length > 0 ? { wait_models: models } : {};
}

function parsePose(raw: unknown): OverlayPose | null {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return null;
  const p = raw as Record<string, unknown>;
  if (typeof p.x !== 'number' || typeof p.y !== 'number') return null;
  return { x: p.x, y: p.y, theta: typeof p.theta === 'number' ? p.theta : 0 };
}

function parseLabel(raw: unknown): { label?: string } {
  return typeof raw === 'string' && raw ? { label: raw } : {};
}

/** Design-time enabled flag; kept only when boolean (absent = enabled). */
function parseEnabled(raw: unknown): { enabled?: boolean } {
  return typeof raw === 'boolean' ? { enabled: raw } : {};
}

/**
 * The keys of `item` its parser does not read, kept as they came: a save then returns what another
 * writer put on the item (a generator, a newer console) instead of silently dropping it.
 */
function unreadKeys(item: Record<string, unknown>, read: readonly string[]): Record<string, unknown> {
  return Object.fromEntries(Object.entries(item).filter(([key]) => !read.includes(key)));
}

const ZONE_KEYS = ['id', 'name', 'taxonomy', 'polygon', 'wait_models', 'enabled'];

const NODE_KEYS = ['id', 'label', 'position', 'constraints', 'service_point', 'wait_models', 'arrival_radius', 'enabled'];

/** `direction` is retired (ADR-072) and the server refuses it, so it is read here only to drop it. */
const LINK_KEYS = ['id', 'from', 'to', 'speed_limit', 'cost', 'width', 'drive', 'trajectory', 'enabled', 'direction'];

/** `offset` (from the equipment origin) is retired for `contact_offset` (ADR-094): read only to drop it. */
const PORT_KEYS = [
  'id',
  'offset',
  'label',
  'node_id',
  'level',
  'direction',
  'equip_id',
  'equipment_port_id',
  'comm_id',
  'contact_offset',
  'senses_payload',
  'direct_comm',
  'equipment_enabled',
  'enabled',
];

/** `direct_comm` moved to the port (ADR-063): an old placement's value is read only to drop it. */
const EQUIPMENT_KEYS = [
  'id',
  'equipment_id',
  'label',
  'equipment_type',
  'pose',
  'properties',
  'type_name',
  'manufacturer_id',
  'type_is_system',
  'enabled',
  'direct_comm',
];

function parseNode(raw: unknown): OverlayNode[] {
  if (!raw || typeof raw !== 'object') return [];
  const n = raw as Record<string, unknown>;
  if (typeof n.id !== 'string' || !n.id) return [];
  const position = parsePose(n.position);
  if (!position) return [];
  const constraints = Array.isArray(n.constraints)
    ? n.constraints.filter((c): c is string => typeof c === 'string')
    : [];
  return [
    {
      ...unreadKeys(n, NODE_KEYS),
      id: n.id,
      ...parseLabel(n.label),
      position,
      constraints,
      ...(n.service_point === true ? { service_point: true } : {}),
      ...parseWaitModels(n.wait_models),
      ...(typeof n.arrival_radius === 'number' ? { arrival_radius: n.arrival_radius } : {}),
      ...parseEnabled(n.enabled),
    },
  ];
}

function parseLink(raw: unknown): OverlayLink[] {
  if (!raw || typeof raw !== 'object') return [];
  const l = raw as Record<string, unknown>;
  if (typeof l.id !== 'string' || !l.id) return [];
  if (typeof l.from !== 'string' || !l.from || typeof l.to !== 'string' || !l.to) return [];
  return [
    {
      ...unreadKeys(l, LINK_KEYS),
      id: l.id,
      from: l.from,
      to: l.to,
      ...(typeof l.speed_limit === 'number' ? { speed_limit: l.speed_limit } : {}),
      ...(typeof l.cost === 'number' ? { cost: l.cost } : {}),
      ...(typeof l.width === 'number' ? { width: l.width } : {}),
      ...parseDrive(l.drive),
      ...parseTrajectory(l.trajectory),
      ...parseEnabled(l.enabled),
    },
  ];
}

const isNumber = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);

/** A link's curve when every field has the right type; nothing otherwise. */
function parseTrajectory(raw: unknown): { trajectory?: OverlayTrajectory } {
  if (!raw || typeof raw !== 'object') return {};
  const t = raw as Record<string, unknown>;
  if (!isNumber(t.degree) || !Array.isArray(t.knot_vector) || !Array.isArray(t.control_points)) return {};
  if (!t.knot_vector.every(isNumber)) return {};
  const points = t.control_points.flatMap((raw): OverlayControlPoint[] => {
    if (!raw || typeof raw !== 'object') return [];
    const p = raw as Record<string, unknown>;
    if (!isNumber(p.x) || !isNumber(p.y)) return [];
    return [{ x: p.x, y: p.y, ...(isNumber(p.weight) ? { weight: p.weight } : {}) }];
  });
  if (points.length !== t.control_points.length) return {};
  return { trajectory: { degree: t.degree, knot_vector: t.knot_vector, control_points: points } };
}

/** A link's drive, keeping only the fields of the right type; nothing when none is left. */
function parseDrive(raw: unknown): { drive?: OverlayLinkDrive } {
  if (!raw || typeof raw !== 'object') return {};
  const d = raw as Record<string, unknown>;
  const drive: OverlayLinkDrive = {
    ...(typeof d.orientation === 'number' ? { orientation: d.orientation } : {}),
    ...(d.orientation_type === 'tangential' || d.orientation_type === 'global'
      ? { orientation_type: d.orientation_type }
      : {}),
    ...(typeof d.rotation_allowed === 'boolean' ? { rotation_allowed: d.rotation_allowed } : {}),
    ...(typeof d.precise === 'boolean' ? { precise: d.precise } : {}),
  };
  return Object.keys(drive).length > 0 ? { drive } : {};
}

/** Offset; the single check lives in master data (kept only when all three axes are integers). */
/** Offset from the contact node (ADR-094): all three axes integers, or none. */
function parseContactOffset(raw: unknown): { contact_offset?: OverlayPortOffset } {
  const offset = offsetOf(raw);
  return offset ? { contact_offset: offset } : {};
}

function parsePort(raw: unknown): OverlayPort[] {
  if (!raw || typeof raw !== 'object') return [];
  const p = raw as Record<string, unknown>;
  if (typeof p.id !== 'string' || !p.id) return [];
  // The contact node is optional (ADR-066): without one the port sits in the tray.
  return [
    {
      ...unreadKeys(p, PORT_KEYS),
      id: p.id,
      ...parseLabel(p.label),
      ...(typeof p.node_id === 'string' && p.node_id ? { node_id: p.node_id } : {}),
      ...(typeof p.level === 'number' && Number.isInteger(p.level) ? { level: p.level } : {}),
      ...(isPortDirection(p.direction) ? { direction: p.direction } : {}),
      ...(typeof p.equip_id === 'string' && p.equip_id ? { equip_id: p.equip_id } : {}),
      ...(typeof p.equipment_port_id === 'string' && p.equipment_port_id
        ? { equipment_port_id: p.equipment_port_id }
        : {}),
      ...(typeof p.comm_id === 'string' && p.comm_id.trim() ? { comm_id: p.comm_id } : {}),
      ...parseContactOffset(p.contact_offset),
      ...(p.senses_payload === true ? { senses_payload: true } : {}),
      ...parseDirectComm(p.direct_comm),
      ...(typeof p.equipment_enabled === 'boolean' ? { equipment_enabled: p.equipment_enabled } : {}),
      ...parseEnabled(p.enabled),
    },
  ];
}

function parseEquipment(raw: unknown): OverlayEquipment[] {
  if (!raw || typeof raw !== 'object') return [];
  const e = raw as Record<string, unknown>;
  if (typeof e.id !== 'string' || !e.id) return [];
  const equipmentId = typeof e.equipment_id === 'string' && e.equipment_id ? e.equipment_id : undefined;
  const equipmentType = typeof e.equipment_type === 'string' ? e.equipment_type : '';
  // An item with neither an instance reference nor a kind points at nothing; drop it.
  if (!equipmentId && !equipmentType) return [];
  const pose = parsePose(e.pose);
  if (!pose) return [];
  return [
    {
      ...unreadKeys(e, EQUIPMENT_KEYS),
      id: e.id,
      ...(equipmentId ? { equipment_id: equipmentId } : {}),
      ...parseLabel(e.label),
      equipment_type: equipmentType,
      pose,
      ...('properties' in e ? { properties: e.properties } : {}),
      ...(typeof e.type_name === 'string' ? { type_name: e.type_name } : {}),
      ...(typeof e.manufacturer_id === 'string' || e.manufacturer_id === null
        ? { manufacturer_id: e.manufacturer_id }
        : {}),
      ...(typeof e.type_is_system === 'boolean' ? { type_is_system: e.type_is_system } : {}),
      ...parseEnabled(e.enabled),
    },
  ];
}

/**
 * Equipment for the saved envelope: a reference placement keeps its reference, pose and enabled
 * flag and loses the derived values. The protocol no longer belongs to equipment (ADR-063), so
 * it is dropped even when read from an old document.
 */
function serializeEquipment(equipment: OverlayEquipment): Record<string, unknown> {
  const out: Record<string, unknown> = { ...equipment };
  if (equipment.equipment_id) for (const key of DERIVED_EQUIPMENT_KEYS) delete out[key];
  delete out.direct_comm;
  return out;
}

/**
 * Port for the saved envelope: a reference port keeps only its reference, owner, contact node,
 * pose and enabled override. The protocol is stripped from every port (it belongs to the
 * instance port).
 *
 * A physical-only port keeps its own direction, and on equipment its own contact offset: no
 * instance holds either, and the promotion gate asks every equipment port for the offset
 * (ADR-094). A floor spot with no equipment has nothing to lift to, so its offset is dropped.
 */
function serializePort(port: OverlayPort): Record<string, unknown> {
  const out: Record<string, unknown> = { ...port };
  if (isUnitPort(port)) {
    for (const key of DERIVED_PORT_KEYS) delete out[key];
  } else {
    delete out.direct_comm;
    if (!port.equip_id) delete out.contact_offset;
    delete out.senses_payload;
    delete out.equipment_enabled;
  }
  return out;
}

/** Converts the editor model into the server's `data` envelope, returning unknown keys unchanged. */
export function serializeOverlay(doc: OverlayDocument): Record<string, unknown> {
  return {
    ...doc.preserved,
    zones: doc.zones,
    nodes: doc.nodes,
    links: doc.links,
    ports: doc.ports.map(serializePort),
    equipments: doc.equipments.map(serializeEquipment),
  };
}
