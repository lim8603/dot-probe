/**
 * 오버레이 문서 타입 + 존 분류 (ADR-020 축1, domain_model §ZoneTaxonomy).
 *
 * 서버 계약은 `GET/PUT /solutions/{id}/overlay` 단일 문서다. `data` 는 열린
 * 봉투이고 TASK-059B(스트림 A)부터 존 외에 노드·링크·포트·설비 배치를 담는다.
 * **서버가 모르는 키는 저장 시 보존해야 한다**(058D 이후 이 프레임의 규칙:
 * 폼이 못 보는 값은 원본 유지).
 *
 * 새 오버레이 종류의 형태는 `core/probe-world/src/entity.rs` 의 캐노니컬
 * 엔티티(RouteNode·RouteLink·Port·Equipment)를 그대로 따른다 — 후속
 * 합성(overlay → World IR)이 필드 변환 없이 매핑되게 하려는 의도. 존만 예외로
 * 059A 에서 확정한 `name`/`taxonomy`(운영 용도축) 형태를 유지한다.
 */

/** 운영 용도 축 6종. 서버 `overlays::ZONE_TAXONOMY` 와 같은 순서·같은 값. */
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

/** 폴리곤 정점 — 배경과 같은 m 평면 좌표. */
export type Vertex = [number, number];

/** probe-world `Pose` — theta 는 수학 관례 CCW 라디안. */
export interface OverlayPose {
  x: number;
  y: number;
  theta: number;
}

/**
 * 설계값 「사용」(ADR-066 Amendment 2 · ADR-068) — 다섯 객체 전부. 없으면 켜짐이고
 * 켜짐은 저장 봉투에 남기지 않는다(서버와 IR 이 같은 기본값). 끄는 것은 지우는 것이
 * 아니다 — 객체는 그대로 있고 규칙 · 통행 · 정차 · 인계만 빠진다.
 *
 * **포트만 두 층이다**(ADR-066 Amendment 3): 포트의 `enabled` 는 이 배치의
 * 오버라이드이고, 개체 설계값은 읽기 전용 `equipment_enabled` 로 따로 온다.
 * 실효값은 `portEnabled` 가 정한다.
 */
export interface Switchable {
  enabled?: boolean;
}

export interface OverlayZone extends Switchable {
  id: string;
  name: string;
  taxonomy: ZoneTaxonomy;
  /** 최소 3정점 (서버 422 검증과 동일 규칙). 닫는 점은 포함하지 않는다. */
  polygon: Vertex[];
}

/** probe-world `RouteNode` — position 은 Pose(노드 정렬 방향 포함). */
export interface OverlayNode extends Switchable {
  id: string;
  label?: string;
  position: OverlayPose;
  constraints: string[];
}

/** probe-world `Direction` — serde 기본 표기(PascalCase) 그대로. */
export const LINK_DIRECTIONS = ['Forward', 'Backward', 'Bidirectional'] as const;

export type LinkDirection = (typeof LINK_DIRECTIONS)[number];

export function isLinkDirection(value: unknown): value is LinkDirection {
  return typeof value === 'string' && (LINK_DIRECTIONS as readonly string[]).includes(value);
}

/** probe-world `RouteLink`. from/to 는 같은 문서의 노드 id. */
export interface OverlayLink extends Switchable {
  id: string;
  from: string;
  to: string;
  direction: LinkDirection;
  speed_limit?: number;
  cost?: number;
}

/**
 * probe-world `PortOffset` — 포트가 설비 원점에서 어디에 있는가, **mm** 정수
 * (ADR-066 Amendment 4 결정 21). 배치의 `pose`(현장 평면 m)와 다른 값이다.
 */
export interface OverlayPortOffset {
  x: number;
  y: number;
  z: number;
}

/** probe-world `PortDirection` — 짐이 포트를 지나는 쪽. serde 기본 표기 그대로. */
export const PORT_DIRECTIONS = ['In', 'Out', 'Both'] as const;

export type PortDirection = (typeof PORT_DIRECTIONS)[number];

export function isPortDirection(value: unknown): value is PortDirection {
  return typeof value === 'string' && (PORT_DIRECTIONS as readonly string[]).includes(value);
}

