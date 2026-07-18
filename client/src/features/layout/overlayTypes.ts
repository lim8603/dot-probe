/**
 * 오버레이 문서 타입 + 존 분류 (ADR-020 축1, domain_model §ZoneTaxonomy).
 *
 * 서버 계약은 `GET/PUT /solutions/{id}/overlay` 단일 문서다. `data` 는 열린
 * 봉투이고 이번 슬라이스(TASK-059A)는 `zones` 만 다룬다 — 노드·링크·앵커·장비는
 * 같은 봉투에 키를 추가하며 자란다. **서버가 모르는 키는 저장 시 보존해야
 * 한다**(058D 이후 이 프레임의 규칙: 폼이 못 보는 값은 원본 유지).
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

export interface OverlayZone {
  id: string;
  name: string;
  taxonomy: ZoneTaxonomy;
  /** 최소 3정점 (서버 422 검증과 동일 규칙). 닫는 점은 포함하지 않는다. */
  polygon: Vertex[];
}

/**
 * 오버레이 문서. `zones` 외의 키는 파싱하지 않고 그대로 들고 다니다가 저장 시
 * 되돌려준다 — 이번 슬라이스가 모르는 오버레이 종류를 지우지 않기 위해서.
 */
export interface OverlayDocument {
  zones: OverlayZone[];
  /** `zones` 를 제외한 원본 키들 (서버가 이미 갖고 있을 수 있는 것). */
  preserved: Record<string, unknown>;
}

export const EMPTY_OVERLAY: OverlayDocument = { zones: [], preserved: {} };

/** 서버 응답의 열린 `data` 를 편집기 모델로. 형태가 어긋난 존은 조용히 버린다. */
export function parseOverlay(data: unknown): OverlayDocument {
  if (!data || typeof data !== 'object' || Array.isArray(data)) return EMPTY_OVERLAY;
  const { zones: rawZones, ...preserved } = data as Record<string, unknown>;
  const zones = Array.isArray(rawZones) ? rawZones.flatMap(parseZone) : [];
  return { zones, preserved };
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
  return [{ id: z.id, name: typeof z.name === 'string' ? z.name : '', taxonomy: z.taxonomy, polygon }];
}

/** 편집기 모델을 서버 `data` 봉투로. 모르는 키는 그대로 돌려준다. */
export function serializeOverlay(doc: OverlayDocument): Record<string, unknown> {
  return { ...doc.preserved, zones: doc.zones };
}
