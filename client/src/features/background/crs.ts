import type { components } from '../../api/types';

export type CrsParams = components['schemas']['CrsParams'];

/** 현장 평면(m) 또는 도면 단위의 한 점 — 어느 쪽인지는 함수 이름이 말한다. */
export interface Point {
  x: number;
  y: number;
}

/** 옛 버전은 `rotation_deg` 가 없다 — 서버와 같이 0 으로 읽는다. */
export function rotationOf(crs: CrsParams): number {
  return crs.rotation_deg ?? 0;
}

/**
 * 도면 좌표 → 현장 m. 서버 `CrsParams::apply` 와 같은 식이어야 한다(단위 → y축 → 회전 → 원점 ·
 * ADR-064 결정 3) — 미리보기가 발행 뒤의 타일과 어긋나면 보정이 거짓말이 된다.
 */
export function applyCrs(crs: CrsParams, x: number, y: number): Point {
  const sx = x * crs.unit_scale;
  const sy = (crs.y_axis_down ? -y : y) * crs.unit_scale;
  const theta = (rotationOf(crs) * Math.PI) / 180;
  const cos = Math.cos(theta);
  const sin = Math.sin(theta);
  return { x: sx * cos - sy * sin + crs.origin_x, y: sx * sin + sy * cos + crs.origin_y };
}

/** 현장 m → 도면 좌표. 집은 점을 도면 좌표로 들고 있으면 보정이 바뀌어도 같은 자리를 가리킨다. */
export function invertCrs(crs: CrsParams, site: Point): Point {
  const dx = site.x - crs.origin_x;
  const dy = site.y - crs.origin_y;
  const theta = (-rotationOf(crs) * Math.PI) / 180;
  const cos = Math.cos(theta);
  const sin = Math.sin(theta);
  const sx = dx * cos - dy * sin;
  const sy = dx * sin + dy * cos;
  return { x: sx / crs.unit_scale, y: (crs.y_axis_down ? -sy : sy) / crs.unit_scale };
}

/** (−180, 180] 로 접는다 — 서버는 유한이기만 하면 받지만 사람은 −1.4° 를 읽지 358.6° 를 읽지 않는다. */
export function normalizeDegrees(deg: number): number {
  const wrapped = ((deg % 360) + 360) % 360;
  return wrapped > 180 ? wrapped - 360 : wrapped;
}

export function distance(a: Point, b: Point): number {
  return Math.hypot(b.x - a.x, b.y - a.y);
}

/** a → b 의 방향(°, 반시계 양수). 같은 점이면 0. */
export function bearing(a: Point, b: Point): number {
  if (a.x === b.x && a.y === b.y) return 0;
  return (Math.atan2(b.y - a.y, b.x - a.x) * 180) / Math.PI;
}

/** 두 점을 집었을 때의 기본 목표각 — 현장 축은 대개 직교라 가장 가까운 90° 배수. */
export function nearestAxis(deg: number): number {
  return normalizeDegrees(Math.round(deg / 90) * 90);
}

/** 원점 집기 — 집은 현장 점이 `target`(기본 0,0)이 되게 오프셋만 옮긴다. */
export function moveOrigin(crs: CrsParams, picked: Point, target: Point = { x: 0, y: 0 }): CrsParams {
  return {
    ...crs,
    origin_x: crs.origin_x + (target.x - picked.x),
    origin_y: crs.origin_y + (target.y - picked.y),
  };
}

/**
 * 두 점 스케일 — 두 현장 점 사이가 `realMeters` 가 되게 배율을 고친다. 첫 점은 제자리에 남는다
 * (배율만 바꾸면 도면 원점 기준으로 늘어나 방금 맞춘 원점이 달아난다).
 */
export function rescale(crs: CrsParams, p1: Point, p2: Point, realMeters: number): CrsParams | null {
  const current = distance(p1, p2);
  if (!(current > 0) || !(realMeters > 0) || !Number.isFinite(realMeters)) return null;
  const k = realMeters / current;
  return {
    ...crs,
    unit_scale: crs.unit_scale * k,
    origin_x: p1.x - k * (p1.x - crs.origin_x),
    origin_y: p1.y - k * (p1.y - crs.origin_y),
  };
}

/** 두 점 회전 — 두 현장 점을 잇는 선이 `targetDeg` 를 향하게 돌린다. 첫 점은 제자리에 남는다. */
export function rotateTo(crs: CrsParams, p1: Point, p2: Point, targetDeg: number): CrsParams | null {
  if (!Number.isFinite(targetDeg) || distance(p1, p2) === 0) return null;
  return rotateAbout(crs, p1, targetDeg - bearing(p1, p2));
}

/** `pivot`(현장 m)을 축으로 `deltaDeg` 만큼 더 돌린다. */
export function rotateAbout(crs: CrsParams, pivot: Point, deltaDeg: number): CrsParams {
  const delta = (deltaDeg * Math.PI) / 180;
  const cos = Math.cos(delta);
  const sin = Math.sin(delta);
  const dx = pivot.x - crs.origin_x;
  const dy = pivot.y - crs.origin_y;
  return {
    ...crs,
    rotation_deg: normalizeDegrees(rotationOf(crs) + deltaDeg),
    origin_x: pivot.x - (dx * cos - dy * sin),
    origin_y: pivot.y - (dx * sin + dy * cos),
  };
}

/** 사람이 읽는 수 — 꼬리 0 을 걷는다(0.001 · 0.0254 · 47). */
export function fmt(value: number, digits = 3): string {
  const text = value.toFixed(digits).replace(/\.?0+$/, '');
  return text === '-0' ? '0' : text;
}

const EPSILON = 1e-9;

function near(a: number, b: number): boolean {
  return Math.abs(a - b) <= EPSILON * Math.max(1, Math.abs(a), Math.abs(b));
}

export function sameCrs(a: CrsParams, b: CrsParams): boolean {
  return (
    near(a.unit_scale, b.unit_scale) &&
    near(a.origin_x, b.origin_x) &&
    near(a.origin_y, b.origin_y) &&
    near(rotationOf(a), rotationOf(b)) &&
    a.y_axis_down === b.y_axis_down
  );
}

/** 저장 확인 · 닫기 확인이 세는 「보정」 변경 — 성분마다 한 줄. */
export type CrsChange =
  | { kind: 'origin'; from: Point; to: Point }
  | { kind: 'scale'; from: number; to: number }
  | { kind: 'rotation'; from: number; to: number };

export function crsChanges(from: CrsParams, to: CrsParams): CrsChange[] {
  const changes: CrsChange[] = [];
  if (!near(from.origin_x, to.origin_x) || !near(from.origin_y, to.origin_y)) {
    changes.push({ kind: 'origin', from: { x: from.origin_x, y: from.origin_y }, to: { x: to.origin_x, y: to.origin_y } });
  }
  if (!near(from.unit_scale, to.unit_scale)) {
    changes.push({ kind: 'scale', from: from.unit_scale, to: to.unit_scale });
  }
  if (!near(rotationOf(from), rotationOf(to))) {
    changes.push({ kind: 'rotation', from: rotationOf(from), to: rotationOf(to) });
  }
  return changes;
}