/**
 * probe-world `Port` — 현장이 짐을 주고받는 자리 (workspace 폴리곤은 후속).
 *
 * `node_id` 는 **접점 노드**, 로봇이 이 포트를 다루려고 서는 route node 다.
 * **선택**이다(ADR-066 Amendment 2): 개체를 놓으면 그 개체의 포트가 노드 없이
 * 따라오고(트레이) 사람이 접점을 준다 — 켜진 포트의 접점 누락은 승격 게이트가
 * 거른다. 여러 포트가 **같은 노드**를 가리키는 것이 정상이다 — 다단 적재 랙의
 * 1층·2층은 x·y 가 같고 노드는 z 를 갖지 않는다(Master #132).
 *
 * `equipment_port_id` 가 있으면 **개체 포트 참조**다 — 별칭 · 단 · 통신 ID · 규약 ·
 * **방향 · 오프셋**은 서버가 GET 에서 개체로부터 채우는 읽기 전용 파생값이고, 저장할
 * 때 벗긴다. **배치가 정하는 것은 접점 노드와 「사용」 오버라이드 둘뿐이다**
 * (ADR-066 Amendment 4 결정 22). 없으면 물리만 있는 포트로 제 값을 든다.
 */
export interface OverlayPort extends Switchable {
  id: string;
  label?: string;
  node_id?: string;
  /** 그 노드 스택에서의 순서(낮은 단이 먼저). 단일 포트면 없다. */
  level?: number;
  /** 접점 노드와 다를 때의 포트 고유 좌표. 없으면 노드 위치가 대신한다. */
  pose?: OverlayPose;
  /**
   * 짐이 지나는 쪽. 없으면 `Both`(양방향) — 캐노니컬 기본과 같다. 참조 포트에서는
   * **개체의 값**이다(ADR-066 Amendment 4 결정 20 — 규약의 방향과 한 축이라 배치가
   * 따로 들면 둘이 갈린다).
   */
  direction?: PortDirection;
  /**
   * 소유 설비 = 같은 오버레이의 설비 **배치** id (ADR-060 Slice 2). 없으면
   * 물리만 있는 포트다 — 누락이 아니라 "직접 통신 대상이 아니다"라는 값(D2).
   */
  equip_id?: string;
  /** 소유 배치가 가리키는 개체의 포트 키(`equipments.ports[].id`) — 있으면 참조 포트. */
  equipment_port_id?: string;
  /**
   * 통신 ID — 로봇이 이 포트를 **무선(RF)** 으로 지목하는 주소 (ADR-061: 통신 ID 는
   * 포트에 산다). 소유 설비의 규약 매체가 RF 일 때만 뜻이 있고, IR 은 마주봄이 주소라
   * 없다. RF 포트에 비어 있으면 경고이지 저장 거부는 아니다. 참조 포트에서는 개체의 값.
   */
  comm_id?: string;
  /**
   * 설비 원점 기준 포트 위치(mm) — 참조 포트에서는 개체의 값을 읽은 파생이다
   * (ADR-066 Amendment 4 결정 21). 편집기는 고치지 않는다.
   */
  offset?: OverlayPortOffset;
  /**
   * 이 포트가 로봇과 말하는 규약 (ADR-063 Amendment 1). 참조 포트에서는 개체의 값을
   * 읽은 파생이고, 없으면 물리만 있는 포트다. 편집기는 고치지 않는다.
   */
  direct_comm?: OverlayDirectComm;
  /**
   * 개체가 정한 「사용」 설계값 — 읽기 전용 파생 (ADR-066 Amendment 3 결정 18).
   * 이름이 `enabled` 와 갈린 이유: 같은 이름으로 받으면 화면이 되돌려 보내는 순간
   * 파생값이 배치 오버라이드로 굳는다.
   */
  equipment_enabled?: boolean;
}

/** 개체 포트 참조인가 — 별칭 · 단 · 통신 ID · 규약은 개체 화면에서 고친다. */
export function isUnitPort(port: OverlayPort): boolean {
  return typeof port.equipment_port_id === 'string' && port.equipment_port_id.length > 0;
}

/**
 * 포트의 「사용」 실효값 — **배치 오버라이드 ?? 개체 설계값 ?? 켜짐**
 * (ADR-066 Amendment 3 결정 16 · 서버 `overlays::port_enabled` 와 같은 규칙).
 */
export function portEnabled(port: OverlayPort): boolean {
  return port.enabled ?? port.equipment_enabled ?? true;
}

/**
 * probe-world `Equipment` 배치 (ADR-062 ③).
 *
 * `equipment_id` 가 있으면 **기준정보 개체를 가리키는 배치**다 — `label` ·
 * `equipment_type` · `properties` · `type_name` · `manufacturer_id` · `type_is_system`
 * 은 서버가 GET 응답에서 개체·타입으로부터 채워 주는 **읽기 전용 파생값**이고,
 * 저장할 때는 `serializeOverlay` 가 벗겨 낸다(오버레이는 참조만 든다).
 * `equipment_id` 가 없으면 옛 오버레이(IR 유래)다 — `equipment_type` 은 종류
 * 문자열이고 목록 밖 값도 원문 유지한다(058C 규칙). `properties` 는 파싱하지 않고
 * 원문을 들고 다닌다.
 */
/**
 * 포트의 규약 참조 (ADR-063 Amendment 1 결정 8 — 한 설비의 입고구와 출고구가 서로
 * 다른 규약을 쓴다). 값은 **설비 개체의 포트**가 들고, 배치는 GET 에서 받아 읽기만
 * 한다 — 고치는 곳은 설비 기준정보다(결정 9). `protocol_*` 는 서버가 규약에서 채워
 * 주는 파생값이고, 저장 봉투에는 아무것도 싣지 않는다.
 */
export interface OverlayDirectComm {
  protocol_id: string;
  /** 단계 인덱스 → 초. 비우면 규약 기본값. */
  timeout_overrides?: Record<string, number>;
  protocol_name?: string;
  protocol_medium?: string;
  protocol_version?: number;
  protocol_stage_count?: number;
  protocol_is_system?: boolean;
}

export interface OverlayEquipment extends Switchable {
  id: string;
  /** 기준정보 개체 id (`equipments.id`). 없으면 옛 오버레이. */
  equipment_id?: string;
  label?: string;
  equipment_type: string;
  pose: OverlayPose;
  properties?: unknown;
  /** 파생(읽기 전용, 서버 GET) — `equipment_id` 가 있을 때만. */
  type_name?: string;
  manufacturer_id?: string | null;
  type_is_system?: boolean;
}

// 서버가 규약에서 채우는 `direct_comm` 안의 파생 키(`protocol_name` ·
// `protocol_medium` · `protocol_version` · `protocol_stage_count` ·
// `protocol_is_system`)는 읽기에서만 쓴다 — 저장 봉투는 `direct_comm` 을 통째로
// 벗기므로 개별 목록이 필요 없다(ADR-063 Amendment 1 결정 8).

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
  if (typeof dc.protocol_name === 'string') out.protocol_name = dc.protocol_name;
  if (typeof dc.protocol_medium === 'string') out.protocol_medium = dc.protocol_medium;
  if (typeof dc.protocol_version === 'number') out.protocol_version = dc.protocol_version;
  if (typeof dc.protocol_stage_count === 'number') out.protocol_stage_count = dc.protocol_stage_count;
  if (typeof dc.protocol_is_system === 'boolean') out.protocol_is_system = dc.protocol_is_system;
  return { direct_comm: out };
}

/**
 * 서버가 개체 포트에서 채우는 파생 키 — 참조 포트의 저장 봉투에는 싣지 않는다.
 * `enabled` 는 여기 없다: 그것은 이 배치가 든 오버라이드다(ADR-066 Amendment 3).
 * 방향 · 오프셋이 합류한 것은 Amendment 4 — 배치가 쓰는 것은 접점 노드와 「사용」이다.
 */
const DERIVED_PORT_KEYS = [
  'label',
  'level',
  'comm_id',
  'direction',
  'offset',
  'direct_comm',
  'equipment_enabled',
] as const;

/** 서버가 개체·타입에서 채우는 파생 키 — 저장 봉투에는 싣지 않는다. */
const DERIVED_EQUIPMENT_KEYS = [
  'label',
  'equipment_type',
  'properties',
  'type_name',
  'manufacturer_id',
  'type_is_system',
] as const;

/**
 * 오버레이 문서. 아는 컬렉션 5종 외의 키는 파싱하지 않고 그대로 들고 다니다가
 * 저장 시 되돌려준다 — 이 슬라이스가 모르는 오버레이 종류를 지우지 않기 위해서.
 */
export interface OverlayDocument {
  zones: OverlayZone[];
  nodes: OverlayNode[];
  links: OverlayLink[];
  ports: OverlayPort[];
  equipments: OverlayEquipment[];
  /** 컬렉션 5종을 제외한 원본 키들 (서버가 이미 갖고 있을 수 있는 것). */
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

function parseArray<T>(raw: unknown, parse: (item: unknown) => T[]): T[] {
  return Array.isArray(raw) ? raw.flatMap(parse) : [];
}

/** 서버 응답의 열린 `data` 를 편집기 모델로. 형태가 어긋난 항목은 조용히 버린다. */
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
    // 끊어진 링크(없는 노드 참조)는 그릴 수 없다 — 서버는 422 로 거부하지만,
    // 외부에서 쓰인 문서가 들어올 수 있으므로 읽기는 관대하게 버린다.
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
    { id: z.id, name: typeof z.name === 'string' ? z.name : '', taxonomy: z.taxonomy, polygon, ...parseEnabled(z.enabled) },
  ];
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

/** 설계값 「사용」 — bool 일 때만 든다(없으면 켜짐). */
function parseEnabled(raw: unknown): { enabled?: boolean } {
  return typeof raw === 'boolean' ? { enabled: raw } : {};
}

function parseNode(raw: unknown): OverlayNode[] {
  if (!raw || typeof raw !== 'object') return [];
  const n = raw as Record<string, unknown>;
  if (typeof n.id !== 'string' || !n.id) return [];
  const position = parsePose(n.position);
  if (!position) return [];
  const constraints = Array.isArray(n.constraints)
    ? n.constraints.filter((c): c is string => typeof c === 'string')
    : [];
  return [{ id: n.id, ...parseLabel(n.label), position, constraints, ...parseEnabled(n.enabled) }];
}

function parseLink(raw: unknown): OverlayLink[] {
  if (!raw || typeof raw !== 'object') return [];
  const l = raw as Record<string, unknown>;
  if (typeof l.id !== 'string' || !l.id) return [];
  if (typeof l.from !== 'string' || !l.from || typeof l.to !== 'string' || !l.to) return [];
  if (!isLinkDirection(l.direction)) return [];
  return [
    {
      id: l.id,
      from: l.from,
      to: l.to,
      direction: l.direction,
      ...(typeof l.speed_limit === 'number' ? { speed_limit: l.speed_limit } : {}),
      ...(typeof l.cost === 'number' ? { cost: l.cost } : {}),
      ...parseEnabled(l.enabled),
    },
  ];
}

/** 오프셋 — 세 축이 다 정수일 때만 든다(mm). */
function parseOffset(raw: unknown): { offset?: OverlayPortOffset } {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return {};
  const o = raw as Record<string, unknown>;
  const axes = [o.x, o.y, o.z];
  if (!axes.every((v) => typeof v === 'number' && Number.isFinite(v))) return {};
  return { offset: { x: o.x as number, y: o.y as number, z: o.z as number } };
}

function parsePort(raw: unknown): OverlayPort[] {
  if (!raw || typeof raw !== 'object') return [];
  const p = raw as Record<string, unknown>;
  if (typeof p.id !== 'string' || !p.id) return [];
  // 접점 노드는 선택이다(ADR-066 Amendment 2) — 없으면 트레이의 포트. 있으면 문자열.
  const pose = parsePose(p.pose);
  return [
    {
      id: p.id,
      ...parseLabel(p.label),
      ...(typeof p.node_id === 'string' && p.node_id ? { node_id: p.node_id } : {}),
      ...(typeof p.level === 'number' && Number.isInteger(p.level) ? { level: p.level } : {}),
      ...(pose ? { pose } : {}),
      ...(isPortDirection(p.direction) ? { direction: p.direction } : {}),
      ...(typeof p.equip_id === 'string' && p.equip_id ? { equip_id: p.equip_id } : {}),
      ...(typeof p.equipment_port_id === 'string' && p.equipment_port_id
        ? { equipment_port_id: p.equipment_port_id }
        : {}),
      ...(typeof p.comm_id === 'string' && p.comm_id.trim() ? { comm_id: p.comm_id } : {}),
      ...parseOffset(p.offset),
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
  // 개체 참조도 종류도 없는 항목은 아무것도 가리키지 않는다 — 버린다.
  if (!equipmentId && !equipmentType) return [];
  const pose = parsePose(e.pose);
  if (!pose) return [];
  return [
    {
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
 * 저장 봉투용 설비 — 개체 참조 배치는 참조·포즈만 남기고 파생값을 벗긴다. 규약은
 * 더는 설비의 것이 아니므로(ADR-063 Amendment 1 결정 8) 옛 문서에서 읽혀 왔더라도
 * 싣지 않는다.
 */
function serializeEquipment(equipment: OverlayEquipment): Record<string, unknown> {
  const out: Record<string, unknown> = { ...equipment };
  if (equipment.equipment_id) for (const key of DERIVED_EQUIPMENT_KEYS) delete out[key];
  delete out.direct_comm;
  return out;
}

/**
 * 저장 봉투용 포트 — 개체 포트 참조는 참조 · 접점 · 방향 · 위치 · 「사용」 오버라이드만
 * 남긴다. 규약은 어느 포트에서든 벗긴다(주인이 개체 포트다).
 */
function serializePort(port: OverlayPort): Record<string, unknown> {
  const out: Record<string, unknown> = { ...port };
  if (isUnitPort(port)) {
    for (const key of DERIVED_PORT_KEYS) delete out[key];
  } else {
    // 물리 전용 포트는 방향을 제 값으로 든다(개체가 없으니 채워 줄 값도 없다).
    delete out.direct_comm;
    delete out.offset;
    delete out.equipment_enabled;
  }
  return out;
}

/** 편집기 모델을 서버 `data` 봉투로. 모르는 키는 그대로 돌려준다. */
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
